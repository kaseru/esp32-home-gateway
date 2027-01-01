# Wi-Fi device protocol

How a Wi-Fi board (an ESP32 with relays, buttons and sensors) talks to the gateway. Once paired, its relays and
sensors show up on the web and in the [API](API.md) like Zigbee devices.

Ready-made implementations:

- `device-fw/`: firmware for ESP32-C3 / C6 / S3, pins set on the board's own setup page. See its README.
- `tools/fake_wifi_device.py`: the same board in Python, for testing and as a reference.
- `crates/zgw-core/src/wdev.rs`: message parsing and sealing, used by both the gateway and `device-fw`.

## Transport

- UDP, gateway port **47800**. One message per datagram, at most 1024 bytes (gateways before endpoint names
  existed read only 512).
- The board sends from any local port. The gateway answers to the address and port the board's last authentic packet
  came from.
- Finding the gateway: the board sends its hello to the broadcast address `255.255.255.255:47800`, or to a fixed
  address if one is set on the board. Once the gateway answers, the board sends to that address. After 3 hellos without
  an answer it goes back to broadcast, since the gateway may have a new IP.

## Message format

A message is one JSON object (UTF-8, no newline inside). Once paired, the JSON is followed by `\n` and a tag of 32
lowercase hex digits:

```
{"dev":"a0b1c2d3e4f5","n":2,"s":305419896,"st":[{"ep":1,"on":true}],"t":"state"}
ed5503e6ff3c3e243388ac1768116a94
```

- **Tag** = the first 16 bytes of `HMAC-SHA256(key, json bytes)`, in hex. The key is 32 bytes, given by the gateway
  when the board is accepted. The HMAC covers exactly the bytes before the `\n`, so the receiver must check the tag on
  the bytes it got, not on JSON it re-encoded.
- Test vector: key = bytes `00 01 02 … 1f`, JSON as above → tag `ed5503e6ff3c3e243388ac1768116a94`.
- Unpaired boards send hellos without a tag. `rehello` from the gateway never has one.

Common fields:

| Field | Meaning |
|---|---|
| `t` | Message type |
| `dev` | Board WiFi MAC, 12 lowercase hex digits. In every board → gateway message, never in gateway → board |
| `s` | Session, a random 32-bit number the board picks for each hello. Both sides use the board's value |
| `n` | Sequence number of the sender in this session: 1, 2, 3… Each side drops a packet whose `n` is not higher than the last one it accepted (replays) |

## Messages from the board

**hello**: start a session (after boot, after losing the gateway, or when asked with `rehello`). Repeated every 2 s
until a welcome comes back.

```json
{"t":"hello","dev":"a0b1c2d3e4f5","s":305419896,"n":1,"model":"ESP32C3-DEV","fw":"0.1.0",
 "eps":[{"ep":1,"kind":"switch"},{"ep":2,"kind":"contact","name":"Front door"}]}
```

`eps` lists the endpoints (at most 8), numbered from 1. `name` (optional, up to 48 bytes) is shown on the web instead of the
kind. `kind` is one of:

| kind | What it is | State fields |
|---|---|---|
| `switch` | Relay or light, can be switched | `on` |
| `contact`, `water`, `smoke`, `gas`, `co`, `motion`, `vibration` | Alarm sensor; `water`, `smoke`, `gas` and `co` are hazards and raise a warning on the web | `active`, optional `tamper`, `battery_low` |
| `climate` | Temperature / humidity sensor | `temperature` (°C), `humidity` (%) |
| `dust` | Fine dust sensor | `pm25` (µg/m³), optional `pm1` and `pm10`; leave them out when the sensor gives no reading. Optional `measure`, see below |
| `fan` | Fan with speeds | `on`, `mode` (`off`, `low`, `medium`, `high`, `auto`), `speed` (now, %) |
| `ir` | Infrared remote control of a Daikin air purifier | none |

`measure` is for a dust sensor that rests between readings and can measure live on request: `idle`, `warmup` (asked for,
the sensor is starting) or `live`. With it the web shows a button that sends the commands `on` and `off` to the endpoint.

**state**: current state of some or all endpoints. Sent on every local change (button, door opened) and for every
endpoint every 30 s as a heartbeat. Only the fields that apply to the endpoint's kind.

```json
{"t":"state","dev":"a0b1c2d3e4f5","s":305419896,"n":2,"st":[{"ep":1,"on":true},{"ep":2,"active":false}]}
```

