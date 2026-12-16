#!/usr/bin/env bash
# Nạp firmware Rust qua USB. Chạy tools/build.sh trước.
#   tools/flash.sh        nạp mọi thứ (bootloader, bảng phân vùng, otadata, app vào ota_0)
#   tools/flash.sh app    chỉ nạp app vào ota_0
# Không xoá NVS: cài đặt WiFi, mật khẩu web, mạng Zigbee và danh sách thiết bị giữ nguyên.
set -e
cd "$(dirname "$0")/.."
. tools/env.sh
P=${PORT:-/dev/ttyACM0}
ARGS=(--chip esp32c6 -p "$P" -b 460800 --before default_reset --after hard_reset write_flash
  --flash_mode dio --flash_freq 80m --flash_size 16MB)
if [ "$1" = "app" ]; then
  esptool.py "${ARGS[@]}" 0x40000 build/zigbee_gateway.bin
else
  esptool.py "${ARGS[@]}" 0x0 build/bootloader.bin 0x8000 build/partition-table.bin \
    0x29000 build/ota_data_initial.bin 0x40000 build/zigbee_gateway.bin
fi
