# Plan: Zigbee gateway on ESP32-C6

## Goal

A standalone ESP32-C6 board: forms its own Zigbee network, lets about 15 devices (mostly Tuya) pair to it, and has a
web UI on the board itself to view, control, pair and name devices from a phone or computer on the same WiFi network.

Measured by: all 15 of your current devices can pair and each can be controlled/read for its main function; tapping on
the web changes the device state in under 1 second; when a device changes state (manual switch press, sensor report)
the web updates itself without reloading the page; after a power loss and replug, the network and device list are still
there; runs continuously for 72 hours without hanging.

## Agreed with you

- The gateway runs standalone, with no dependency on Home Assistant, Zigbee2MQTT or the cloud.
- Control through a web UI running on the board itself.
- About 15 devices per network: a single-chip ESP32-C6 is enough, no need for a two-chip S3 + H2 design.
- Devices are mostly Tuya, currently paired with a Tuya gateway. So Tuya support is the main work, not optional.
- A hobby project, not for sale: no certification needed, no custom board.
- 2026-12-15: build the web UI first, all settings done on the web. Order changed to: 1 → 2 → 7 → 8 (skeleton) → 3 → 4
  → 5 → 6 → 8 (device part) → 9 → 10. Each device phase (3–5) also does the matching web part instead of console only.

## Technical analysis

- **Role**: the gateway is the Coordinator of the Zigbee network (forms the network, holds the keys, sends commands).
  Tuya mains-powered sockets and switches act as Routers themselves, so the network extends its own coverage, no
  dedicated Router needed.
- **Devices on the Tuya gateway must be migrated**: each device must be reset to leave the Tuya gateway, then paired to
  the new gateway. After that the device is no longer in the Tuya/Smart Life app. So migrate devices one at a time, not
  all at once.
- **Tuya devices fall into two groups**:
  - Devices using standard Zigbee clusters (usually TS011F sockets, TS000x switches, some sensors): controlled like
    standard devices.
  - TS0601 models (`_TZE200_...`, `_TZE204_...`): use the private cluster 0xEF00, sending and receiving "datapoints"
    (DP). Each model has its own DP table (DP 1 is on/off, DP 2 is brightness...). A table is needed for each model you
    use.
- **Tip when pairing Tuya devices**: many Tuya devices only work/report correctly after a batch of Basic cluster
  attributes is read in a single request right after pairing (as the Tuya gateway does). Some devices (with a display,
  radiator valves) ask for the time and need the gateway to answer with time sync.
- **Source for DP tables**: the Zigbee2MQTT project (zigbee-herdsman-converters) has DP tables for thousands of Tuya
  models. Read it to look up DP meanings and write compact tables for your models ourselves; do not copy source code
  (GPL license).
- **WiFi and Zigbee share one radio** (coexistence table in the ESP-IDF docs): when Zigbee runs as
  Coordinator/Router, the board's own WiFi access point (SoftAP) can only broadcast the network name, phones **cannot
  join** (tested on the board: `ZGW-xxxx` is visible but cannot connect). Joining home WiFi (STA) alongside Zigbee
  works, but Espressif marks it "unstable"; for real products they recommend two chips (S3 + H2). For 15 devices in a
  hobby project this is acceptable, re-checked in phase 10. Consequence: while the setup WiFi is broadcasting, Zigbee
  must be temporarily off.
- **Web on the board**: use ESP-IDF's built-in HTTP server, real-time state updates over WebSocket. The web UI is
  written compactly in plain HTML/CSS/JS, compressed and embedded into the firmware, no heavy framework. Accessed at
  `zgw.local` (mDNS) or by IP.

## Done

- 2026-12-15 — Phase 1 done: builds with ESP-IDF v5.5.1 + esp-zigbee-lib 2.1.1, flashed to the board, console has
  `help`/`version`/`sys`/`reboot`. Part of phase 2 already in place: forms a new network on first boot (channel 15),
  reuses the old network on reboot (tested on the board); no commands yet to open/close permit join, view the network,
  or erase the network.
