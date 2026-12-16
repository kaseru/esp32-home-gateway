# Plan chuyển firmware gateway sang Rust

## Mục tiêu

Firmware gateway viết bằng Rust. C chỉ còn là thư viện gọi tới: ESP-IDF (WiFi, TCP/IP, NVS, OTA, web server) và
thư viện Zigbee của Espressif. Người dùng không phải làm lại gì: cùng giao diện web, cùng mạng Zigbee, thiết bị đã
ghép không phải ghép lại, cài đặt WiFi và mật khẩu web giữ nguyên.

Đo bằng:
- Nạp bản Rust qua trang web (OTA) đè lên bản C. Sau khi khởi động, mọi thiết bị đã ghép vẫn hiện đủ, cảm biến vẫn báo số đo,
  không phải ghép lại thiết bị nào.
- Mọi trang và mọi API web chạy như bản C. Các file trong `web/` không phải sửa.
- Có bảng so sánh với bản C đo trên cùng mạch: RAM trống, RAM trống thấp nhất, CPU %, dung lượng firmware.
- Chạy liên tục 3 ngày: không khởi động lại ngoài ý muốn, RAM trống thấp nhất không giảm dần.

## Hiện trạng (2026-12-16, commit d1b213f)

- Firmware C khoảng 4.700 dòng trong `firmware/main/`. Phần lớn nhất là danh sách thiết bị, giải mã ZCL và bản đồ
  sóng (khoảng 1.800 dòng), tiếp theo là web server (khoảng 850 dòng) và WiFi (khoảng 530 dòng).
- Đo trên mạch ngày 2026-12-15: dùng 151 KB trong khoảng 346 KB heap. Trống 194 KB, thấp nhất 183 KB. CPU khoảng 1%.
  Firmware 1,48 MB.
- Máy đã có toolchain Rust cho ESP (`espup`, toolchain `esp`, `ldproxy`) và ESP-IDF v5.5.1.
- Repo `kaseru/esp32-smart-home` đã chạy Rust trên ESP-IDF v5.5.1 với `esp-idf-svc`. Mẫu dùng lại được: cấu hình
  cargo, cách thêm component ESP-IDF từ xa và sinh lớp nối cho header C, cách nạp kèm bảng phân vùng, OTA, các dòng
  sdkconfig để tiết kiệm RAM.
- `plans/SWITCH_SOCKET_PLAN.md` (công tắc, ổ cắm) chưa làm. Plan này làm trước, công tắc và ổ cắm viết bằng Rust sau.

## Ràng buộc chung

- Mạch đang chạy bản C không được hỏng. Bản C giữ nguyên trong `firmware/` cho tới giai đoạn cuối. Lúc nào cũng nạp
  lại được bản C qua USB.
- Dùng chung một bảng phân vùng, chung khoá NVS và chung cách lưu dữ liệu với bản C. Nạp qua lại giữa hai bản không
  mất cài đặt, không mất mạng Zigbee.
- Bản Rust phải qua được kiểm tra firmware của bản C khi nạp qua web (tên project, chip), để lần chuyển đầu tiên
  làm qua OTA được.
- Chỉ dùng `unsafe` trong các module nối với C. Phần logic (thiết bị, ZCL, bản đồ sóng, web API) không dùng `unsafe`.
- Bí mật (mật khẩu WiFi, khoá mạng Zigbee, mật khẩu web) không vào repo, không in ra log.
- Mỗi giai đoạn thử trên mạch thật rồi mới commit.

## Không làm

- Không thay thư viện Zigbee của Espressif bằng stack Rust (zigbee-rs…). Có thể xét lại khi zigbee-rs có bản
  coordinator chạy độc lập trên C6.
- Không sửa giao diện web, không đổi API.
- Không thêm tính năng mới trong lúc chuyển: công tắc, ổ cắm, Tuya EF00 làm sau.
- Không làm Rust thuần không dùng ESP-IDF (esp-hal, esp-radio).
- Không cố giảm RAM trong lúc chuyển. Giảm RAM là việc riêng, xem mục rủi ro.

## Các giai đoạn

### 0. Gọn bảng phân vùng (làm trên bản C) (xong 2026-12-16)

**Việc làm:** bỏ vùng `www` (web đã gói trong firmware) và vùng `zb_fct` (thư viện Zigbee lưu vào `nvs`, không dùng
vùng này). Giữ `nvs` 128 KB vì mạng Zigbee và danh sách thiết bị lưu ở đây. Giữ `coredump` để đọc lỗi khi mạch bị
sập. Hai vùng firmware giữ 4 MB (đã chốt 2026-12-16; cần thì tăng sau, tối đa khoảng 7,9 MB mỗi vùng). `nvs`, `otadata`
và hai vùng firmware giữ nguyên vị trí để không mất dữ liệu và không đổi bản đang chạy.

**Cách kiểm tra:** nạp USB toàn bộ (bảng phân vùng và firmware). Sau khi khởi động: WiFi tự vào, đăng nhập web bằng
mật khẩu cũ, mọi thiết bị đã ghép còn đủ, cảm biến vẫn báo số. Nạp tiếp một bản qua web OTA thành công.

### 1. Khung Rust chạy được trên C6 (xong 2026-12-16)

**Việc làm:** tạo project Rust trong `firmware-rs/` cho ESP32-C6 trên ESP-IDF v5.5.1, dùng `esp-idf-svc`. Dùng chung
bảng phân vùng và các dòng sdkconfig của bản C. Có script build và script nạp. Firmware chỉ in log khởi động và đọc
được NVS. Ghi lại các lệnh build, nạp vào README.

