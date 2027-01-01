# Home Gateway on ESP32

A standalone smart home gateway running on an ESP32 board (main target: ESP32-C6): forms its own Zigbee network, pairs
and controls Zigbee devices (mostly Tuya) and self-made Wi-Fi boards ([device-fw](device-fw/README.md)), with a web UI
served directly from the board. Detailed plan: [plans/ZIGBEE_GATEWAY_PLAN.md](plans/ZIGBEE_GATEWAY_PLAN.md).

## Versions in use

| Component | Version |
|---|---|
| ESP-IDF | v5.5.1 (installed at `~/esp/esp-idf`) |
| ESP Zigbee SDK (`espressif/esp-zigbee-lib`) | 2.1.1, pinned in `firmware-rs/components_<chip>.lock` |
| Rust | `esp` toolchain installed with `espup` |
| Main board | ESP32-C6 QFN40 rev v0.2, 16 MB flash (Boya) |

## Supported chips

| Chip | Build | Zigbee devices | Wi-Fi devices | Default flash size |
|---|---|---|---|---|
| ESP32-C6 | `tools/build.sh` | yes | yes | 16 MB |
| ESP32-C5 | `tools/build.sh c5` | yes | yes | 8 MB |
| ESP32-S3 | `tools/build.sh s3` | no | yes | 4 MB |
| ESP32-C3 | `tools/build.sh c3` | no | yes | 4 MB |
| ESP32-S2 | `tools/build.sh s2` | no | yes | 4 MB |
| ESP32 (classic) | `tools/build.sh esp32` | no | yes | 4 MB |

Only the ESP32-C6 has been run on a real board; the other builds compile and fit the flash but are untested on hardware.

- On a chip without a Zigbee radio the web page hides Zigbee pairing and says so; everything else works the same.
- ESP32-H2 and ESP32-P4 are not supported: they have no WiFi, and the gateway is set up and controlled over WiFi.
- Other flash sizes: `FLASH=8MB tools/build.sh c6`, and the same `FLASH=` for `tools/flash.sh` (4MB, 8MB, 16MB). The
  Zigbee firmware needs at least 8 MB, because two copies must fit for updates over WiFi.
- Files for chips other than the C6 go to `build/<chip>/`; flash them with `tools/flash.sh <chip>`.

## First-time setup

1. Install ESP-IDF v5.5.1 into `~/esp/esp-idf` following Espressif's guide, then run `./install.sh esp32c6`
   (`./install.sh all` to build for the other chips too).
2. Install the Rust `esp` toolchain with `espup`.
3. Allow your account to open the serial port: `sudo usermod -aG dialout $USER`, then log out and back in.
   Until you can log in again, use `sudo chmod 666 /dev/ttyACM0` temporarily (lost when the board is unplugged).

## Build, flash, view logs

The firmware is written in Rust in `firmware-rs/`. Code calling ESP-IDF and the C Zigbee library lives in
`firmware-rs/src/`; pure logic (ZCL decoding, NVS storage format, measurements) is in `crates/zgw-core/`, tested on the
host with `cd crates/zgw-core && cargo test`.

```bash
cd firmware-rs
tools/build.sh          # produces build/zigbee_gateway.bin (also used for OTA)
tools/flash.sh          # USB flash: bootloader, partition table, otadata, app into ota_0
tools/flash.sh c6 app   # USB flash: app only
```

Plug the board into the **UART** port (CH343 chip, shows up as `/dev/ttyACM0`).

Fully erase flash (loses the Zigbee network, every device must be paired again):
`esptool.py --chip esp32c6 -p /dev/ttyACM0 erase_flash`.

Read logs and run console commands (resets the board, reads the log for N seconds, then types each command):

```bash
~/.espressif/python_env/idf5.5_py3.14_env/bin/python tools/serial_session.py /dev/ttyACM0 10 version sys
```

After the first cable flash, later updates can be flashed over WiFi, no cable needed:

```bash
firmware-rs/tools/build.sh && python3 tools/ota_upload.py   # sends to hgw.local by default, add --host <IP> if needed
```

Or on the web: **Settings → System → Firmware update**, choose `firmware-rs/build/zigbee_gateway.bin`. The script takes
the web password from `ZGW_PASSWORD` or asks for it at runtime, and does not store it. The new version must confirm
itself as healthy after 60 seconds; if it restarts before that (hang, crash), the bootloader rolls back to the old version.

Opening the serial port resets the board. When USB is plugged into a computer without the port open, the board may be
held in reset (no WiFi): in real use, power it from a phone charger; when debugging, keep the port open. It is a good
idea to run `stty -F /dev/ttyACM0 -hupcl` after each re-plug.

