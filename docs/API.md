# Gateway API for other controllers

This API lets another device on the home network, such as a wall panel or another smart home hub, list the Zigbee and
Wi-Fi devices on the gateway, read their state, receive changes live and send commands. It cannot change WiFi, the password,
pairing or the firmware.

Base URL: `http://hgw.local/api/v1` (or the gateway IP). Plain HTTP and JSON (UTF-8).

## Auth

1. On the gateway web page, open **Settings → API keys → Create key** and give it a name (for example "Hall panel").
2. Copy the key shown (`zgw_` + 64 hex digits). The gateway shows it only once and stores only its hash.
3. Send it with every request: `Authorization: Bearer zgw_…`. If the client cannot set headers (some WebSocket
   libraries), use `?key=zgw_…` in the URL instead.

A missing, wrong or deleted key returns `401 {"error": "Missing or invalid API key"}`. Deleting a key in Settings closes
every event stream opened with it at once. The gateway keeps up to 4 keys, one per controller.

A logged-in browser can call the same URLs without a key, for trying them out. Like every browser POST, it must then
send the `X-Requested-With` header. Key-based calls do not need that header.

## Things

A **thing** is one controllable or readable part of a device. For example, a 3-gang wall switch has 3 things, while a
door sensor and a plug have 1 each. Each thing has a stable `id` of the form `<IEEE address, 16 hex digits>-<endpoint>`,
such as `a4c1381122334402-2`. Renaming the device on the web does not change it.

Wi-Fi devices (ESP32 boards paired on the web, see [WIFI_DEVICE_PROTOCOL.md](WIFI_DEVICE_PROTOCOL.md)) appear as things
the same way. Their IEEE address is made from the board's WiFi MAC with `ff:fe` in the middle, so the board
`a0:b1:c2:d3:e4:f5` gives ids like `a0b1c2fffed3e4f5-1`. They use the same kinds, states and commands as Zigbee things.

### `GET /api/v1/things`

```json
{"things": [
  {"id": "a4c1381122334401-1", "ieee": "a4:c1:38:11:22:33:44:01", "ep": 1, "name": "Living room plug",
   "model": "TS011F", "kind": "switch", "commands": ["on", "off", "toggle"], "online": true, "battery": null,
   "state": {"on": true, "power": 61.0, "voltage": 228.4, "current": 0.268, "energy": 12.47}},
  {"id": "a4c1381122334415-1", "ieee": "a4:c1:38:11:22:33:44:15", "ep": 1, "name": "Garage roller door",
   "model": "TS130F", "kind": "cover", "commands": ["open", "close", "stop", "position"], "online": true,
   "battery": null, "state": {"position": 40}}
]}
```

| Field | Meaning |
|---|---|
| `name` | Name set on the web (the model if none). The things of a multi-gang switch share the device name; tell them apart by `ep`. |
| `kind` | See the table below |
| `commands` | Commands this thing accepts (empty = reports only) |
| `online` | `false` when a mains device stopped answering |
| `battery` | Battery %, `null` for mains devices or before the first report |
| `hardware` | Status of the device itself, `null` when it does not report any. Wi-Fi devices: `temp_c` (chip, °C), `rssi` (WiFi, dBm), `uptime_s`, `heap_free` / `heap_total` (bytes), `reset_reason`. Zigbee devices with a built-in thermometer: `temp_c`, `updated_s`. Only in answers to `GET /things` and `/things/<id>`, not in events |
| `state` | Depends on `kind`; any value can be `null` while unknown (for example right after a restart) |

| `kind` | `state` | Commands |
|---|---|---|
| `switch` | `on`; metering plugs also have `power` (W), `voltage` (V), `current` (A), `energy` (kWh) | `on`, `off`, `toggle` |
| `cover` (roller shutter, curtain) | `position`: 0 = closed … 100 = open | `open`, `close`, `stop`, `position` |
| `contact`, `water`, `smoke`, `gas`, `co`, `motion`, `vibration`, `other` (alarm sensors) | `active` (door open / water / smoke…), `tamper`, `battery_low` | none |
| `climate` | `temperature` (°C), `humidity` (%) | none |
| `dust` (fine dust sensor) | `pm25` (PM2.5), `pm1` (PM1.0), `pm10` (PM10), all in µg/m³; `pm1` and `pm10` are `null` when the sensor measures PM2.5 only | none |
| `fan` (fan of a Wi-Fi board) | `on`, `mode` (`off`, `low`, `medium`, `high`, `auto`: follows the dust sensor of the board), `speed` (now, %) | `on` (last mode), `off`, `toggle`, `low`, `medium`, `high`, `auto` |
| `ir` (infrared remote control on a Wi-Fi board) | empty: it only sends, the machine's state is not known | none; its buttons are only on the gateway web |
| `button` (wireless scene switch) | `last`: `{button, press}` of the last press, `press` = `single`, `double`, `hold` (Tuya) or `on`, `off`, `toggle` (standard remotes) | none |

New kinds may appear later; ignore kinds you do not know.

### `GET /api/v1/things/<id>`

Returns one thing in the same format, or `404 {"error": "Thing not found"}`.

### `POST /api/v1/things/<id>/command`

| Body | For |
|---|---|
| `{"cmd": "on"}` / `"off"` / `"toggle"` | `switch` |
| `{"cmd": "low"}` / `"medium"` / `"high"` / `"auto"`, and the three above | `fan` |
| `{"cmd": "open"}` / `"close"` / `"stop"` | `cover` |
| `{"cmd": "position", "position": 75}` | `cover`, 0 (closed) to 100 (open) |

