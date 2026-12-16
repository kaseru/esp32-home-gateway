# Zigbee Gateway on ESP32-C6

A standalone Zigbee gateway running on an ESP32-C6 board: forms its own network, pairs and controls devices (mostly
Tuya), with a web UI served directly from the board. Detailed plan: [plans/ZIGBEE_GATEWAY_PLAN.md](plans/ZIGBEE_GATEWAY_PLAN.md).

## Versions in use

| Component | Version |
|---|---|
| ESP-IDF | v5.5.1 (installed at `~/esp/esp-idf`) |
| ESP Zigbee SDK (`espressif/esp-zigbee-lib`) | 2.1.1, pinned in `firmware/dependencies.lock` |
| Chip | ESP32-C6 QFN40 rev v0.2, 16 MB flash (Boya) |

## First-time setup

1. Install ESP-IDF v5.5.1 into `~/esp/esp-idf` following Espressif's guide, then run `./install.sh esp32c6`.
2. Allow your account to open the serial port: `sudo usermod -aG dialout $USER`, then log out and back in.
   Until you can log in again, use `sudo chmod 666 /dev/ttyACM0` temporarily (lost when the board is unplugged).

## Build, flash, view logs

```bash
cd firmware
source ~/esp/esp-idf/export.sh
idf.py build
idf.py -p /dev/ttyACM0 flash monitor     # exit monitor: Ctrl+]
```

Plug the board into the **UART** port (CH343 chip, shows up as `/dev/ttyACM0`).

Fully erase flash (loses the Zigbee network, every device must be paired again): `idf.py -p /dev/ttyACM0 erase-flash`.

Run commands without opening the monitor (resets the board, reads the log for N seconds, then types each command):

```bash
~/.espressif/python_env/idf5.5_py3.14_env/bin/python tools/serial_session.py /dev/ttyACM0 10 version sys
```

After the first cable flash of this firmware, later updates can be flashed over WiFi, no cable needed:

```bash
idf.py build && python3 ../tools/ota_upload.py            # sends to zgw.local by default, add --host <IP> if needed
```

Or on the web: **Settings → System → Firmware update**, choose `firmware/build/zigbee_gateway.bin`. The script takes the
web password from `ZGW_PASSWORD` or asks for it at runtime, and does not store it. The new version must confirm itself
as healthy after 60 seconds; if it restarts before that (hang, crash), the bootloader rolls back to the old version.

Opening the serial port resets the board. When USB is plugged into a computer without the port open, the board may be
held in reset (no WiFi): in real use, power it from a phone charger; when debugging, keep the port open (monitor). It is
a good idea to run `stty -F /dev/ttyACM0 -hupcl` after each re-plug.

### Rust version (port in progress, see `plans/RUST_PORT_PLAN.md`)

`firmware-rs/` is the Rust version, feature-complete with the C version (WiFi, web, OTA, Zigbee, devices, signal map),
currently in long-term testing. It shares the partition table, NVS and web UI with the C version, so flashing back and
forth (including via web OTA) keeps settings and the Zigbee network. Code calling ESP-IDF and the C Zigbee library lives
in `firmware-rs/src/`; pure logic (ZCL decoding, NVS storage format, measurements) is in `crates/zgw-core/`, tested on
the host with `cd crates/zgw-core && cargo test`. Requires the `esp` toolchain installed with `espup` and ESP-IDF
v5.5.1 at `~/esp/esp-idf`.

```bash
cd firmware-rs
tools/build.sh          # produces build/zigbee_gateway.bin (same project name as the C version, accepted by OTA)
tools/flash.sh          # USB flash: bootloader, partition table, otadata, app into ota_0
```

Flash over the web: `python3 tools/ota_upload.py --host zgw.local --file firmware-rs/build/zigbee_gateway.bin`.
Back to the C version: flash `firmware/build/zigbee_gateway.bin` over the web, or `cd firmware && idf.py -p /dev/ttyACM0 flash`.

## Gateway setup (on the web)

1. Power the board. If it has no home WiFi yet, it broadcasts an open WiFi `ZGW-xxxx` (last 4 characters of the MAC
   address). Zigbee is paused meanwhile, because the setup access point and Zigbee cannot run at the same time on this chip.
2. Connect your phone to `ZGW-xxxx`; the setup page opens automatically (if not, open `http://192.168.4.1`).
3. Set the admin password (8–64 characters), choose the home WiFi (2.4 GHz WiFi only), enter the WiFi password.
4. Switch the phone back to the home WiFi and open `http://zgw.local` (or the IP shown in the last step). 2 minutes
   later `ZGW-xxxx` turns off and Zigbee starts.

