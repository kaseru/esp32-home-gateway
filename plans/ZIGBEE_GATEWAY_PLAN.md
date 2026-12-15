# Plan Zigbee Gateway trên ESP32-C6

## Mục tiêu

Một bo ESP32-C6 chạy độc lập: tự lập mạng Zigbee, cho khoảng 15 thiết bị (chủ yếu là hàng Tuya) ghép vào, và có
giao diện web ngay trên mạch để xem, điều khiển, ghép, đặt tên thiết bị từ điện thoại hoặc máy tính cùng mạng WiFi.

Đo bằng: cả 15 thiết bị anh đang có ghép vào được và mỗi thiết bị điều khiển/đọc được đúng chức năng chính; bấm trên
web thì thiết bị đổi trạng thái dưới 1 giây; thiết bị đổi trạng thái (bấm công tắc tay, cảm biến báo) thì web tự cập
nhật không phải tải lại trang; mất điện cắm lại thì mạng và danh sách thiết bị vẫn còn; chạy liên tục 72 giờ không
treo.

## Đã chốt với anh

- Gateway chạy độc lập, không phụ thuộc Home Assistant, Zigbee2MQTT hay cloud.
- Điều khiển qua giao diện web chạy ngay trên mạch.
- Khoảng 15 thiết bị một mạng: ESP32-C6 một chip đủ sức, không cần làm hai chip S3 + H2.
- Thiết bị chủ yếu là Tuya, hiện đang ghép với gateway Tuya. Vì vậy phần hỗ trợ Tuya là việc chính, không phải tùy chọn.
- Làm cho vui, không bán: không cần chứng nhận, không làm mạch riêng.
- 2026-12-15: làm giao diện web trước, mọi cài đặt làm trên web. Thứ tự làm đổi thành: 1 → 2 → 7 → 8 (khung) → 3 → 4
  → 5 → 6 → 8 (phần thiết bị) → 9 → 10. Mỗi giai đoạn thiết bị (3–5) làm luôn phần web tương ứng thay vì chỉ console.

## Phân tích kỹ thuật

- **Vai trò**: gateway là Coordinator của mạng Zigbee (lập mạng, giữ khóa, gửi lệnh). Ổ cắm, công tắc cắm điện lưới
  của Tuya tự làm Router, nên mạng tự phủ rộng ra, không cần làm Router riêng.
- **Thiết bị đang ở gateway Tuya phải chuyển sang**: mỗi thiết bị phải reset để rời gateway Tuya rồi ghép vào gateway
  mới. Sau đó thiết bị không còn trong app Tuya/Smart Life nữa. Nên chuyển từng thiết bị một, không chuyển hết một lúc.
- **Thiết bị Tuya chia làm hai nhóm**:
  - Nhóm dùng cluster chuẩn Zigbee (thường là ổ cắm TS011F, công tắc TS000x, một số cảm biến): điều khiển như thiết
    bị chuẩn.
  - Nhóm model TS0601 (`_TZE200_...`, `_TZE204_...`): dùng cluster riêng 0xEF00, gửi nhận "datapoint" (DP). Mỗi
    model có bảng DP riêng (DP số 1 là bật/tắt, DP số 2 là độ sáng...). Phải có bảng cho từng model anh dùng.
- **Mẹo khi ghép thiết bị Tuya**: nhiều thiết bị Tuya chỉ hoạt động/báo cáo đúng sau khi được đọc một loạt thuộc tính
  của cluster Basic trong một lần lúc mới ghép (giống gateway Tuya làm). Một số thiết bị (có màn hình, van tản nhiệt)
  hỏi giờ và cần gateway trả lời đồng bộ thời gian.
- **Nguồn tra bảng DP**: dự án Zigbee2MQTT (zigbee-herdsman-converters) có bảng DP cho hàng nghìn model Tuya. Đọc
  để tra ý nghĩa DP, tự viết bảng gọn cho các model của anh, không chép mã nguồn (giấy phép GPL).
