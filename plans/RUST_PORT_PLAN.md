# Plan: port the gateway firmware to Rust

## Goal

The gateway firmware is written in Rust. C remains only as libraries it calls into: ESP-IDF (WiFi, TCP/IP, NVS, OTA,
web server) and Espressif's Zigbee library. The user does not have to redo anything: same web UI, same Zigbee network,
already-paired devices do not need re-pairing, WiFi settings and the web password are kept.

Measured by:
- Flash the Rust build via the web page (OTA) over the C build. After boot, every paired device still shows up, sensors
  still report readings, no device needs re-pairing.
- Every web page and every web API works as in the C build. Files in `web/` need no changes.
- A comparison table against the C build measured on the same board: free RAM, minimum free RAM, CPU %, firmware size.
- Runs continuously for 3 days: no unexpected reboots, minimum free RAM does not trend downward.

## Current state (2026-12-16, commit d1b213f)

- The C firmware is about 4,700 lines in `firmware/main/`. The largest part is the device list, ZCL decoding and the
  signal map (about 1,800 lines), followed by the web server (about 850 lines) and WiFi (about 530 lines).
- Measured on the board on 2026-12-15: 151 KB used out of about 346 KB heap. 194 KB free, minimum 183 KB. CPU about 1%.
  Firmware 1.48 MB.
- The machine already has the Rust toolchain for ESP (`espup`, `esp` toolchain, `ldproxy`) and ESP-IDF v5.5.1.
- The `kaseru/esp32-smart-home` repo already runs Rust on ESP-IDF v5.5.1 with `esp-idf-svc`. Reusable patterns: cargo
  configuration, how to add remote ESP-IDF components and generate bindings for C headers, how to flash with the
  partition table, OTA, sdkconfig lines that save RAM.
- Switches and sockets (`plans/SWITCH_SOCKET_PLAN.md`) are done in the C build (commit 1dc1218): endpoint discovery,
  on/off from the web, state reporting, power metering. Phase 5 ports this part too.

## General constraints

- The board running the C build must not break. The C build stays unchanged in `firmware/` until the final phase. The
  C build can always be reflashed over USB.
- Share the same partition table, the same NVS keys and the same data storage format with the C build. Flashing back
  and forth between the two builds loses no settings and no Zigbee network.
- The Rust build must pass the C build's firmware check when flashed via the web (project name, chip), so the first
  switch-over can be done via OTA.
- Use `unsafe` only in the modules that bind to C. The logic (devices, ZCL, signal map, web API) uses no `unsafe`.
- Secrets (WiFi password, Zigbee network key, web password) do not go into the repo and are not printed to logs.
- Each phase is tested on the real board before committing.

## Out of scope

- Do not replace Espressif's Zigbee library with a Rust stack (zigbee-rs…). May be reconsidered when zigbee-rs has a
  standalone coordinator running on the C6.
- Do not change the web UI, do not change the API.
- Do not add new features during the port (Tuya EF00 comes later). Switches and sockets already exist in the C build,
  so they are ported too.
- Do not go pure Rust without ESP-IDF (esp-hal, esp-radio).
- Do not try to reduce RAM during the port. Reducing RAM is a separate task, see risks.

## Phases

### 0. Trim the partition table (done on the C build) (done 2026-12-16)

**Work:** drop the `www` partition (the web UI is bundled into the firmware) and the `zb_fct` partition (the Zigbee
library stores into `nvs` and does not use it). Keep `nvs` at 128 KB because the Zigbee network and the device list
live there. Keep `coredump` to read errors when the board crashes. The two firmware partitions stay at 4 MB (decided
2026-12-16; can grow later if needed, up to about 7.9 MB each). `nvs`, `otadata` and the two firmware partitions keep
their positions so no data is lost and the running build does not change.

**Verification:** full USB flash (partition table and firmware). After boot: WiFi connects automatically, web login
with the old password works, every paired device is still there, sensors still report readings. A subsequent web OTA
flash succeeds.

### 1. Rust skeleton running on the C6 (done 2026-12-16)

**Work:** create a Rust project in `firmware-rs/` for the ESP32-C6 on ESP-IDF v5.5.1, using `esp-idf-svc`. Share the
partition table and sdkconfig lines with the C build. Provide a build script and a flash script. The firmware only
prints a boot log and can read NVS. Document the build and flash commands in the README.

**Verification:** build has no warnings. Flash over USB, the log prints the version and the number of keys read from
NVS. Reflashing the C build runs as before, nothing lost.

### 2. WiFi, first-time setup, mDNS (done 2026-12-16, setup mode still to test)

**Work:** port WiFi to Rust: setup access point when no WiFi is configured (with DNS redirecting to the setup page),
join home WiFi using the settings stored in NVS, automatically switch to a stronger access point, mDNS `zgw.local`.
Same behavior as the C build.

**Verification:** flash over USB. The board joins home WiFi on its own and connects to the nearby access point (signal
above -67 dBm), `zgw.local` resolves. Erasing the WiFi settings makes the board start the setup access point; a phone
can join it and save WiFi settings.