- 2026-12-15 — Phase 7 and the phase 8 skeleton (uncommitted at the time of writing, committed in this batch), tested on
  the board via the setup WiFi:
  - Setup mode: if there is no home WiFi, or home WiFi is lost for more than 5 minutes, reboot and broadcast `ZGW-xxxx`
    (open network, 192.168.4.1, the setup page pops up on the phone), Zigbee temporarily off. Once home WiFi is joined,
    after 2 minutes turn off `ZGW-xxxx` and turn on Zigbee. Tested: connecting a computer to `ZGW-xxxx`, opening the
    page, setting the password, scanning WiFi; tested the "lose WiFi for 5 minutes → back to setup mode" path.
  - Web: 3-step setup page (password → choose WiFi → done), login (5 wrong attempts lock for 30 seconds), Devices page
    (only shows newly joined devices so far), Zigbee Network (permit join with countdown), Settings (WiFi, change
    password, reboot), updates over WebSocket. Compressed web UI ~120 KB.
  - Console additions: `wifi`, `wifi_set`, `wifi_forget`, `web_reset`, `zb`, `zb_permit`.
  - Not yet tested: joining the real home WiFi (needs you to enter the password on the web), `zgw.local`, permit join
    via the web with a real device.

## General constraints

- Use the latest stable ESP-IDF and ESP Zigbee SDK at the start; record the versions in the README, do not upgrade
  midway.
- Base on Espressif's official examples (Coordinator, Gateway, HTTP server), change as little as possible, do not
  rewrite the Zigbee layer.
- Develop on your existing ESP32-C6 board (checked 2026-12-15): ESP32-C6 QFN40 chip revision v0.2, 16 MB flash,
  40 MHz crystal, flashed via the UART port (CH343 chip, seen by the host as `/dev/ttyACM0`), ESP-IDF v5.5.1 installed
  at `~/esp/esp-idf`.
- The Zigbee network key, WiFi password and web password are not committed to git.
- The web UI follows the `ui-design-system` skill, but kept lightweight because it is embedded in flash.

## Out of scope

- No MQTT, no Home Assistant integration, no cloud, no access from outside the home network.
- No phone app; phones use the browser.
- No automations (when sensor A reports, turn on light B) in this version.
- No PCB, enclosure or custom power supply design; no certification.
- No OTA firmware updates for child devices; OTA only for the gateway itself.
- No Thread/Matter, no Zigbee Green Power.
- Support only the Tuya models you actually have, nothing prepared for other models.

## Phases

### Phase 0 — 👤 Manual: prepare hardware and device list

- **Work**: buy 2 ESP32-C6-DevKitC-1 boards (one main, one spare). List the 15 devices in use in
  `docs/devices.md`: type (socket, 1/2/3-gang switch, light, door/motion/temperature-humidity sensor, curtain...),
  battery or mains powered, name in the Tuya app, where bought. Pick 3 devices of different types to migrate first as a
  trial: 1 socket, 1 wall switch, 1 battery sensor.
- **Verification**: `docs/devices.md` has all 15 rows; the 3 trial devices are chosen.

### Phase 1 — Project skeleton, build and flash

- **Work**: install ESP-IDF + ESP Zigbee SDK, create the firmware project for the C6 from the Coordinator example. The
  flash partition table has room for Zigbee data, NVS, two app partitions for OTA, and a partition for the web UI. The
  README covers install, build, flash and viewing logs. A console over the USB port for typing commands while
  debugging.
- **Verification**: builds without errors; the boot log prints the firmware version; typing `help` on the console shows
  the command list.

### Phase 2 — Form the Zigbee network and let devices pair

- **Work**: on first boot form a new network, on later boots reuse the old network. Console command to open permit
  join for N seconds (default 180) and to close it. Log when a device joins / leaves. Command to show network info
  (channel, PAN ID, device count) and a command to erase the network.
- **Verification**: reset a trial Tuya socket, open permit join, the log reports the device joined. Unplug and replug
  the gateway: the old network is reused, the socket does not need re-pairing.

### Phase 3 — Device interview and storage (with Tuya-specific handling)

- **Work**: when a device pairs, the gateway reads the Basic cluster the way the Tuya gateway does (many attributes in
  one request), gets the manufacturer name (in the form `_TZ3000_xxx`) and model (in the form `TS011F`), then queries
  the endpoint and cluster list. Battery devices often sleep, so query again when they wake if the first attempt was
  incomplete. Store the list (IEEE, short address, manufacturer, model, endpoints, clusters, name you assigned) in
  flash, update it when the address changes or the device leaves. Console commands: list, rename, delete device.
- **Verification**: pair the 3 trial devices; the list command shows the correct manufacturer/model/clusters; record
  each device's manufacturer + model in `docs/devices.md`; after a gateway reboot the list is still there.

### Phase 4 — Control devices using standard clusters

- **Work**: send on/off commands per endpoint (multi-gang switches have multiple endpoints), brightness, color
  temperature, color, curtains (open/close/stop/position). Sensors: bind to the gateway and configure reporting on
  change for temperature, humidity, motion, door, battery level; power metering for sockets if available. Keep the
  latest state of each device. Console commands to send commands and view state.
