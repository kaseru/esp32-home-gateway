# Plan: Wi-Fi devices (self-made ESP32-C3 boards) as gateway things

Status (2026-12-21): phases 1–3 and the board firmware (phase 3b) done; the pairing flow was checked against the real
gateway with the fake board. Phase 4 is left to the user.

## Goal

Self-made Wi-Fi boards (first one: an ESP32-C3 mini driving relays and reading inputs) join this gateway and show up as
ordinary **things** next to the Zigbee devices: same `/api/v1/things`, same event stream, same commands. The wall panel
(`kaseru/esp32-smart-home`) then controls them with no change on its side: widgets, automations, Apple Home and
Telegram alerts all work through its existing `zgw` source.

Measured by:
- A C3 board paired on the gateway web page appears in `GET /api/v1/things` with kind `switch` (or `contact`,
  `climate`), and on the panel's widget picker, without touching the panel firmware.
- A command from the panel switches the C3 relay in under 1 second; a press of the board's own button shows on the
  panel in under 1 second.
- Unplugging the board makes its things `online: false` within 90 seconds; plugging it back brings them online within
  10 seconds of the board getting Wi-Fi.
- With 8 Wi-Fi boards connected, the browser UI and the panel's event stream keep working (no extra web-server
  sockets used), and `heap_min` in `/api/v1/system` stays above 120 KB over a day.

## Constraints

- Do not break the Zigbee side, the browser UI, `/api/...` or `/api/v1/...`; panel clients must not need changes.
- The web server has only 8 sockets (`httpd.rs`), already shared by browser tabs and the panel. Wi-Fi boards must
  **not** hold web-server sockets: they talk to the gateway over **one UDP socket** (lwIP limit is 16 sockets in total).
- No MQTT broker, no TLS, no new long-running task if the existing ones can carry it; a small UDP receive task is
  acceptable if no existing task can block on a socket.
- Pure logic (message parsing/building, authentication, sequence checks, offline timing) goes in `crates/zgw-core/` with
  host tests, like the rest of the core.
- UI strings through `t()` with Vietnamese translations; the mock server keeps working for UI work without the board.

## Not doing

- Climate sensors on the board firmware (the protocol and gateway support `climate`; `device-fw` does not read any
  temperature sensor yet).
- OTA of the C3 boards through the gateway.
- Using Wi-Fi switches as targets of the gateway's wireless-button actions (can come later).
- Kinds other than `switch`, the alarm kinds (`contact`, `water`, `motion`, `other`…) and `climate`. Covers and
  metering stay Zigbee-only for now.
- Encryption of the traffic. Packets are authenticated (cannot be forged or replayed) but readable on the LAN, same
  level as the existing plain-HTTP API.

## Design decisions (contract for board firmware)

Written in full in `docs/WIFI_DEVICE_PROTOCOL.md`; summary:

- **Transport:** JSON over UDP, one datagram per message (under 512 bytes), gateway port **47800**. The board finds the
  gateway by broadcasting its hello to `255.255.255.255:47800` (or a fixed address set on the board), and goes back to
  broadcast after 3 unanswered hellos. The gateway answers to the source
  address of the last authentic packet, so a board changing IP needs nothing special.
- **Identity:** the board's Wi-Fi MAC widened to an EUI-64 (`ff:fe` in the middle) is its `ieee`, so thing ids keep the
  existing form `<16 hex>-<ep>`. Each relay / input / sensor of the board is one endpoint (1, 2, 3…).
- **Pairing:** "Add Wi-Fi device" on the gateway web opens a 2-minute window. An unpaired board sends `hello` every
  2 s; during the window the gateway lists it on the page (MAC, model, what it offers) and the user presses **Accept**.
  The gateway then answers `welcome` with a fresh random 32-byte device key, which the board stores. Outside the
  window, `hello` from unknown boards is ignored. Removing the device on the web sends `bye`; the board forgets its key.
- **Authentication:** after pairing, every packet carries a sequence number and an HMAC-SHA256 (truncated to 16 bytes)
  of the message with the device key. Each side drops packets with a bad MAC or a sequence number not greater than the
  last one accepted from that peer in the current session; a session starts with each `hello` (a fresh random session
  id from the board), so reboots on either side recover by themselves.
- **Messages:**

  | From → to | `t` | Content | When |
  |---|---|---|---|
  | board → gw | `hello` | MAC, model, firmware version, session id, list of endpoints (`ep`, `kind`) | boot, after losing the gateway, every 2 s while unpaired |
  | gw → board | `welcome` | device key (only during pairing) or just "ok" for a known board | answer to `hello` |
  | board → gw | `state` | `ep` + its state (`on`, `active`, `temperature`…), or all endpoints | any change, and all endpoints every 30 s as heartbeat |
  | gw → board | `ack` | sequence number acknowledged | answer to `state` |
  | gw → board | `cmd` | `ep`, `cmd` (`on`/`off`/`toggle`) | a command from the API or the web |
  | board → gw | `result` | command id `c` of the `cmd`, ok / error | right after acting; then a `state` |
  | gw → board | `bye` | — | device removed on the web |
  | gw → board | `rehello` | — (untagged) | tagged packet from a known board without a session (gateway restarted) |