`hw` (optional, best in the 30 s heartbeat) is the status of the board itself, shown in its details on the web. Every
field is optional: `temp` chip temperature (°C), `rssi` WiFi signal (dBm), `up` seconds since boot, `heap` and
`heap_total` free and total RAM (bytes), `reset` why it last started (e.g. `Power on`, `Brownout`, up to 31 bytes). The
whole datagram must stay within 1024 bytes.

```json
{"t":"state","dev":"a0b1c2d3e4f5","s":305419896,"n":3,"st":[{"ep":1,"on":true}],
 "hw":{"temp":48.5,"rssi":-61,"up":3600,"heap":150000,"heap_total":290000,"reset":"Power on"}}
```

**result**: answer to a command, by its id `c`. `error` (optional, up to 63 bytes) is shown on the web when `ok` is
false.

```json
{"t":"result","dev":"a0b1c2d3e4f5","s":305419896,"n":3,"c":7,"ok":true}
```

## Messages from the gateway

**welcome**: answer to a hello. Carries `key` (64 hex digits) only when the board was just accepted.

```json
{"t":"welcome","s":305419896,"n":1,"key":"08913bc1f6af183cf52f173d69d2fbb4d5500a41d03f00449a2ae29a948a16c8"}
```

**ack**: the state with this `n` arrived.

```json
{"t":"ack","s":305419896,"n":2,"ack":2}
```

**cmd**: switch a relay, or start / stop live measuring of a dust sensor that reports `measure`. `cmd` is `on`, `off` or `toggle`; a `fan`
also takes `low`, `medium`, `high` and `auto`, and `on` means the mode it last ran in. An `ir`
endpoint takes only `ir-power`, `ir-auto`, `ir-fan`, `ir-turbo`, `ir-pollen`, `ir-sleep`, `ir-timer`, `ir-brightness`
and `ir-lock`: each sends that button's signal once. `c` is the command id: when the gateway sends a command
again because no result came, it uses a new `n` but the same `c`. The board carries out a command only if `c` is
higher than the last one it carried out, and answers every copy with a result.

```json
{"t":"cmd","s":305419896,"n":3,"c":7,"ep":1,"cmd":"on"}
```

The board answers with a result, then a state of that endpoint.

**bye**: the board was removed on the web. The board forgets its key and starts saying hello again unpaired. Sent 3
times.

**rehello**: `{"t":"rehello"}`, untagged. The gateway got a tagged packet from a known board but has no session with
it (the gateway restarted). The board starts a new session with a hello. Since anyone can send it, it never changes the
key or anything else.

## Timing

| What | Value |
|---|---|
| Hello repeat while not connected | 2 s |
| State resend until acked | every 300 ms, up to 3 times |
| Gateway gone | 3 messages in a row unanswered (after the resends): the board starts a new session |
| Heartbeat (state of every endpoint) | 30 s |
| Board offline on the web | nothing heard for 90 s |
| Command | gateway resends after 300 ms, up to 3 times; the web shows a failure after 3 s |

## Pairing

1. On the web, **Devices → Add Wi-Fi device** opens pairing for 2 minutes.
2. Boards that say hello without a valid tag (unpaired, or reset) show up in the list with their model, MAC, IP and
   endpoints.
3. Pressing **Add** gives the board a fresh random key in a welcome. If that welcome gets lost, the gateway sends it
   again on the board's next hello for 60 s.
4. From then on every packet is tagged with the key. The gateway drops packets from a known board with a wrong tag.

A board accepts a key from a welcome only when it has none, or after 5 hellos in a row without any answer (the gateway
was reset and no longer knows it: the user re-adds it on the web). Otherwise a welcome with a key it cannot verify is
dropped, so another device on the network cannot take the board over while the gateway still answers it.

Removing the board on the web sends bye. A board that was off at that moment keeps its key but gets no answers; after 5
hellos it can be added again.

## Checklist for board firmware

- Pick a new random `s` for each hello and restart `n` at 1; drop gateway packets from another session.
- Keep the key in flash. Tag every packet once paired.
- Check the tag on the received bytes, drop replays (`n` not higher than the last accepted).
- Carry out a command once per `c`, answer every copy.
- Send state on local changes and every 30 s; resend until acked.
- Use light WiFi power saving (`WIFI_PS_MIN_MODEM`): commands take about 0.1 s longer, but the chip runs far cooler
  (an ESP32-C3 went from 53 °C to 34 °C). Deeper saving (`WIFI_PS_MAX_MODEM`) can delay commands by a second or more.
- Restore relay states after a power cut if that suits the load.