- **WiFi và Zigbee dùng chung một radio** (bảng coexistence trong tài liệu ESP-IDF): khi Zigbee chạy vai trò
  Coordinator/Router thì WiFi phát riêng (SoftAP) chỉ phát được tên mạng, điện thoại **không vào được** (đã thử trên
  mạch: thấy `ZGW-xxxx` nhưng nối không được). Nối WiFi nhà (STA) cùng lúc với Zigbee thì được nhưng Espressif ghi là
  "chưa ổn định"; sản phẩm thật họ khuyên dùng hai chip (S3 + H2). Với 15 thiết bị làm cho vui thì chấp nhận, kiểm lại
  ở giai đoạn 10. Hệ quả: lúc phát WiFi cài đặt thì Zigbee phải tạm tắt.
- **Web trên mạch**: dùng HTTP server có sẵn của ESP-IDF, cập nhật trạng thái thời gian thực qua WebSocket. Trang web
  viết gọn bằng HTML/CSS/JS thuần, nén lại và nhúng vào firmware, không dùng framework nặng. Truy cập bằng địa chỉ
  `zgw.local` (mDNS) hoặc IP.

## Đã làm

- 2026-12-15 — Giai đoạn 1 xong: build được với ESP-IDF v5.5.1 + esp-zigbee-lib 2.1.1, nạp vào mạch, console có
  `help`/`version`/`sys`/`reboot`. Đã có sẵn một phần giai đoạn 2: lần đầu tự lập mạng (kênh 15), khởi động lại dùng
  lại mạng cũ (đã thử trên mạch); chưa có lệnh mở/đóng ghép, xem mạng, xóa mạng.
- 2026-12-15 — Giai đoạn 7 và khung giai đoạn 8 (chưa commit lúc ghi, commit cùng đợt này), đã thử trên mạch qua WiFi
  cài đặt:
  - Chế độ cài đặt: chưa có WiFi nhà, hoặc mất WiFi nhà quá 5 phút, thì khởi động lại, phát `ZGW-xxxx` (mạng mở,
    192.168.4.1, trang cài đặt tự bật trên điện thoại), Zigbee tạm tắt. Vào được WiFi nhà 2 phút sau thì tắt
    `ZGW-xxxx` và bật Zigbee. Đã thử: nối máy tính vào `ZGW-xxxx`, mở trang, đặt mật khẩu, quét WiFi; đã thử đường
    "mất WiFi 5 phút → về chế độ cài đặt".
  - Web: trang cài đặt 3 bước (mật khẩu → chọn WiFi → xong), đăng nhập (sai 5 lần khóa 30 giây), trang Thiết bị
    (mới có danh sách vừa vào mạng), Mạng Zigbee (mở ghép có đếm ngược), Cài đặt (WiFi, đổi mật khẩu, khởi động lại),
    cập nhật qua WebSocket. Trang web nén ~120 KB.
  - Console thêm: `wifi`, `wifi_set`, `wifi_forget`, `web_reset`, `zb`, `zb_permit`.
  - Chưa thử: nối vào WiFi nhà thật (cần anh nhập mật khẩu trên web), `zgw.local`, mở ghép qua web với thiết bị thật.

## Ràng buộc chung

- Dùng bản ổn định mới nhất của ESP-IDF và ESP Zigbee SDK tại thời điểm bắt đầu; ghi phiên bản vào README, không nâng
  giữa chừng.
- Dựa vào ví dụ chính thức của Espressif (Coordinator, Gateway, HTTP server), sửa ít nhất có thể, không tự viết lại
  tầng Zigbee.
- Phát triển trên bo ESP32-C6 anh đang có (đã kiểm 2026-12-15): chip ESP32-C6 QFN40 revision v0.2, flash 16 MB,
  thạch anh 40 MHz, nạp qua cổng UART (chip CH343, máy nhận là `/dev/ttyACM0`), ESP-IDF v5.5.1 đã cài ở
  `~/esp/esp-idf`.