**Cách kiểm tra:** build không cảnh báo. Nạp USB, log in ra phiên bản và số khoá đọc được trong NVS. Nạp lại bản C
thì chạy như cũ, không mất gì.

### 2. WiFi, cài đặt lần đầu, mDNS

**Việc làm:** chuyển WiFi sang Rust: điểm phát cài đặt khi chưa có WiFi (kèm DNS dẫn về trang cài đặt), vào WiFi nhà
bằng cài đặt có sẵn trong NVS, tự chuyển sang điểm phát mạnh hơn, mDNS `zgw.local`. Hành vi giống bản C.

**Cách kiểm tra:** nạp USB. Mạch tự vào WiFi nhà và nối vào điểm phát gần (sóng trên -67 dBm), `zgw.local` phân giải
được. Xoá cài đặt WiFi thì mạch phát điểm cài đặt, điện thoại vào được và lưu được WiFi.

### 3. Web server, đăng nhập, OTA, thông tin phần cứng

**Việc làm:** chuyển web server, đăng nhập bằng cookie, giới hạn đăng nhập sai, nạp firmware qua web (kèm quay lại
bản cũ khi lỗi), thông tin hệ thống (CPU, RAM, nhiệt độ chip, flash, NVS) và dòng lệnh qua cổng USB. Các API Zigbee
tạm trả trạng thái "chưa bật Zigbee".

**Cách kiểm tra:** đăng nhập bằng mật khẩu cũ. Trang Cài đặt hiện đủ thông tin WiFi và phần cứng. `ota_upload.py`
nạp được bản Rust mới. Nạp một bản hỏng (không đánh dấu chạy tốt) thì tự quay lại bản trước. Nạp từ bản C sang bản
Rust qua web được.

### 4. Lớp nối thư viện Zigbee

**Việc làm:** sinh lớp nối Rust cho header của thư viện Zigbee. Viết một module an toàn bên trên: khởi động mạng
coordinator theo cài đặt có sẵn trong NVS, mở ghép nối có hẹn giờ, nhận sự kiện (thiết bị vào, rời mạng, gói ZCL
thô), gửi lệnh ZDO và ZCL (đọc thuộc tính, bind, hỏi bảng hàng xóm). Mọi lời gọi thư viện Zigbee đi qua đúng một
task như bản C đang làm.

**Cách kiểm tra:** nạp bản Rust lên mạch đang có mạng. Log in đúng kênh 15, PAN 0x327A, không tạo mạng mới. Repeater
và cảm biến gửi gói lên, log in ra. Mở ghép nối thì ghép được một thiết bị đã reset.

### 5. Danh sách thiết bị, số đo, bản đồ sóng

**Việc làm:** chuyển phần thiết bị: lưu và đọc danh sách thiết bị trong NVS theo đúng định dạng của bản C, đọc hãng
và model, giải mã báo cáo nhiệt độ, độ ẩm, pin, các bước bind cho cảm biến, quét bản đồ sóng 5 phút một lần, quy đổi
LQI, bộ đệm gói thô cho API frames, đẩy sự kiện qua WebSocket. Phần giải mã ZCL có test chạy trên máy tính, dùng các
gói thật đã ghi lại.

**Cách kiểm tra:** test giải mã chạy qua trên máy. Trên mạch: trang Thiết bị hiện đủ thiết bị kèm tên đã đặt. Nhiệt
độ, độ ẩm, pin khớp với bản C trong một chu kỳ báo. Bản đồ sóng có repeater làm cha của cảm biến. Đưa cảm biến sang
phòng khác thì sóng đổi trong 5 phút.

### 6. 👤 Người làm: chạy thử dài ngày và so sánh

**Việc làm:** để bản Rust chạy 3 ngày với đủ thiết bị. Agent đo RAM trống, RAM thấp nhất, CPU %, dung lượng firmware
của cả hai bản trên cùng mạch, ghi bảng so sánh vào README.

**Cách kiểm tra:** sau 3 ngày, thời gian chạy trên web không bị reset, RAM trống thấp nhất không giảm dần, mọi thiết
bị vẫn báo số. Có bảng so sánh.

### 7. Bỏ bản C

**Việc làm:** xoá `firmware/` bản C, đổi tên `firmware-rs/` thành `firmware/`. Cập nhật README, các script trong
`tools/` và các plan đang trỏ tới file C (`SWITCH_SOCKET_PLAN.md`).

**Cách kiểm tra:** clone repo mới, làm theo README thì build và nạp được. `ota_upload.py` vẫn chạy.

## Rủi ro / câu hỏi còn mở

- Callback của thư viện Zigbee chạy trên task của nó. Truyền dữ liệu sang Rust sai cách sẽ gây lỗi bộ nhớ: phải chép
  dữ liệu ra ngay trong callback, không giữ con trỏ.
- Thư viện Zigbee cần chạy trên đúng task đã khởi động nó. Mọi lệnh từ web phải đẩy qua hàng đợi như bản C.
- RAM có thể tăng 10–20 KB, firmware tăng 0,3–0,6 MB. Nếu sau này cần RAM: repo kia tắt nạp code WiFi và FreeRTOS lên
  IRAM, tắt IPv6, được khoảng 35–40 KB. Đây là việc riêng, đo rồi mới quyết.
- Định dạng danh sách thiết bị trong NVS là struct C. Bản Rust phải đọc đúng từng byte, hoặc chuyển sang định dạng
  có số phiên bản và tự chuyển dữ liệu cũ khi khởi động lần đầu.