The older C (ESP-IDF) build was removed; it is still in git history before this change. Its NVS format and partition
table are the same, so a board running it can be moved to the Rust build over web OTA and keeps its settings and
Zigbee network.

## Gateway setup (on the web)

1. Power the board. If it has no home WiFi yet, it broadcasts an open WiFi `ZGW-xxxx` (last 4 characters of the MAC
   address). Zigbee is paused meanwhile, because the setup access point and Zigbee cannot run at the same time on this chip.
2. Connect your phone to `ZGW-xxxx`; the setup page opens automatically (if not, open `http://192.168.4.1`).
3. Set the admin password (8–64 characters), choose the home WiFi (2.4 GHz WiFi only), enter the WiFi password.
4. Switch the phone back to the home WiFi and open `http://hgw.local` (or the IP shown in the last step). 2 minutes
   later `ZGW-xxxx` turns off and Zigbee starts.

If the home WiFi is lost for more than 5 minutes, the gateway restarts back into step 1. Forgot the web password: type
`web_reset` on the console.

The web UI is available in English and Vietnamese, switchable in the UI; it defaults to the browser language.

**Status light**: the RGB LED (WS2812 on GPIO8) blinks green 3 times every time the board starts, so
you can tell it has power. **Settings → Status light** picks what it does next: stay dark (default), show the status
(steady green = normal, blue blinking = pairing open, red blinking = home WiFi lost, yellow blinking = setup WiFi on), or
stay off entirely, plus brightness and a button that blinks it white for 5 seconds to find the board.

**Transmit power**: **Devices → Zigbee network → Radio channel** sets how strongly the gateway transmits (20 dBm by
default, saved in flash under `zbradio`). Lowering it can make far devices answer through a repeater instead of straight
to the gateway. API: `POST /api/zigbee/power {"dbm": 14}`; add `"save": false` to try a value until the next restart.

**Weak direct links**: the Zigbee library sends straight to any router that hears the gateway, even when the way back is
too weak. For routers the gateway hears below -95 dBm the firmware closes the direct way, for the library's own
acknowledgements too, and sends through a neighbor of the device, taken from the routing tables read by the map scan
(`zgw-core/src/relay.rs`). Battery devices behind such a router follow the same path. When a packet to a router is lost,
whatever its signal, the next one takes another way: the other relays, a path found by the library, or straight to it (a good direct link is given up only after two losses in
a row). The relays are kept in flash (`zbradio/relays`), so weak routers are reachable right after a restart.
A router that loses many packets and does not even hear the relay that sends to it gets a better one: the router it hears
best, as its own neighbor table says. The whole way (relay, that router, device) is then written into the packets.
`GET /api/zigbee/map` shows the way in use (`relays`) and how many packets arrived or were lost per device (`sent`).
This replaces a function inside the library (`--wrap` in `firmware-rs/build.rs`): check it again when updating
esp-zigbee-lib.

**Pairing**: a new device joins whatever it hears loudest, and the gateway is much louder than it can hear back. So the
gateway asks every plug and repeater to open pairing, one by one with a confirmation, and invites devices itself only 20
seconds out of every 60 (always when there is no router; `zgw-core/src/pairing.rs`). Routers that lose
many packets open 30 seconds after the others. A device that starts over gets the network key again at once. The pairing dialog shows how many
confirmed. Two more library functions are replaced for this (`--wrap`): a device reported by a router is accepted while
pairing is open, and the keys for it go through the relay of a weak router. API: `POST /api/zigbee/permit
{"seconds": 180}`; add `"via": <short address>` to open on one device only.

**Wireless buttons**: battery scene switches such as the Tuya TS0041–TS0044 have no relay; each press
is a command sent to the gateway. The device list shows the last press (button, pressed once / twice / held), and the
device dialog lets you pick what each press does: turn on, turn off or toggle any plug or switch button. The gateway
runs these actions by itself (up to 32, saved in flash under `zbdev/rules`), even with no web page open. Standard
remotes that send On / Off / Toggle work too; their press kinds appear after the first press. API:
`POST /api/remote/action {remote, button, press, target: {ieee, ep, cmd} | null}`; each press is also pushed on the
WebSocket as `{"type": "button", ieee, button, press}`. In the mock server, `GET /api/mock/press?ieee=…&button=2`
simulates a press.

**Roller shutters and curtains** (ZCL Window Covering 0x0102, e.g. Tuya TS130F): the list shows the position with
Up / Stop / Down buttons; the dialog adds a slider to move to a position, shown as % open (ZCL reports % closed).
Wireless buttons can open, close or stop a shutter too. API:
`POST /api/devices/cover {ieee, ep, action: open|close|stop|position, position: 0–100 % open}`.
Shutters that only speak the Tuya cluster (TS0601) are not supported yet.