- Khóa mạng Zigbee, mật khẩu WiFi và mật khẩu web không đưa vào git.
- Giao diện web theo skill `ui-design-system`, nhưng gọn nhẹ vì phải nhúng vào flash.

## Không làm

- Không làm MQTT, không tích hợp Home Assistant, không cloud, không truy cập từ ngoài mạng nhà.
- Không làm app điện thoại; điện thoại dùng trình duyệt.
- Không làm kịch bản tự động (khi cảm biến A báo thì bật đèn B) trong bản này.
- Không thiết kế PCB, vỏ, nguồn riêng; không xin chứng nhận.
- Không cập nhật firmware OTA cho thiết bị con; chỉ OTA cho chính gateway.
- Không làm Thread/Matter, Zigbee Green Power.
- Chỉ hỗ trợ đúng các model Tuya anh đang có, không làm sẵn cho model khác.

## Các giai đoạn

### Giai đoạn 0 — 👤 Người làm: chuẩn bị phần cứng và danh sách thiết bị

- **Việc làm**: mua 2 bo ESP32-C6-DevKitC-1 (một chính, một dự phòng). Liệt kê 15 thiết bị đang dùng vào
  `docs/devices.md`: loại (ổ cắm, công tắc 1/2/3 nút, đèn, cảm biến cửa/chuyển động/nhiệt-ẩm, rèm...), chạy pin
  hay điện lưới, tên trong app Tuya, nơi mua. Chọn 3 thiết bị khác loại nhau để chuyển sang thử trước: 1 ổ cắm,
  1 công tắc tường, 1 cảm biến pin.
- **Cách kiểm tra**: `docs/devices.md` có đủ 15 dòng; đã chọn 3 thiết bị thử.

### Giai đoạn 1 — Dựng khung dự án, build và nạp được

- **Việc làm**: cài ESP-IDF + ESP Zigbee SDK, tạo dự án firmware cho C6 từ ví dụ Coordinator. Bảng phân vùng flash có
  chỗ cho dữ liệu Zigbee, NVS, hai vùng app để OTA, và một vùng chứa trang web. README ghi cách cài, build, nạp, xem
  log. Có console qua cổng USB để gõ lệnh khi gỡ lỗi.
- **Cách kiểm tra**: build không lỗi; log khởi động in phiên bản firmware; gõ `help` trên console thấy danh sách lệnh.

### Giai đoạn 2 — Lập mạng Zigbee và cho thiết bị ghép vào

- **Việc làm**: lần đầu khởi động thì tự lập mạng mới, các lần sau dùng lại mạng cũ. Lệnh console mở ghép trong N giây
  (mặc định 180) và đóng ghép. Log khi thiết bị vào / rời mạng. Lệnh xem thông tin mạng (kênh, PAN ID, số thiết bị)
  và lệnh xóa mạng.
- **Cách kiểm tra**: reset ổ cắm Tuya thử, mở ghép, log báo thiết bị vào. Rút điện gateway cắm lại: dùng lại mạng cũ,
  ổ cắm không phải ghép lại.

### Giai đoạn 3 — Nhận diện và lưu thiết bị (có xử lý riêng cho Tuya)

- **Việc làm**: khi thiết bị ghép, gateway đọc cluster Basic theo đúng kiểu gateway Tuya (đọc nhiều thuộc tính trong
  một lần), lấy tên hãng (dạng `_TZ3000_xxx`) và model (dạng `TS011F`), rồi hỏi danh sách endpoint và cluster. Thiết
  bị chạy pin hay ngủ nên phải hỏi lại khi nó thức nếu lần đầu thiếu. Lưu danh sách (IEEE, địa chỉ ngắn, hãng, model,
  endpoint, cluster, tên do anh đặt) vào flash, cập nhật khi địa chỉ đổi hoặc thiết bị rời mạng. Lệnh console: liệt
  kê, đặt tên, xóa thiết bị.