The answer is `202 {"id": "…", "cmd": "…"}` as soon as the command has been sent over Zigbee. The result arrives on
the event stream: a `command_result` for switches (with an error if the device does not answer within 3 seconds), then
`state` once the device reports its new state. A shutter reports its position after it moves.

Errors (`{"error": "…"}`):

| Status | When |
|---|---|
| 400 | Command not valid for this thing (the answer lists `commands`), or `position` out of range |
| 401 | Missing or invalid key |
| 404 | Unknown thing |
| 500 | Zigbee could not send the command |
| 503 | Zigbee not ready, busy, or still waiting for this device to answer earlier commands: retry after 1–2 s |

## Gateway status: `GET /api/v1/system`

Read only, for showing the gateway's health on a dashboard. Ask it when the user looks at it (for example every
5–10 s while that screen is open), not continuously.

```json
{"firmware": {"version": "0.4.2", "build": "Dec 16 2026 17:54:43", "idf": "v5.5.1", "zigbee": "v2.1.1-…",
              "partition": "ota_0", "pending_verify": false, "project": "zigbee_gateway", "build_id": "3f9a1c0e7b2d4a61"},
 "system": {"chip": "ESP32-C6 rev v0.2", "mac": "ac:eb:e6:da:5b:74", "uptime_s": 93784, "reset_reason": "Power on",
            "heap_free": 198700, "heap_min": 186396, "heap_total": 354872, "heap_largest": 180224,
            "cpu_pct": 3.4, "temp_c": 41.5, "tasks": [{"name": "wifi", "pct": 1.9}],
            "flash_size": 16777216, "app_size": 1549296, "app_partition_size": 4194304, "nvs_used": 118, "nvs_total": 4032},
 "wifi": {"state": "connected", "ssid": "Home", "ip": "192.168.1.23", "rssi": -52, "bssid": "…", "channel": 6,
          "roams": 0, "connected_s": 93700, "hostname": "hgw"},
 "zigbee": {"state": "running", "channel": 25, "pan_id": 12922, "ext_pan_id": "…", "short_addr": 0,
            "permit_join_s": 0, "tx_power_dbm": 20, "devices": 3, "devices_offline": 0},
 "wifi_devices": {"devices": 2, "devices_offline": 0}}
```

| Field | Meaning |
|---|---|
| `system.heap_*` | Free RAM now / lowest since boot / total / largest free block, in bytes |
| `system.cpu_pct`, `temp_c` | CPU load (%) and chip temperature (°C) over the last few seconds; `null` until measured |
| `system.tasks` | Busiest tasks, CPU % each |
| `wifi.rssi`, `connected_s` | Signal (dBm) and seconds since the WiFi connected (`-1` = not connected) |
| `zigbee.state` | `running`, `starting`, `off` (WiFi setup in progress), `error`, `unsupported` (this chip has no Zigbee radio) |
| `zigbee.permit_join_s` | Seconds left while pairing is open, `0` = closed |
| `zigbee.devices`, `devices_offline` | Paired devices, and how many stopped answering |
| `wifi_devices.devices`, `devices_offline` | Paired Wi-Fi devices, and how many have not been heard from for 90 s |

Fields may be added later; ignore the ones you do not know.

## Live events: `GET /api/v1/events` (WebSocket)

Open a WebSocket to `ws://hgw.local/api/v1/events` with the same `Authorization` header, or with `?key=`. The gateway
answers the handshake first and checks the key afterwards, so a bad key shows up as a connection that closes right
away. Check the key with `GET /api/v1/things` first.

Messages from the gateway (text frames, JSON):

| `type` | Content | When |
|---|---|---|
| `snapshot` | `things`: full list, same as `GET /api/v1/things` | Right after connecting |
| `state` | `thing`: the whole thing, with its new state | Anything about it changed (state, name, online, battery) |
| `added` | `thing` | A device paired or finished identifying itself |
| `removed` | `id` | A device left the network |
| `command_result` | `id`, `ok`, `error` (empty when ok) | A switch answered a command, or did not answer within 3 s |
| `button` | `id`, `button`, `press` | Every press of a wireless button, even when it repeats the previous one |

The client does not need to send anything. The gateway sends a WebSocket **ping** every 30 seconds, and closes a stream
that has not answered with a pong (or sent anything) for 90 seconds. Standard clients, including ESP-IDF's
`esp_websocket_client`, answer pings automatically. After a disconnect, reconnect with a growing delay (1 s, 2 s, 5 s,
up to 30 s). The new `snapshot` brings the client fully up to date.

## Limits

- The gateway's web server has 8 sockets in total, shared by browser tabs, API calls and event streams. Keep one event
  stream per controller, and reuse one HTTP connection for commands if your client allows it.
- Send one command per thing at a time. Repeating a command to the same switch before it answers replaces the earlier
  one.
- Plain HTTP: keys travel unencrypted on the home network. Do not expose the gateway to the internet or a guest WiFi.

## Try it

```bash
KEY=zgw_...   # from Settings → API keys
curl -H "Authorization: Bearer $KEY" http://hgw.local/api/v1/things
curl -X POST -H "Authorization: Bearer $KEY" -d '{"cmd":"toggle"}' http://hgw.local/api/v1/things/a4c1381122334401-1/command
websocat -H "Authorization: Bearer $KEY" ws://hgw.local/api/v1/events
```

Without the board: `python3 tools/web_mock_server.py --port 8080 --scenario mesh` serves the same API at
`http://127.0.0.1:8080/api/v1` and prints a test key at start.
