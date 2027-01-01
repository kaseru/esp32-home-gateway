# Wi-Fi device firmware

Turns an ESP32-C3, C6 or S3 board into a Wi-Fi device of the Zigbee gateway: relays, push buttons and sensors on plain
GPIOs, paired on the gateway web and shown there like Zigbee devices. One firmware for every board: which pin does
what is set on the board's setup page. Protocol: [docs/WIFI_DEVICE_PROTOCOL.md](../docs/WIFI_DEVICE_PROTOCOL.md).

## Build and flash

Needs the same toolchain as the gateway (`firmware-rs/tools/env.sh`).

```sh
tools/build.sh c3          # or c6, s3  ->  build/zgw_device-c3.bin
tools/flash.sh c3          # over USB, PORT=/dev/ttyACM0 by default; ERASE=1 also wipes saved settings
```

`tools/flash.sh` keeps the saved WiFi, pins and gateway key. For a new board, the single file `zgw_device-<chip>.bin`
flashed at `0x0` (ESP web flasher, `esptool.py write_flash 0x0 …`) works too, but it wipes those settings.

## First start

1. With no home WiFi saved, the board opens its own WiFi `zgw-dev-XXXX`. Join it and open `http://192.168.4.1`.
2. Pick the home network, type the password and the pin setup (see below), then **Save and restart**.
3. On the gateway web: **Devices → Add Wi-Fi device**, then **Add** next to the board.

Later changes need no button: open `http://<board address>` on the home WiFi (the address is in the device's details on the
gateway web). It asks for a login: user `admin`, password `admin` until you set another one on the page (do that: anyone on
the home WiFi can try the default). Saving restarts the board once. Forgot the password? Setup mode (hold a button for
5 s) opens the page without one.

Buttons (the BOOT button, or any button in the pin setup):

- short press: toggles that button's relay;
- hold 5 s, release: restarts into setup mode (WiFi `zgw-dev-XXXX` again, back to normal after 10 minutes);
- hold 10 s, release: forgets the gateway, so it can be paired again.

## Pin setup

The page has one row per GPIO: a name (up to 48 bytes, also shown on the gateway), what is wired to it, and its reading
right now. **Edit as text** shows the same setup as text, one endpoint per line, numbered in order (endpoint 1, 2, …)
unless `ep=` says otherwise:

```
switch 8 low btn=9     relay on GPIO 8, on when the pin is low; push button to GND on GPIO 9 toggles it
switch 10              relay on GPIO 10, on when high
contact 4              door contact on GPIO 4 (open = high, pulled up)
water 5 low            leak sensor on GPIO 5, wet = low
smoke 6 low            also: gas, co, motion, vibration
dust 3                 Winsen ZPH02 fine dust sensor (PM2.5) on GPIO 3, see below
dust 5 uart            Plantower PMS7003 fine dust sensor (PM1.0, PM2.5, PM10), its TX on GPIO 5, see below
dust 5 uart tx=6       the same, with GPIO 6 on its RX: rests between readings and lasts longer
fan 10 power=7         12 V fans: speed wire on GPIO 10, MOSFET for their power on GPIO 7, see below
ir 0                   infrared LED module on GPIO 0, remote control of a Daikin air purifier, see below
climate 5              DHT11 temperature / humidity sensor, data on GPIO 5
gas 0 analog           MQ-2 gas sensor, AO on GPIO 0 through a divider, see below
auto off               optional: do not look for sensors by itself, see below
switch 7 ep=5          stays endpoint 5 when lines before it are removed (the page writes this by itself)
name 4 Front door      optional: name of what is on GPIO 4, also for sensors found by themselves
model Garden-Pump      optional: model name shown on the gateway
gateway 192.168.1.2    optional: gateway address, when broadcast does not reach it
```

The default, `switch 8 low btn=9`, suits a bare ESP32-C3 SuperMini: the blue LED on GPIO 8 acts as the relay and the
BOOT button toggles it.