- **Cách kiểm tra**: ghép 3 thiết bị thử; lệnh liệt kê hiện đúng hãng/model/cluster; ghi tên hãng + model của từng
  thiết bị vào `docs/devices.md`; khởi động lại gateway danh sách vẫn còn.

### Giai đoạn 4 — Điều khiển thiết bị dùng cluster chuẩn

- **Việc làm**: gửi lệnh bật/tắt theo từng endpoint (công tắc nhiều nút là nhiều endpoint), độ sáng, nhiệt độ màu,
  màu, rèm (mở/đóng/dừng/vị trí). Cảm biến: liên kết về gateway và cài báo cáo khi thay đổi cho nhiệt độ, độ ẩm,
  chuyển động, cửa, mức pin; đo điện năng của ổ cắm nếu có. Giữ trạng thái mới nhất của từng thiết bị. Lệnh console
  để gửi lệnh và xem trạng thái.
- **Cách kiểm tra**: từ console bật/tắt ổ cắm và từng nút của công tắc tường; bấm công tắc bằng tay thì log báo trạng
  thái mới; cảm biến cửa mở/đóng thì log có sự kiện.

### Giai đoạn 5 — Hỗ trợ Tuya datapoint (cluster 0xEF00)

- **Việc làm**: tầng chung để nhận và gửi DP của Tuya (các kiểu bool, số, enum, chuỗi, bitmap), trả lời yêu cầu đồng
  bộ giờ. Một bảng khai báo cho mỗi model: DP nào là chức năng gì, đơn vị, hệ số chia, chiều đọc/ghi. Từ đó trạng thái
  Tuya được quy về cùng dạng với thiết bị chuẩn (bật/tắt, độ sáng, nhiệt độ...), nên web không phải phân biệt. Thêm
  bảng cho từng model TS0601 anh có, tra ý nghĩa DP từ Zigbee2MQTT. DP chưa biết thì vẫn ghi log (số DP, kiểu, giá trị)
  để tự dò.
- **Cách kiểm tra**: mỗi model TS0601 đã có bảng: điều khiển được từ console, trạng thái báo về đúng đơn vị (ví dụ
  nhiệt độ 27.5 chứ không phải 275); thiết bị có màn hình hiện đúng giờ.

### Giai đoạn 6 — 👤 Người làm: chuyển hết 15 thiết bị sang

- **Việc làm**: lần lượt reset từng thiết bị còn lại khỏi app Tuya và ghép vào gateway mới, ghi tên hãng + model vào
  `docs/devices.md`. Thiết bị nào chưa điều khiển được thì gửi log cho agent để thêm bảng ở giai đoạn 5.
- **Cách kiểm tra**: cả 15 thiết bị có trong danh sách và chức năng chính chạy được qua console.

### Giai đoạn 7 — WiFi và web server

- **Việc làm**: lần đầu (hoặc khi chưa có WiFi) gateway phát WiFi riêng `ZGW-xxxx` và tạm tắt Zigbee (xem phần
  dùng chung radio); vào đó hiện trang chọn mạng WiFi nhà và nhập mật khẩu. Sau khi vào WiFi nhà, gateway có tên `zgw.local`. HTTP server cung cấp API: danh sách thiết bị và
  trạng thái, gửi lệnh, mở/đóng ghép, đặt tên, xóa thiết bị, thông tin hệ thống; WebSocket đẩy trạng thái thay đổi và
  sự kiện vào/rời mạng. Đăng nhập bằng một mật khẩu đặt lần đầu. WiFi rớt dưới 5 phút thì Zigbee vẫn chạy và tự nối lại; quá 5 phút thì về chế độ cài đặt.
- **Cách kiểm tra**: dùng điện thoại cài WiFi qua `ZGW-xxxx`; trên máy tính gọi API bằng `curl` để bật/tắt ổ cắm;
  mở một công cụ WebSocket thấy sự kiện khi bấm công tắc tay; tắt WiFi nhà 3 phút rồi bật lại, gateway tự nối lại, Zigbee không bị tắt.

