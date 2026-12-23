#!/usr/bin/env bash
# Flash the Wi-Fi device over USB. Run tools/build.sh first.
#   tools/flash.sh [c3|c6|s3]   (default c3; port from PORT, default /dev/ttyACM0)
# Saved settings (WiFi, pins, gateway key) are kept; the merged zgw_device-<chip>.bin would overwrite them.
#   ERASE=1 tools/flash.sh      also wipe saved settings (WiFi, pins, gateway key)
set -e
cd "$(dirname "$0")/.."
. ../firmware-rs/tools/env.sh
CHIP=${1:-c3}
P=${PORT:-/dev/ttyACM0}
if [ "$ERASE" = 1 ]; then esptool.py --chip esp32$CHIP -p "$P" erase_flash; fi
esptool.py --chip esp32$CHIP -p "$P" -b 460800 write_flash 0x0 build/bootloader-$CHIP.bin \
  0x8000 build/partition-table.bin 0x10000 build/app-$CHIP.bin
echo "Open the serial log with: python -m serial.tools.miniterm $P 115200"