- **Verification**: from the console turn the socket and each button of the wall switch on/off; pressing the switch by
  hand makes the log report the new state; opening/closing the door sensor produces an event in the log.

### Phase 5 — Tuya datapoint support (cluster 0xEF00)

- **Work**: a common layer to receive and send Tuya DPs (bool, number, enum, string, bitmap types), answer time sync
  requests. A declaration table per model: which DP is which function, unit, divisor, read/write direction. Tuya state
  is thereby normalized to the same form as standard devices (on/off, brightness, temperature...), so the web does not
  need to distinguish them. Add a table for each TS0601 model you have, looking up DP meanings from Zigbee2MQTT.
  Unknown DPs are still logged (DP number, type, value) for manual probing.
- **Verification**: every TS0601 model with a table: controllable from the console, state reported in the correct unit
  (e.g. temperature 27.5, not 275); devices with a display show the correct time.

### Phase 6 — 👤 Manual: migrate all 15 devices

- **Work**: one by one, reset each remaining device out of the Tuya app and pair it to the new gateway, recording
  manufacturer + model in `docs/devices.md`. For any device that cannot be controlled yet, send the log to the agent to
  add a table in phase 5.
- **Verification**: all 15 devices are in the list and their main functions work via the console.

### Phase 7 — WiFi and web server

- **Work**: on first boot (or when no WiFi is configured) the gateway broadcasts its own WiFi `ZGW-xxxx` and
  temporarily turns off Zigbee (see the shared radio section); joining it shows a page to choose the home WiFi network
  and enter the password. After joining home WiFi, the gateway is named `zgw.local`. The HTTP server provides APIs:
  device list and state, sending commands, opening/closing permit join, renaming, deleting devices, system info;
  WebSocket pushes state changes and join/leave events. Login with a password set on first use. If WiFi drops for under
  5 minutes, Zigbee keeps running and WiFi reconnects automatically; beyond 5 minutes, return to setup mode.
- **Verification**: use a phone to configure WiFi via `ZGW-xxxx`; on a computer call the API with `curl` to turn the
  socket on/off; open a WebSocket tool and see events when pressing a switch by hand; turn off home WiFi for 3 minutes
  then back on, the gateway reconnects on its own and Zigbee is not turned off.

### Phase 8 — Web UI

- **Work**: the main page is a device list as cards, grouped by room or type; each card has controls suited to its type
  (on/off per button for switches, brightness/curtain sliders, sensor value + battery + last report). Pairing page:
  permit join button with countdown, new devices appear immediately and can be named right away. Device detail page:
  rename, assign room, delete, view technical info (model, clusters, signal strength). System page: WiFi, change
  password, Zigbee channel, version, firmware update. Works well on phones. The compressed web UI is embedded in the
  firmware, under 200 KB total.
- **Verification**: open `zgw.local` on a phone and control all 15 devices; pressing a switch by hand changes the card
  on the web without reloading; opening it on two machines at once updates both; take UI screenshots as required by the
  `ui-design-system` skill.

### Phase 9 — Stability and operations

- **Work**: firmware update by uploading a file on the system page, automatic rollback to the previous build if the new
  one fails to boot. Watchdog. Holding the BOOT button for 10 seconds erases the WiFi config and web password, holding
  it for 20 seconds also erases the Zigbee network. Status LED (no WiFi / permit join open / normal). A button to
  download a backup file (network key, PAN ID, channel, device list) and restore it onto another board, so the board can
  be replaced without re-pairing.
- **Verification**: an update that bumps the version number succeeds via the web; flashing a deliberately broken build
  rolls back to the old build automatically; back up, restore onto the spare board, devices are still controllable.

### Phase 10 — 👤 Manual: long-running test

- **Work**: run the gateway for 72 hours with all 15 devices, with a script on a computer calling the API to toggle a
  socket every minute, recording latency and failed commands.
- **Verification**: no unexpected reboots (check uptime on the system page); under 1% of commands fail; sensors never
  miss more than 2 consecutive report cycles; free memory does not trend downward.

## Risks / open questions

- Some newer Tuya devices may not offer full functionality outside the Tuya gateway; this will only be known after
  trial pairing in phases 3–6, in which case record it and skip that model.
- Tuya battery devices sometimes leave the network on their own if they were not read the Tuya way during pairing;
  phase 3 must test thoroughly with battery sensors.
- The ESP Zigbee SDK still changes its API between major versions; pin the version from phase 1.
- 👤 When the USB cable is plugged into a computer without the serial port open, the board is held in reset (no WiFi
  broadcast). For real use, plug it into a phone charger; when debugging, keep the serial port open.
- The web server and WiFi use RAM; if short, reduce the number of concurrent web connections (max 3 browsers).
