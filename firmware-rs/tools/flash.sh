#!/usr/bin/env bash
# Flash the firmware over USB. Run tools/build.sh with the same chip (and FLASH) first.
#   tools/flash.sh [chip]        flash everything (bootloader, partition table, otadata, app to ota_0)
#   tools/flash.sh [chip] app    flash only the app to ota_0
# Does not erase NVS: WiFi settings, web password, Zigbee network and device list are kept.
set -e
cd "$(dirname "$0")/.."
if [ "$1" = app ]; then set -- c6 app; fi
. tools/chip.sh "${1:-c6}"
. tools/env.sh
P=${PORT:-/dev/ttyACM0}
ARGS=(--chip $MCU -p "$P" -b 460800 --before default_reset --after hard_reset write_flash
  --flash_mode dio --flash_freq $FREQ --flash_size $FLASH)
if [ "$2" = "app" ]; then
  esptool.py "${ARGS[@]}" 0x40000 $OUT/zigbee_gateway.bin
else
  esptool.py "${ARGS[@]}" $BOOT_AT $OUT/bootloader.bin 0x8000 $OUT/partition-table.bin \
    0x29000 $OUT/ota_data_initial.bin 0x40000 $OUT/zigbee_gateway.bin
fi