### Giai đoạn 8 — Giao diện web

- **Việc làm**: trang chính là danh sách thiết bị dạng thẻ, nhóm theo phòng hoặc loại; mỗi thẻ có điều khiển hợp loại
  (công tắc bật/tắt từng nút, thanh kéo độ sáng/rèm, giá trị cảm biến + pin + lần báo cuối). Trang ghép thiết bị:
  nút mở ghép có đếm ngược, thiết bị mới hiện ngay, đặt tên luôn. Trang chi tiết thiết bị: đổi tên, gán phòng, xóa,
  xem thông tin kỹ thuật (model, cluster, độ mạnh tín hiệu). Trang hệ thống: WiFi, đổi mật khẩu, kênh Zigbee, phiên
  bản, cập nhật firmware. Dùng tốt trên điện thoại. Trang web nén nhúng vào firmware, tổng dưới 200 KB.
- **Cách kiểm tra**: mở `zgw.local` trên điện thoại, điều khiển đủ 15 thiết bị; bấm công tắc tay thì thẻ trên web đổi
  không phải tải lại; mở trên hai máy cùng lúc thì cả hai cùng cập nhật; chụp màn hình giao diện theo yêu cầu của
  skill `ui-design-system`.

### Giai đoạn 9 — Ổn định và vận hành

- **Việc làm**: cập nhật firmware bằng cách tải file lên trang hệ thống, tự quay về bản cũ nếu bản mới không khởi động
  được. Watchdog. Nút BOOT giữ 10 giây thì xóa cấu hình WiFi và mật khẩu web, giữ 20 giây thì xóa cả mạng Zigbee. LED
  báo trạng thái (chưa có WiFi / đang mở ghép / bình thường). Nút tải về file sao lưu (khóa mạng, PAN ID, kênh, danh
  sách thiết bị) và nạp lại vào bo khác để thay bo không phải ghép lại.
- **Cách kiểm tra**: cập nhật một bản đổi số phiên bản qua web thành công; nạp một bản lỗi cố ý thì tự quay về bản cũ;
  sao lưu, nạp vào bo dự phòng, các thiết bị vẫn điều khiển được.

### Giai đoạn 10 — 👤 Người làm: chạy thử dài

- **Việc làm**: để gateway chạy 72 giờ với cả 15 thiết bị, một script trên máy gọi API bật/tắt ổ cắm mỗi phút, ghi
  độ trễ và lệnh thất bại.
- **Cách kiểm tra**: không khởi động lại ngoài ý muốn (xem thời gian chạy trên trang hệ thống); dưới 1% lệnh thất bại;
  cảm biến không mất báo cáo quá 2 chu kỳ liên tiếp; bộ nhớ trống không giảm dần.

## Rủi ro / câu hỏi còn mở

- Một số thiết bị Tuya đời mới có thể không chạy đủ chức năng ngoài gateway Tuya; nếu gặp thì chỉ biết sau khi ghép
  thử ở giai đoạn 3–6, khi đó ghi lại và bỏ qua model đó.
- Thiết bị chạy pin của Tuya đôi khi tự rời mạng nếu lúc ghép không được đọc đúng kiểu Tuya; giai đoạn 3 phải thử kỹ
  với cảm biến pin.
- ESP Zigbee SDK còn đổi API giữa các bản lớn; chốt phiên bản từ giai đoạn 1.
- 👤 Khi cắm cáp USB vào máy tính mà không mở cổng serial, bo bị giữ ở trạng thái reset (không phát WiFi). Dùng bo thật
  thì cắm sạc điện thoại; khi gỡ lỗi thì giữ cổng serial mở.
- Web server và WiFi chiếm RAM; nếu thiếu thì giảm số kết nối web cùng lúc (tối đa 3 trình duyệt).
