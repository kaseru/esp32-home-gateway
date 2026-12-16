# Plan: API for other controllers (wall panel / smart home gateway)

## Goal

Another board on the home network (first user: the ESP32-S3 wall panel from `kaseru/esp32-smart-home`, which shows the
camera and buttons for doors, lights, blinds) can list the Zigbee devices on this gateway, see their state live and send
commands to them, without the web password and without a browser.

Measured by:
- With only an API key, `curl` can list devices, switch a plug on/off and receive the state change on the event stream.
- A press on the panel switches a plug in under 1 second; a hand press on the plug shows on the panel in under 2 seconds.
- A revoked key is refused (401) at once, including an event stream already open with it.
- The browser UI keeps working unchanged.

## Done (2026-12-16)

Phases 1–3 are implemented and tried on the mock server; phase 4 (real board) is still open. Reference for client
authors: `docs/API.md`. Differences from the first draft below:

- Endpoints are named `/api/v1/things` (one entry per controllable/readable endpoint), not `/devices`, to avoid
  confusion with the browser's `/api/devices`.
- Wrong keys do not count toward the password lockout: keys are 256-bit random, and a misconfigured panel must not lock
  the owner out of the web page.
- `state` events carry the whole thing, not only the changed fields (simpler for clients).
- Commands return `{id, cmd}`; switches answer with `command_result` keyed by thing id (no separate request id).
- The event stream checks the key after the WebSocket handshake (ESP-IDF answers it first): a bad key = closed at once.
- Shutters, door/leak/smoke sensors landed in the meantime (commit a7dd36b), so they are exposed already.

## State before this work (2026-12-16, commit 3569b1b plus uncommitted web/ changes)

- The JSON API already exists (`firmware-rs/src/web.rs`): device list, on/off, remote button actions, signal map. Every
  call needs the browser login cookie, and POSTs need an `X-Requested-With` header. No key for machines.
- On/off returns 202 at once; the result arrives on the WebSocket (`onoff_result`). Device reports only push a bare
  "devices changed" event, so a client has to fetch the whole list again.
- Devices controllable today: on/off endpoints (plugs, wall switches). Readable: temperature, humidity, battery,
  power metering, button presses. Blinds, leak, smoke and door sensors are not supported yet; the API will expose them
  once their device support lands (`device-support-priority`).
- The web server allows 8 open sockets; one panel keeping a WebSocket open uses one.
- The panel today talks Tuya LAN protocol to a Tuya hub; its widgets are blind (open/stop/close), switch, numeric
  sensor and on/off sensor.

## Constraints

- Do not break the browser UI or the existing `/api/...` calls; the new API sits beside them.
- Reuse the existing handlers, device snapshot and WebSocket push; no new server task, no MQTT broker.
- Plain HTTP on the home LAN, same as the web UI (the board cannot afford TLS server memory well).
- Keys are stored hashed in NVS; the full key is shown only once when created.

## Not doing

- MQTT, Home Assistant discovery, Matter, cloud access from outside the home.
- Admin actions over an API key: password, WiFi, OTA, reboot, channel move, pairing stay browser-only.
- Blind / leak / smoke / door device support itself (separate device work; this plan only reserves their shape).
- The panel firmware changes (done in the other repo; listed at the end only as the contract it must follow).

## Phases

### 1. API keys

- In Settings, a new "API keys" section: create a key with a label (e.g. "Wall panel"), list keys (label, created,
  last used), delete a key. At most 4 keys. UI strings through `t()` with Vietnamese translations.
- A key is a random 32-byte token shown once in a copyable box; only its hash is saved in NVS.
- Calls carrying `Authorization: Bearer <key>` are accepted on the external API (phase 2–3) without the cookie and
  without `X-Requested-With`. A wrong key gets 401 and counts toward the same lockout as wrong passwords.
- Changing the web password does not delete keys; deleting a key closes any event stream opened with it.
- Mock server: same key flow, fixed test key printed at start.

Check: create a key in the mock UI and on the board; `curl -H "Authorization: Bearer …" /api/v1/devices` gives 200,
without the header 401, after deleting the key 401. Browser login still works.

### 2. Simplified device API (`/api/v1/...`)

- `GET /api/v1/devices`: one entry per controllable or readable thing, keyed by a stable id `<ieee>/<ep>`, with name,
  kind (`switch`, `sensor`, `button`, later `cover`, `contact`, `leak`, `smoke`), online flag and current state
  (`on`, temperature, humidity, battery, power…). Internal details (clusters, LQI, parent) left out.
- `GET /api/v1/devices/<id>`: one entry.
- `POST /api/v1/devices/<id>/command` with `{"cmd": "on" | "off" | "toggle"}`; later `open | close | stop` and
  `{"cmd": "position", "value": 0–100}` for blinds. Returns 202 with a request id; the result comes on the event stream.
  Unknown command for that kind → 400 listing the allowed ones.
- Names and ids are those the user sets on the web; renaming does not change the id.
- Write `docs/API.md`: auth, every endpoint, every event, example `curl`, error codes, limits (one command in flight per
  device, ~8 sockets total).

Check: on the board with a real plug, `curl` toggle switches it; list shows the new state within 2 seconds; a sensor
shows temperature/battery; `docs/API.md` examples run as written against the mock.

### 3. Event stream

- `GET /api/v1/events` as a WebSocket, authenticated by the Bearer header (or `?key=` for clients that cannot set
  headers).
- On connect: one `snapshot` message with the same content as `GET /api/v1/devices`.
- Then small messages per change: `state` (id + changed fields) on every report or command result, `command_result`
  (request id, ok, error), `button` (id, button, press), `online` / `offline`, `added` / `removed`.
- The existing browser WebSocket keeps its current messages; device reports additionally produce the `state` message.
- Ping every 30 s; a client silent for 90 s is dropped so dead panels do not hold sockets.

Check: `websocat -H "Authorization: Bearer …" ws://zgw.local/api/v1/events` shows the snapshot, then a `state` line
within 2 seconds of pressing a plug by hand, and a `command_result` after a `curl` command. Unplugging the client's
network frees the socket within 2 minutes (seen in `sys` / status socket count).

### 4. 👤 Người làm: test with the panel (open)

- Flash the gateway, create a key, give it to the panel; run a day with the panel connected.

Check: the measures in Goal hold; the browser UI and button actions still work while the panel is connected; free RAM
in `sys` stays stable over the day.

## Contract for the panel repo (`kaseru/esp32-smart-home`, done there)

- A second widget source "ZGW" next to Tuya: gateway host (`zgw.local` or IP) + API key in its config page.
- Widgets pick a device id from `GET /api/v1/devices`; switch widgets send `on/off/toggle`, blind widgets
  `open/stop/close` once blinds are supported here, sensor widgets read state.
- One WebSocket to `/api/v1/events` for live state instead of polling; reconnect with backoff, re-read the snapshot.

## Risks / open questions

- Keys travel in clear over HTTP on the LAN; acceptable for a home network, not for an open/guest WiFi.
- Socket budget: browser tabs + panel + OTA share 8 sockets; more than one panel may need a higher limit.
- Blind control on the panel waits for blind support in this gateway (not yet started).
