# Wi-Fi device firmware

Turns an ESP32-C3, C6 or S3 board into a Wi-Fi device of the Zigbee gateway: relays, push buttons and sensors on plain
GPIOs, paired on the gateway web and shown there like Zigbee devices. One firmware for every board: which pin does
what is text set on the board's setup page. Protocol: [docs/WIFI_DEVICE_PROTOCOL.md](../docs/WIFI_DEVICE_PROTOCOL.md).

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

Buttons (the BOOT button, or any button in the pin setup):

- short press: toggles that button's relay;
- hold 5 s, release: restarts into setup mode (WiFi `zgw-dev-XXXX` again, back to normal after 10 minutes);
- hold 10 s, release: forgets the gateway, so it can be paired again.

## Pin setup

One endpoint per line, numbered in order (endpoint 1, 2, …):

```
switch 8 low btn=9     relay on GPIO 8, on when the pin is low; push button to GND on GPIO 9 toggles it
switch 10              relay on GPIO 10, on when high
contact 4              door contact on GPIO 4 (open = high, pulled up)
water 5 low            leak sensor on GPIO 5, wet = low
smoke 6 low            also: gas, co, motion, vibration
dust 3                 Winsen ZPH02 fine dust sensor (PM2.5) on GPIO 3, see below
model Garden-Pump      optional: model name shown on the gateway
gateway 192.168.1.2    optional: gateway address, when broadcast does not reach it
```

The default, `switch 8 low btn=9`, suits a bare ESP32-C3 SuperMini: the blue LED on GPIO 8 acts as the relay and the
BOOT button toggles it.

**ZPH02 dust sensor**: leave MOD open (PWM mode) before powering it, +5V to 5V, GND to G. Its RXD/SDA pin is the PM2.5
output and swings to 5 V, so bring it down with a divider: 10 kΩ from the sensor to the GPIO, 20 kΩ from the GPIO to GND.
Mount it upright (warm air pulls the dust through) and give it 5 minutes to warm up. The board averages 10 s and sends
µg/m³ from the curve in the manual, 5 to 410; 5 means "5 or less".

The board also reports its chip temperature, WiFi signal, free RAM, uptime and last boot reason every 30 s; they show in
the device's details on the gateway web.

Relay states are kept in flash and restored after a power cut.
