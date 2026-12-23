#!/usr/bin/env bash
# Build the Wi-Fi device firmware and one flash image for it:
#   tools/build.sh [c3|c6|s3]   (default c3)  ->  build/zgw_device-<chip>.bin, flashed at 0x0
set -e
cd "$(dirname "$0")/.."
. ../firmware-rs/tools/env.sh
CHIP=${1:-c3}
case "$CHIP" in
  c3) TARGET=riscv32imc-esp-espidf ;;
  c6) TARGET=riscv32imac-esp-espidf ;;
  s3) TARGET=xtensa-esp32s3-espidf ;;
  *) echo "Unknown chip '$CHIP' (use c3, c6 or s3)" >&2; exit 1 ;;
esac
MCU=esp32$CHIP cargo build --release --target $TARGET
T=target/$TARGET/release
mkdir -p build
cp $T/bootloader.bin build/bootloader-$CHIP.bin
esptool.py --chip esp32$CHIP elf2image --flash_mode dio --flash_freq 80m --flash_size 4MB \
  -o build/app-$CHIP.bin $T/zgw_device >/dev/null
python "$IDF_PATH/components/partition_table/gen_esp32part.py" -q partitions.csv build/partition-table.bin
esptool.py --chip esp32$CHIP merge_bin -o build/zgw_device-$CHIP.bin --flash_mode dio --flash_freq 80m \
  --flash_size 4MB 0x0 $T/bootloader.bin 0x8000 build/partition-table.bin 0x10000 build/app-$CHIP.bin >/dev/null
ls -l build/zgw_device-$CHIP.bin
