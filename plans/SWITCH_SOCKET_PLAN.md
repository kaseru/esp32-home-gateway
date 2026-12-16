# Plan: switch and socket support

## Goal

Wall switches (1/2/3 gang) and Zigbee sockets using standard clusters that are paired to the gateway can be turned
on/off from the web, each button separately. The state on the web always matches the device, including when pressed by
hand. Sockets with power metering show power, voltage, current and energy used.

Measured by:
- Tapping on the web changes the device in under 1 second.
- Pressing by hand on the device changes the card on the web in under 2 seconds, without reloading the page.
- After a gateway reboot, the state is shown correctly within 30 seconds.
- Measured power of a known load (e.g. a 60 W bulb) is off by less than 10%.

This plan is the detailed part of phase 4 and the device part of phase 8 in `plans/ZIGBEE_GATEWAY_PLAN.md`,
applied specifically to switches and sockets.

## Current state (2026-12-15, commit ba573e9 plus uncommitted work in progress)

- Done: manufacturer and model identification via the Basic cluster. Read commands are only sent to endpoint 1.
- Done: device list storage, signal map, updates over WebSocket.
- Done: decoding of Report Attributes and Read Attributes Response, but only temperature, humidity and battery are
  understood.
- Done: binding clusters to the gateway, but only for battery-powered sensors. Binding is split into steps, one step
  each time the sensor wakes.
- Missing: querying which endpoints a device has and which clusters each endpoint has. Multi-gang switches need this.
- Missing: sending commands to devices, keeping on/off state, reading power measurements.
- No `docs/devices.md` yet, so it is unknown which switch and socket models are present.
- `git pull` does not work: the `main` branch does not exist on the remote yet. This plan is written against the local
  code.

## General constraints

- Do not break what already works: device pairing, temperature sensors, signal map, WiFi.
- Change as little as possible. Reuse the existing framework:
  - Attribute decoding: add the new measurement types where temperature and humidity are decoded.
  - Bind and initial read: reuse the approach used for sensors, but mains-powered devices are always awake, so do all
    steps in one pass.
  - Push events to the web over the existing WebSocket.
- The web stays plain HTML/CSS/JS. No libraries, no build step. Total compressed web UI stays under 200 KB.
- UI follows the `ui-design-system` skill. After UI changes, take screenshots with `tools/web_mock_server.py` to check
  before committing.
- On/off state and power readings are kept only in RAM. Endpoint and cluster info is stored in flash.

## Out of scope

- No Tuya TS0601 switches and sockets (cluster 0xEF00). That belongs to phase 5 of the main plan.
- No lights: brightness, color, color temperature. No curtains.
- No timers, countdown off, automations, device groups (Zigbee group).
- No Tuya-specific settings: child lock, socket indicator LED, power-on state, button mode.
- No daily or monthly energy history, no charts. Only current values are shown.

## Phases

Implementation note (2026-12-15): `POST /api/devices/onoff` returns 202 immediately; the result and the "Device not
responding" error (after 3 seconds) go over the WebSocket `onoff_result`, because the web server has only one task and
cannot wait for a Zigbee response.

### Phase 0 — 👤 Manual: list existing switches and sockets

- **Work**:
  - Pair at least 1 socket with power metering, 1 single-gang switch and 1 two- or three-gang switch to the gateway.
    Preferably models with a neutral wire.
  - Record the manufacturer and model shown on the web (in the form `_TZ3000_xxx` / `TS011F`) in `docs/devices.md`.
  - Also record whether the device is mains- or battery-powered and whether it has power metering.
- **Verification**: `docs/devices.md` lists all the devices above. Any TS0601 model is marked to move to the main
  plan.

### Phase 1 — Query device endpoints and clusters ✅ (2026-12-15, not yet built/tested on the board)

- **Work**:
  - After a mains-powered device finishes device interview, the gateway queries its endpoint list, then asks each
    endpoint for its input/output clusters.
  - Store the result in flash, kept across reboots. A device that rejoins the network after a reset is queried again.
  - Battery-powered devices are not queried in this phase, so the working sensor flow is not broken.
  - From the result, classify automatically: On/Off (0x0006) on 1 endpoint is a socket or single-gang switch. On
    multiple endpoints is a multi-gang switch. Additionally having 0x0B04 or 0x0702 is a socket with power metering.
  - The device detail page on the web shows the endpoint and cluster list.
  - Add mock data in `tools/web_mock_server.py`.
