#!/usr/bin/env bash
# Build firmware Rust và tạo các file nạp trong build/:
#   bootloader.bin  partition-table.bin  ota_data_initial.bin  zigbee_gateway.bin (cũng dùng cho OTA)
set -e
cd "$(dirname "$0")/.."
. tools/env.sh
cargo build --release "$@"
T=target/riscv32imac-esp-espidf/release
mkdir -p build
esptool.py --chip esp32c6 elf2image --flash_mode dio --flash_freq 80m --flash_size 16MB \
  --elf-sha256-offset 0xb0 -o build/zigbee_gateway.bin $T/zigbee_gateway >/dev/null
cp $T/bootloader.bin build/
# Dùng chung bảng phân vùng với bản C
python "$IDF_PATH/components/partition_table/gen_esp32part.py" -q ../firmware/partitions.csv build/partition-table.bin
python -c "open('build/ota_data_initial.bin','wb').write(b'\xff'*0x2000)"
ls -l build/*.bin