**Alarm sensors** (ZCL IAS Zone 0x0500): door/window contact, water leak, smoke, motion, gas, vibration. At pairing the
gateway writes its address to the sensor and answers its enroll request, then shows the state (Open / Closed, Water
detected / Dry, Smoke detected / No smoke…) plus tamper and low-battery flags. Water, smoke, gas and CO alarms raise a
red alert at the top of the Devices page. Each change is pushed on the WebSocket as
`{"type": "zone", ieee, kind, alarm, tamper, battery_low}`; the zone type is saved in flash under `zbdev/ias`. In the
mock server, `GET /api/mock/zone?ieee=…&alarm=1` flips a sensor.

An alarm sensor can also drive other devices, like a wireless button ("door opens → turn on the hall light", "water
detected → turn off the pump plug"). The dialog offers one action when it triggers and one when it is back to rest; they
use the same rule store and API as the buttons, with `button: 1` and `press: "alarm"` or `"clear"`. After a restart,
only an alarm runs its action on the first report, so a "door closed" action does not fire on every boot.

## API for other controllers

Another device on the home network (a wall panel, another smart home hub) can list the Zigbee devices, receive their
changes live over a WebSocket and switch plugs, switches and shutters. Create a key for it in **Settings → API keys**;
the key cannot change WiFi, the password or the firmware. Full reference for client authors:
[docs/API.md](docs/API.md).

## Working on the web UI without the board

The web pages live in `web/` (plain HTML/CSS/JS). At build time, `tools/pack_web.py` compresses them and embeds them in
the firmware. Try the UI against a mock API:

```bash
python3 tools/web_mock_server.py --port 8080 --scenario fresh   # open http://127.0.0.1:8080
```

Scenarios: `setup` (not set up), `login`, `fresh` (set up, no devices), `joined` (3 devices), `mesh` (12 devices,
with signal map), `wififail` (wrong WiFi password), `nozigbee` (chip without Zigbee). Switch with `?scenario=...` in the URL. Mock password: `12345678`.

## Debugging unknown devices over WiFi

`GET /api/zigbee/frames` (logged in) returns the last 32 ZCL frames received by the gateway: sender, cluster, command,
signal, data as hex. Use it to see what a new device sends before writing a decoder for it.

`events` in the same answer lists the last network events: devices that joined (how, and through which router), left, or
could not be reached.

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
| `web_reset` | Clear the web password and API keys (set the password again on the web) |
| `zb` | Zigbee network status, recently joined devices |
| `zb_permit [seconds]` | Open pairing (default 180), `0` to close |
| `zb_dev` | Device list: manufacturer, model, signal (LQI/RSSI), which router it connects through |
| `zb_map` / `zb_map scan` | Show / rescan the signal map (who hears whom, at what LQI) |

## Layout

- `firmware-rs/`: firmware (Rust on ESP-IDF).
  - `src/zigbee_none.rs`: takes the place of `zigbee.rs` on chips without a Zigbee radio; `src/zigbee_types.rs`: shared types.
  - `src/zigbee.rs`: Zigbee Coordinator (forms the network, keeps it across restarts); `src/chan.rs`: channel moves.
  - `src/wifi.rs`: home WiFi, setup WiFi, mDNS `hgw.local`; `src/captive_dns.rs`: DNS so the setup page opens automatically.
  - `src/web.rs`, `src/httpd.rs`: HTTP API, WebSocket, serves the web pages; `src/auth.rs`: web password, login sessions, API keys.
  - `src/api.rs`: API for other controllers (`/api/v1`, see `docs/API.md`).
  - `src/devices.rs`: device list (stored in flash) and signal map (Mgmt_Lqi).
  - `src/ota.rs`: firmware update over the web (checks the file, writes the other app partition, rolls back on failure).
  - `src/console.rs`: debug console over UART; `src/led.rs`: status light.
  - `tools/chip.sh`, `sdkconfig.defaults.<chip>`: settings per chip; `partitions_4mb.csv`, `partitions_8mb.csv`: smaller flash.
  - `partitions.csv`: 128K NVS (also holds Zigbee network data), 2 × 4 MB app partitions for OTA updates, coredump. The web pages are bundled in the firmware. About 7.7 MB at the end of flash is unallocated, kept in reserve.
- `crates/zgw-core/`: pure logic shared by the firmware, tested on the host.
- `web/`: web UI (Be Vietnam Pro font, OFL license in `web/fonts/OFL.txt`).
- `tools/`: host helper scripts (`pack_web.py`, `web_mock_server.py`, `serial_session.py`, `ota_upload.py`).
- `docs/`: references (`API.md`).
- `plans/`: plans.
