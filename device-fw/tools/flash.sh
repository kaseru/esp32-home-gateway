#!/usr/bin/env bash
# Flash the Wi-Fi device over USB. Run tools/build.sh first.
#   tools/flash.sh [c3|c6|s3]   (default c3; port from PORT, default /dev/ttyACM0)
#   ERASE=1 tools/flash.sh      also wipe saved settings (WiFi, pins, gateway key)
set -e
cd "$(dirname "$0")/.."
. ../firmware-rs/tools/env.sh
CHIP=${1:-c3}
P=${PORT:-/dev/ttyACM0}
[ "$ERASE" = 1 ] && esptool.py --chip esp32$CHIP -p "$P" erase_flash
esptool.py --chip esp32$CHIP -p "$P" -b 460800 write_flash 0x0 build/zgw_device-$CHIP.bin
echo "Open the serial log with: python -m serial.tools.miniterm $P 115200"
