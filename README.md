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

Mở cổng serial sẽ reset mạch. Khi cắm USB vào máy tính mà không mở cổng, mạch có thể bị giữ reset (không phát WiFi):
khi dùng thật thì cắm sạc điện thoại; khi gỡ lỗi thì giữ cổng mở (monitor). Nên chạy thêm `stty -F /dev/ttyACM0 -hupcl`
sau mỗi lần cắm lại.

## Cài đặt gateway (trên web)

1. Cấp điện cho mạch. Mạch chưa có WiFi nhà thì phát WiFi mở `ZGW-xxxx` (4 ký tự cuối địa chỉ MAC). Lúc này Zigbee tạm
   tắt, vì WiFi phát riêng và Zigbee không chạy cùng lúc được trên chip này.
2. Điện thoại nối vào `ZGW-xxxx`, trang cài đặt tự bật (không tự bật thì mở `http://192.168.4.1`).
3. Đặt mật khẩu quản trị (8–64 ký tự), chọn WiFi nhà (chỉ WiFi 2,4 GHz), nhập mật khẩu WiFi.
4. Điện thoại về WiFi nhà, mở `http://zgw.local` (hoặc IP hiện ở bước cuối). 2 phút sau `ZGW-xxxx` tắt và Zigbee bật.

Mất WiFi nhà quá 5 phút thì gateway tự khởi động lại về bước 1. Quên mật khẩu web: gõ `web_reset` trên console.

## Làm giao diện web không cần mạch

Trang web nằm ở `web/` (HTML/CSS/JS thuần). Khi build, `tools/pack_web.py` nén lại và nhúng vào firmware. Thử giao
diện với API giả:

```bash
python3 tools/web_mock_server.py --port 8080 --scenario fresh   # mở http://127.0.0.1:8080
```

Kịch bản: `setup` (chưa cài), `login`, `fresh` (đã cài, chưa có thiết bị), `joined` (có thiết bị vừa vào), `wififail`
(sai mật khẩu WiFi). Đổi bằng `?scenario=...` trên URL. Mật khẩu giả: `12345678`.

## Lệnh console

| Lệnh | Việc |
|---|---|
| `help` | Danh sách lệnh |
| `version` | Phiên bản firmware, ESP-IDF, Zigbee SDK |
| `sys` | Chip, MAC, thời gian chạy, RAM trống, lý do khởi động |
| `reboot` | Khởi động lại |
| `wifi` | Trạng thái WiFi nhà và WiFi cài đặt |
| `wifi_set <tên> [mật khẩu]` | Lưu WiFi nhà và kết nối |
| `wifi_forget` | Xóa WiFi nhà, về chế độ cài đặt |
| `web_reset` | Xóa mật khẩu web (đặt lại trên web) |
| `zb` | Trạng thái mạng Zigbee, thiết bị vừa vào |
| `zb_permit [giây]` | Mở ghép (mặc định 180), `0` để đóng |

## Cấu trúc

- `firmware/`: dự án ESP-IDF.
  - `main/zb_gateway.c`: Zigbee Coordinator (lập mạng, giữ mạng qua khởi động lại).
  - `main/wifi_mgr.c`: WiFi nhà, WiFi cài đặt, mDNS `zgw.local`; `main/captive_dns.c`: DNS cho trang cài đặt tự bật.
  - `main/web_server.c`: HTTP API, WebSocket, phục vụ trang web; `main/auth.c`: mật khẩu web và phiên đăng nhập.
  - `main/app_console.c`: console gỡ lỗi qua UART.
  - `partitions.csv`: NVS 128K (chứa cả dữ liệu mạng Zigbee), 2 vùng app 4 MB để cập nhật OTA, coredump, `www` 2 MB cho trang web.
  - `components/example_common`: tiện ích hẹn giờ lấy từ ví dụ của ESP Zigbee SDK.
- `web/`: giao diện web (font Be Vietnam Pro, giấy phép OFL trong `web/fonts/OFL.txt`).
- `tools/`: script hỗ trợ trên máy tính (`pack_web.py`, `web_mock_server.py`, `serial_session.py`).
- `plans/`: kế hoạch.
