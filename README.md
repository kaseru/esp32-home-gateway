# Zigbee Gateway trên ESP32-C6

Gateway Zigbee chạy độc lập trên một bo ESP32-C6: tự lập mạng, ghép và điều khiển thiết bị (chủ yếu Tuya), có giao
diện web ngay trên mạch. Kế hoạch chi tiết: [plans/ZIGBEE_GATEWAY_PLAN.md](plans/ZIGBEE_GATEWAY_PLAN.md).

## Phiên bản đang dùng

| Thành phần | Phiên bản |
|---|---|
| ESP-IDF | v5.5.1 (cài ở `~/esp/esp-idf`) |
| ESP Zigbee SDK (`espressif/esp-zigbee-lib`) | 2.1.1, chốt trong `firmware/dependencies.lock` |
| Chip | ESP32-C6 QFN40 rev v0.2, flash 16 MB (Boya) |

## Cài đặt lần đầu

1. Cài ESP-IDF v5.5.1 theo hướng dẫn của Espressif vào `~/esp/esp-idf`, chạy `./install.sh esp32c6`.
2. Cho tài khoản mở được cổng serial: `sudo usermod -aG dialout $USER`, rồi đăng xuất và đăng nhập lại.
   Chưa đăng nhập lại được thì tạm dùng `sudo chmod 666 /dev/ttyACM0` (mất khi rút mạch).

## Build, nạp, xem log

```bash
cd firmware
source ~/esp/esp-idf/export.sh
idf.py build
idf.py -p /dev/ttyACM0 flash monitor     # thoát monitor: Ctrl+]
```

Cắm mạch vào cổng **UART** (chip CH343, máy nhận là `/dev/ttyACM0`).

Xóa sạch flash (mất mạng Zigbee, phải ghép lại mọi thiết bị): `idf.py -p /dev/ttyACM0 erase-flash`.

Chạy lệnh không cần mở monitor (reset mạch, đợi N giây đọc log, rồi gõ từng lệnh):

```bash
~/.espressif/python_env/idf5.5_py3.14_env/bin/python tools/serial_session.py /dev/ttyACM0 10 version sys
```

## Lệnh console

| Lệnh | Việc |
|---|---|
| `help` | Danh sách lệnh |
| `version` | Phiên bản firmware, ESP-IDF, Zigbee SDK |
| `sys` | Chip, MAC, thời gian chạy, RAM trống, lý do khởi động |
| `reboot` | Khởi động lại |

## Cấu trúc

- `firmware/`: dự án ESP-IDF.
  - `main/zb_gateway.c`: Zigbee Coordinator (lập mạng, giữ mạng qua khởi động lại).
  - `main/app_console.c`: console gỡ lỗi qua UART.
  - `partitions.csv`: NVS 128K (chứa cả dữ liệu mạng Zigbee), 2 vùng app 4 MB để cập nhật OTA, coredump, `www` 2 MB cho trang web.
  - `components/example_common`: tiện ích hẹn giờ lấy từ ví dụ của ESP Zigbee SDK.
- `tools/`: script hỗ trợ trên máy tính.
- `plans/`: kế hoạch.