If the home WiFi is lost for more than 5 minutes, the gateway restarts back into step 1. Forgot the web password: type
`web_reset` on the console.

The web UI is available in English and Vietnamese, switchable in the UI; it defaults to the browser language.

**Status light** (Rust build only): the RGB LED (WS2812 on GPIO8) blinks green 3 times every time the board starts, so
you can tell it has power. **Settings → Status light** picks what it does next: stay dark (default), show the status
(steady green = normal, blue blinking = pairing open, red blinking = home WiFi lost, yellow blinking = setup WiFi on), or
stay off entirely, plus brightness and a button that blinks it white for 5 seconds to find the board. The C build does
not drive the LED.

**Wireless buttons** (Rust build only): battery scene switches such as the Tuya TS0041–TS0044 have no relay; each press
is a command sent to the gateway. The device list shows the last press (button, pressed once / twice / held), and the
device dialog lets you pick what each press does: turn on, turn off or toggle any plug or switch button. The gateway
runs these actions by itself (up to 32, saved in flash under `zbdev/rules`), even with no web page open. Standard
remotes that send On / Off / Toggle work too; their press kinds appear after the first press. API:
`POST /api/remote/action {remote, button, press, target: {ieee, ep, cmd} | null}`; each press is also pushed on the
WebSocket as `{"type": "button", ieee, button, press}`. In the mock server, `GET /api/mock/press?ieee=…&button=2`
simulates a press.

## Working on the web UI without the board

The web pages live in `web/` (plain HTML/CSS/JS). At build time, `tools/pack_web.py` compresses them and embeds them in
the firmware. Try the UI against a mock API:

```bash
python3 tools/web_mock_server.py --port 8080 --scenario fresh   # open http://127.0.0.1:8080
```

Scenarios: `setup` (not set up), `login`, `fresh` (set up, no devices), `joined` (3 devices), `mesh` (12 devices,
with signal map), `wififail` (wrong WiFi password). Switch with `?scenario=...` in the URL. Mock password: `12345678`.

## Debugging unknown devices over WiFi

`GET /api/zigbee/frames` (logged in) returns the last 32 ZCL frames received by the gateway: sender, cluster, command,
signal, data as hex. Use it to see what a new device sends before writing a decoder for it.

## Console commands

| Command | Action |
|---|---|
| `help` | List commands |
| `version` | Firmware, ESP-IDF and Zigbee SDK versions |
| `sys` | Chip, MAC, uptime, free RAM, reset reason |
| `reboot` | Restart |
| `wifi` | Home WiFi and setup WiFi status |
| `wifi_set <ssid> [password]` | Save home WiFi and connect |
| `wifi_forget` | Forget home WiFi, back to setup mode |
| `web_reset` | Clear the web password (set it again on the web) |
| `zb` | Zigbee network status, recently joined devices |
| `zb_permit [seconds]` | Open pairing (default 180), `0` to close |
| `zb_dev` | Device list: manufacturer, model, signal (LQI/RSSI), which router it connects through |
| `zb_map` / `zb_map scan` | Show / rescan the signal map (who hears whom, at what LQI) |

## Layout

- `firmware/`: ESP-IDF project.
  - `main/zb_gateway.c`: Zigbee Coordinator (forms the network, keeps it across restarts).
  - `main/wifi_mgr.c`: home WiFi, setup WiFi, mDNS `zgw.local`; `main/captive_dns.c`: DNS so the setup page opens automatically.
  - `main/web_server.c`: HTTP API, WebSocket, serves the web pages; `main/auth.c`: web password and login sessions.
  - `main/zb_devices.c`: device list (reads manufacturer/model the way the Tuya gateway does, stored in flash) and signal map (Mgmt_Lqi).
  - `main/ota_mgr.c`: firmware update over the web (checks the file, writes the other app partition, rolls back to the old version on failure).
  - `main/app_console.c`: debug console over UART.
  - `partitions.csv`: 128K NVS (also holds Zigbee network data), 2 × 4 MB app partitions for OTA updates, coredump. The web pages are bundled in the firmware. About 7.7 MB at the end of flash is unallocated, kept in reserve.
  - `components/example_common`: timer helpers taken from the ESP Zigbee SDK examples.
- `web/`: web UI (Be Vietnam Pro font, OFL license in `web/fonts/OFL.txt`).
- `tools/`: host helper scripts (`pack_web.py`, `web_mock_server.py`, `serial_session.py`, `ota_upload.py`).
- `plans/`: plans.