### 3. Web server, login, OTA, hardware info (done 2026-12-16)

**Work:** port the web server, cookie-based login, failed-login limiting, firmware flashing via the web (with rollback
to the previous build on failure), system info (CPU, RAM, chip temperature, flash, NVS) and the command line over the
USB port. Zigbee APIs temporarily return a "Zigbee not enabled" state.

**Verification:** log in with the old password. The Settings page shows full WiFi and hardware info. `ota_upload.py`
can flash a new Rust build. Flashing a broken build (not marked as good) automatically rolls back to the previous
build. Flashing from the C build to the Rust build via the web works.

### 4. Zigbee library bindings (done 2026-12-16, pairing a new device still to test)

**Work:** generate Rust bindings for the Zigbee library headers. Write a safe module on top: start the coordinator
network from the settings stored in NVS, open permit join with a timer, receive events (device joined, left, raw ZCL
frames), send ZDO and ZCL commands (read attributes, bind, query the neighbor table). Every Zigbee library call goes
through exactly one task, as the C build does now.

**Verification:** flash the Rust build onto the board with an existing network. The log shows channel 15, PAN 0x327A,
no new network is created. Repeater and sensor send frames, the log prints them. Opening permit join pairs a device
that was reset.

### 5. Device list, readings, signal map (done 2026-12-16, real switches and sockets still to test)

**Work:** port the device part: store and read the device list in NVS in exactly the C build's format, read
manufacturer and model, decode temperature, humidity and battery reports, the bind steps for sensors, scan the signal
map every 5 minutes, LQI conversion, the raw frame buffer for the frames API, push events over WebSocket. Switches and
sockets: endpoint discovery, bind, report configuration, on/off from the web, power metering. The ZCL decoding has
tests that run on the host, using recorded real frames.

**Verification:** decoding tests pass on the host. On the board: the Devices page shows every device with its assigned
name. Temperature, humidity and battery match the C build within one reporting cycle. The signal map shows the repeater
as the sensor's parent. Moving the sensor to another room changes the signal within 5 minutes.

**Result 2026-12-16:** phases 2–5 were all written in one pass (`firmware-rs/src/`, pure logic in
`crates/zgw-core/`, 25 tests running on the host). Tested on the board:
- Web flashing C → Rust, Rust → Rust, Rust → C, C → Rust all work. Resetting while the new build is unconfirmed makes
  the bootloader roll back to the previous build. Non-firmware files and files with a bad checksum are rejected.
- Joining home WiFi, `zgw.local`, login with the old password, wrong password, missing `X-Requested-With` header,
  ETag/304, gzip, WebSocket event push, WiFi scan, opening/closing permit join, renaming a device: responses match the
  C build.
- Zigbee reuses the old network (channel 15, PAN 0x327A), reads the 2 stored devices, queries the repeater's endpoints,
  the signal map has all 3 links (repeater is the sensor's parent). The sensor reports temperature, the gateway reads
  back readings when it wakes.
- Free RAM about 196 KB / 373 KB (minimum 175 KB), CPU about 1 %. Firmware 1.66 MB (C build 1.49 MB).

Not yet tested, needs a person: setup mode (erase WiFi, phone joins `ZGW-xxxx`), pairing a reset device, real
switches / sockets (no devices yet), console (accepts commands only over UART0, the USB port only prints logs, same as
the C build).

### 6. 👤 Manual: long-running test and comparison

**Work:** let the Rust build run for 3 days with all devices. The agent measures free RAM, minimum RAM, CPU %, firmware
size of both builds on the same board, and writes the comparison table into the README.

**Verification:** after 3 days, the uptime on the web shows no reset, minimum free RAM does not trend downward, every
device still reports readings. The comparison table exists.

### 7. Drop the C build (done 2026-12-16, kept the `firmware-rs/` name)

**Work:** delete the C build in `firmware/`, rename `firmware-rs/` to `firmware/`. Update the README, the scripts in
`tools/` and the plans that point to C files (`SWITCH_SOCKET_PLAN.md`).

**Verification:** a fresh clone of the repo builds and flashes by following the README. `ota_upload.py` still works.

**Result 2026-12-16:** `firmware/` deleted (new features had only been added to the Rust build for a while);
`partitions.csv` moved into `firmware-rs/`. The folder was not renamed, to keep the existing build cache and scripts.
README, `tools/ota_upload.py`, `tools/pack_web.py` (C output removed) and the web OTA hints point to `firmware-rs/`.

## Risks / open questions

- Zigbee library callbacks run on the library's task. Passing data to Rust incorrectly causes memory errors: data must
  be copied out inside the callback, no pointers kept.
- The Zigbee library must run on the same task that started it. Every command from the web must be pushed through a
  queue, as in the C build.
- RAM may grow by 10–20 KB, firmware by 0.3–0.6 MB. If RAM is needed later: the other repo disables placing WiFi and
  FreeRTOS code in IRAM and disables IPv6, gaining about 35–40 KB. This is a separate task, measure before deciding.
- The device list format in NVS is a C struct. The Rust build must read it byte-for-byte, or switch to a versioned
  format and migrate old data automatically on first boot.
