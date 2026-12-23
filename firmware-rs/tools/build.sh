#!/usr/bin/env bash
# Build the firmware and create the flash files:
#   tools/build.sh [chip] [cargo options]    chip: c6 (default), c5, s3, c3, s2, esp32
#   FLASH=8MB tools/build.sh c6              for a board with another flash size (4MB, 8MB, 16MB)
# Output in build/ (C6) or build/<chip>/: bootloader.bin  partition-table.bin  ota_data_initial.bin
#   zigbee_gateway.bin (the app, also used for OTA)
set -e
cd "$(dirname "$0")/.."
case "$1" in '' | -*) . tools/chip.sh ;; *) . tools/chip.sh "$1"; shift ;; esac
. tools/env.sh
cargo build --release --target $TARGET --target-dir $TDIR "$@"
T=$TDIR/$TARGET/release
mkdir -p $OUT
esptool.py --chip $MCU elf2image --flash_mode dio --flash_freq $FREQ --flash_size $FLASH \
  --elf-sha256-offset 0xb0 -o $OUT/zigbee_gateway.bin $T/zigbee_gateway >/dev/null
cp $T/bootloader.bin $OUT/
python "$IDF_PATH/components/partition_table/gen_esp32part.py" -q --flash-size $FLASH $PARTS $OUT/partition-table.bin
python "$IDF_PATH/components/partition_table/check_sizes.py" --offset 0x8000 partition --type app \
  $OUT/partition-table.bin $OUT/zigbee_gateway.bin
python -c "import sys; open(sys.argv[1],'wb').write(b'\xff'*0x2000)" $OUT/ota_data_initial.bin
ls -l $OUT/*.bin