- **Verification**:
  - A 2-gang switch shows 2 endpoints, each with 0x0006.
  - A socket with power metering additionally shows 0x0B04 or 0x0702.
  - Reboot the gateway: the info is still there, the log shows no re-query.

### Phase 2 — On/off from the web ✅ (2026-12-15, not yet built/tested on the board)

- **Work**:
  - Add an API that sends on, off, toggle commands to one endpoint of a device. Commands go through the Zigbee task.
  - If no response arrives within 3 seconds, the API reports the error "Device not responding".
  - Right after pairing and after each gateway boot, read the On/Off state of each endpoint so the web has an initial
    state.
  - Device card on the web:
    - Each endpoint with On/Off is a toggle. Multi-gang switches show multiple toggles, with default names
      "Button 1", "Button 2"…
    - Tapping flips the toggle immediately. If the device reports an error, revert the toggle and show a message.
  - State changes are pushed over WebSocket, so other machines with the web open see them too.
- **Verification**:
  - Turn the socket and each button of a 2-gang switch on/off from a phone: the device changes in under 1 second.
  - Open the web on two machines: tapping on one changes the other.
  - Unplug the socket, then tap on the web: after 3 seconds an error is shown and the toggle reverts to its old state.

### Phase 3 — State back to the web on manual press ✅ (2026-12-15, not yet built/tested on the board)

- **Work**:
  - For each endpoint with On/Off: bind the On/Off cluster to the gateway and configure reporting on state change.
    Some Tuya models reject the configure-reporting command but still report on their own after binding. This case is
    treated as normal, only logged.
  - On receiving an On/Off report, update the state and push it to the web.
  - In case a device does not report on its own: every 60 seconds, re-read the state of any mains-powered device that
    has not reported anything in that interval.
  - A mains-powered device that does not answer 3 consecutive reads is marked "Disconnected" on its card.
- **Verification**:
  - Press each button on the wall switch by hand: the web card changes in under 2 seconds.
  - Unplug the socket: within about 3 minutes the card shows "Disconnected".
  - Plug it back in: the card returns to normal with the correct state.

### Phase 4 — Socket power readings ✅ (2026-12-15, not yet built/tested on the board)

- **Work**:
  - For sockets with 0x0B04 or 0x0702: bind to the gateway, configure reporting, then read once immediately:
    - From 0x0B04: power, voltage, current.
    - From 0x0702: energy used.
    - The multiplier/divisor of each cluster.
  - Convert to W, V, A, kWh using the factors the device reports. If the factors cannot be read, use the TS011F
    defaults, looked up from Zigbee2MQTT, citing the source in a comment.
  - If the device does not report on its own, re-read every 60 seconds while the socket is on.
  - The socket card shows current power. The detail page shows all 4 values with the measurement time.
- **Verification**:
  - Plug in a bulb or a device with known power. The W value on the web is off by less than 10%, voltage is within
    210–240 V.
  - Turning the socket off brings power to 0 within 1 minute.
  - kWh increases gradually, without jumps.

### Phase 5 — 👤 Manual: test on real devices

- **Work**:
  - Flash the firmware, use every switch and socket in `docs/devices.md` via the web for 1 day.
  - For any model that does not work correctly (no report on manual press, wrong power factor), send the log and the
    contents of `/api/zigbee/frames` to the agent.
- **Verification**: every model in the list can be turned on/off and reports state correctly. For any model skipped,
  record the reason in `docs/devices.md`.

## Risks / open questions

- Some newer TS011F sockets only report power readings if read the Tuya way during pairing. If encountered, handle it
  per model in phase 4.
- Switches without a neutral wire are usually end devices, not routers, and respond more slowly. The under-1-second
  target may not be met for this type.
- Adding periodic reads increases network traffic. With about 15 devices and a 60-second cycle it is negligible, but
  check the logs during testing.
