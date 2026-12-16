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

Sau lần nạp qua cáp đầu tiên có bản firmware này, các lần sau nạp qua WiFi được, không cần cắm cáp:

```bash
idf.py build && python3 ../tools/ota_upload.py            # mặc định gửi lên zgw.local, thêm --host <IP> nếu cần
```

Hoặc trên web: **Cài đặt → Hệ thống → Cập nhật firmware**, chọn `firmware/build/zigbee_gateway.bin`. Mật khẩu web lấy
từ biến `ZGW_PASSWORD` hoặc hỏi khi chạy, script không lưu lại. Bản mới phải tự xác nhận chạy ổn sau 60 giây; nếu nó
khởi động lại trước đó (treo, lỗi), bootloader quay về bản cũ.

Mở cổng serial sẽ reset mạch. Khi cắm USB vào máy tính mà không mở cổng, mạch có thể bị giữ reset (không phát WiFi):
khi dùng thật thì cắm sạc điện thoại; khi gỡ lỗi thì giữ cổng mở (monitor). Nên chạy thêm `stty -F /dev/ttyACM0 -hupcl`
sau mỗi lần cắm lại.

### Bản Rust (đang chuyển, xem `plans/RUST_PORT_PLAN.md`)

`firmware-rs/` là bản Rust, đủ chức năng như bản C (WiFi, web, OTA, Zigbee, thiết bị, bản đồ sóng), đang chạy thử
dài ngày. Dùng chung bảng phân vùng, NVS và giao diện web với bản C, nên nạp qua lại (kể cả qua web OTA) không mất cài
đặt hay mạng Zigbee. Phần gọi ESP-IDF và thư viện Zigbee C nằm ở `firmware-rs/src/`; logic thuần (giải mã ZCL, định
dạng lưu NVS, số đo) ở `crates/zgw-core/`, test trên máy bằng `cd crates/zgw-core && cargo test`. Cần toolchain `esp`
cài bằng `espup` và ESP-IDF v5.5.1 ở `~/esp/esp-idf`.

```bash
cd firmware-rs
tools/build.sh          # ra build/zigbee_gateway.bin (tên project giống bản C, OTA nhận được)
tools/flash.sh          # nạp USB: bootloader, bảng phân vùng, otadata, app vào ota_0
```

Nạp qua web: `python3 tools/ota_upload.py --host zgw.local --file firmware-rs/build/zigbee_gateway.bin`.
Quay lại bản C: nạp `firmware/build/zigbee_gateway.bin` qua web, hoặc `cd firmware && idf.py -p /dev/ttyACM0 flash`.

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

Kịch bản: `setup` (chưa cài), `login`, `fresh` (đã cài, chưa có thiết bị), `joined` (3 thiết bị), `mesh` (12 thiết bị,
có bản đồ sóng), `wififail`
(sai mật khẩu WiFi). Đổi bằng `?scenario=...` trên URL. Mật khẩu giả: `12345678`.

## Gỡ lỗi thiết bị lạ qua WiFi

`GET /api/zigbee/frames` (đã đăng nhập) trả về 32 gói ZCL gateway nhận gần nhất: thiết bị gửi, cluster, lệnh, sóng,
dữ liệu dạng hex. Dùng để xem thiết bị mới gửi gì trước khi viết phần giải mã cho nó.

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
| `zb_dev` | Danh sách thiết bị: hãng, model, sóng (LQI/RSSI), nối qua router nào |
| `zb_map` / `zb_map scan` | Xem / quét lại bản đồ sóng (ai nghe thấy ai, LQI bao nhiêu) |

## Cấu trúc

- `firmware/`: dự án ESP-IDF.
  - `main/zb_gateway.c`: Zigbee Coordinator (lập mạng, giữ mạng qua khởi động lại).
  - `main/wifi_mgr.c`: WiFi nhà, WiFi cài đặt, mDNS `zgw.local`; `main/captive_dns.c`: DNS cho trang cài đặt tự bật.
  - `main/web_server.c`: HTTP API, WebSocket, phục vụ trang web; `main/auth.c`: mật khẩu web và phiên đăng nhập.
  - `main/zb_devices.c`: danh sách thiết bị (đọc hãng/model kiểu gateway Tuya, lưu flash) và bản đồ sóng (Mgmt_Lqi).
  - `main/ota_mgr.c`: cập nhật firmware qua web (kiểm tra file, ghi vùng app còn lại, tự quay về bản cũ khi lỗi).
  - `main/app_console.c`: console gỡ lỗi qua UART.
  - `partitions.csv`: NVS 128K (chứa cả dữ liệu mạng Zigbee), 2 vùng app 4 MB để cập nhật OTA, coredump. Trang web gói sẵn trong firmware. Khoảng 7,7 MB flash cuối chưa chia, để dành.
  - `components/example_common`: tiện ích hẹn giờ lấy từ ví dụ của ESP Zigbee SDK.
- `web/`: giao diện web (font Be Vietnam Pro, giấy phép OFL trong `web/fonts/OFL.txt`).
- `tools/`: script hỗ trợ trên máy tính (`pack_web.py`, `web_mock_server.py`, `serial_session.py`, `ota_upload.py`).
- `plans/`: kế hoạch.