- **Reliability:** `state` and `cmd` are resent up to 3 times, 300 ms apart, until acknowledged. A `cmd` not answered
  in 3 s gives `command_result` with an error on the event stream (same as Zigbee switches today).
- **Online:** a board is offline after 90 s without an authentic packet.
- **Board-side recommendation:** keep Wi-Fi modem sleep off (or minimum) on mains-powered boards; with power save the
  command delay can exceed 1 s.

## Phases

### 1. Protocol doc and core logic

- Write `docs/WIFI_DEVICE_PROTOCOL.md`: every message with a JSON example, how the HMAC is computed (exact bytes),
  sequence and session rules, timings, pairing flow, and a checklist for board firmware authors.
- In `zgw-core`: parse and build the messages, compute/check the MAC, sequence/session checks, the per-board record
  (key, endpoints, last state, last seen) and its NVS encoding, and the online/offline decision. Host tests for each,
  including forged MAC, replayed sequence, new session after reboot, unknown kind ignored.
- Add `tools/fake_wifi_device.py`: a script that plays a board (pair, report state, answer commands, simulate a button
  press from the keyboard). It is the reference implementation for board firmware and the test tool for phases 2–3.

Check: `cd crates/zgw-core && cargo test` passes; the doc's examples, fed to the core tests, give the documented MACs;
the fake script runs against nothing and prints the packets it would send.

### 2. Gateway accepts Wi-Fi boards

- UDP listener on port 47800 in the firmware; paired boards saved in NVS (at most 16), loaded at boot.
- Web page: "Add Wi-Fi device" button with the 2-minute window and the list of boards seen asking to join, each with
  **Accept**; paired Wi-Fi boards appear in the device list with a "Wi-Fi" badge, online state, IP, last seen, and can be
  renamed and removed like Zigbee devices.
- The relays of a Wi-Fi board can be switched from the web page like a Zigbee plug.
- Mock server: a couple of fake Wi-Fi boards in the scenarios, and the pairing window, so the UI can be built without
  the board.

Check: on the board, run `tools/fake_wifi_device.py --host zgw.local`, press Add, Accept it on the page; it shows
online; toggling it on the page prints the command in the script within 1 s; a keypress in the script flips the state
on the page within 1 s; stop the script → offline within 90 s; restart the gateway → the board is still listed and
comes back online without pairing again. A packet with a wrong key is logged and ignored.

### 3. Wi-Fi things in the external API

- Wi-Fi boards' endpoints are included in `GET /api/v1/things`, `GET /api/v1/things/<id>`, the `snapshot`, and produce
  `state`, `added`, `removed` and `command_result` events exactly like Zigbee things; `POST …/command` reaches them.
- `/api/v1/system` gains a Wi-Fi devices count (total / offline).
- Update `docs/API.md`: things may now come from Wi-Fi boards (no field changes; `model` is the board's model).

Check: with the fake board paired, `curl …/api/v1/things` lists it; `curl -X POST … {"cmd":"toggle"}` flips it and
`websocat` shows `command_result` then `state`; a keypress in the script shows as `state` within 1 s; removing it on the
web shows `removed`. Existing Zigbee things and their events are unchanged (compare a `things` dump before/after).

### 3b. Board firmware in `device-fw/`

- One firmware for ESP32-C3 / C6 / S3: relays, push buttons and alarm inputs on GPIOs, set as text on the board's own
  setup page (own WiFi `zgw-dev-XXXX`, http://192.168.4.1); pin text parsed in `zgw-core` (devcfg) with host tests.
- Button holds: 5 s → setup mode, 10 s → forget the gateway. Relay states restored after a power cut.
- `tools/build.sh c3|c6|s3` gives one image flashed at 0x0; `tools/flash.sh` flashes it over USB.

Check: `tools/build.sh c3` and `tools/build.sh c6` build without warnings.

### 4. 👤 Người làm: real C3 board and the panel

- Flash the gateway; flash a C3 board with `device-fw` (`tools/build.sh c3 && tools/flash.sh c3`), set WiFi and pins
  on its setup page; pair it; add a widget for it on the panel; run
  a day with the panel and the board connected, then plug in up to 8 boards (or 7 fake scripts + 1 real).

Check: the measures in Goal hold; Zigbee devices and the browser UI behave as before; `heap_min` stays above 120 KB.

## Risks / open questions

- The device key travels in clear once, in `welcome` during pairing; someone on the LAN at that moment could copy it.
  Acceptable for a home network, same as API keys over HTTP.
- Wi-Fi / Zigbee coexistence on the C6: the UDP traffic is tiny (heartbeat every 30 s per board), but measure Zigbee
  command latency with 8 boards connected in phase 4.
- Testing the fake board from a PC with a firewall (ufw): replies to a broadcast hello are dropped, so pass
  `--host <gateway IP>`. Real boards are not affected.