**Sensors found by themselves (ESP32-C3)**: on pins the setup leaves free, the board looks for these every 3 s. Each one
shows up on the gateway about 10 s after it is fitted and goes away when it is removed; no setup needed.

| Sensor | Pin | Endpoint |
|---|---|---|
| DHT11 | GPIO 4 | 11 |
| Motion (AM312, HC-SR501) | GPIO 3 | 12 |
| MQ-2, AO through the divider | GPIO 1 | 13 |

A motion sensor is noticed because its output sets the level of the pin (a weak high is enough), a gas sensor because it
holds the pin against the internal pull-up and pull-down. If one is not noticed, write its line in the setup. A DHT11 is also recognised at start on a pin set to `dust`.

**Fans (home-made air purifier)**: 4-wire 12 V PC fans, all speed (PWM) wires together on the `fan` GPIO through 1 kΩ,
their 12 V through a MOSFET module that switches on at 3.3 V, driven by the `power` GPIO. All grounds together. The
gateway web shows Off / Low / Medium / High / Auto (35, 60, 100 %). Auto follows a dust sensor on the same board: medium
above 25 µg/m³ of PM2.5, high above 80; without a reading it runs low. After a power cut the fan goes back to its last
mode. Without `power`, Off only sets the speed wire to 0 % and many fans keep turning slowly. Use it for 12 V only,
never for mains wiring.

**Infrared sender (Daikin air purifier)**: an LED module with its signal pin on the `ir` GPIO (high = light), pointed at
the machine. The gateway web then shows the buttons of the remote. The codes are those of the MC70L (remote ARC458A7) and work on the MC75JK-W too;
other models may use others. It cannot tell whether the machine is on, and Power turns it on as well as off: use it only
in sight of the machine. Several older Daikin models (MC75J, MC709 and others made 2006–2009) were recalled for a fire
risk; do not use those unless Daikin has repaired them.

**MQ-2 gas sensor**: VCC to 5V, GND to G, AO through 10 kΩ to the GPIO and 10 kΩ from the GPIO to GND (AO can reach 5 V,
which would damage the board). It reports nothing for the first 5 minutes (heater), then learns its level in clean air,
so start it the first time in a room without gas. Gas = its resistance fell under 40 % of clean air for 3 s. It is a
hobby sensor: it does not replace a certified gas or smoke alarm.

**ZPH02 dust sensor**: leave MOD open (PWM mode) before powering it, +5V to 5V, GND to G. Its RXD/SDA pin is the PM2.5
output and swings to 5 V, so bring it down with a divider: 10 kΩ from the sensor to the GPIO, 20 kΩ from the GPIO to GND.
Mount it upright (warm air pulls the dust through) and give it 5 minutes to warm up. The board averages 10 s and sends
µg/m³ from the curve in the manual, 5 to 410; 5 means "5 or less".

**PMS7003 dust sensor**: VCC to 5V (its fan needs it), GND to G, TX to the GPIO, and RX to a second GPIO (`tx=`, optional). Its signals are
3.3 V, no divider needed. One per board. On the sensor, the two VCC pins are at the end of the connector nearest the
corner. It reports PM1.0, PM2.5 and PM10 in µg/m³, the first time after 40 s.
Without the wire to RX it measures all the time. With it, it measures for a minute (30 s of that to warm up) every 5
minutes and its fan and laser are off in between; **Measure now** on the gateway web gives live values every 3 s, for 3
minutes. If it does not react to the sleep command (wire missing), the board goes on measuring all the time. Never open it (the manual forbids it); keep it at least 20 cm above the floor, away from kitchen and
bathroom, so that less dust and grease gets in.

The board also reports its chip temperature, WiFi signal, free RAM, uptime and last boot reason every 30 s; they show in
the device's details on the gateway web.

Relay states are kept in flash and restored after a power cut.
