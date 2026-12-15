# Plan hỗ trợ công tắc và ổ cắm

## Mục tiêu

Công tắc tường (1/2/3 nút) và ổ cắm Zigbee dùng cluster chuẩn đã ghép vào gateway thì bật/tắt được từ web, từng nút
riêng. Trạng thái trên web luôn khớp với thiết bị, kể cả khi bấm tay. Ổ cắm có đo điện thì hiện công suất, điện áp,
dòng điện và số điện đã dùng.

Đo bằng:
- Bấm trên web thì thiết bị đổi dưới 1 giây.
- Bấm tay trên thiết bị thì thẻ trên web đổi dưới 2 giây, không phải tải lại trang.
- Khởi động lại gateway thì trạng thái hiện đúng trong vòng 30 giây.
- Công suất đo được của một tải đã biết (ví dụ bóng đèn 60 W) lệch dưới 10%.

Plan này là phần chi tiết của giai đoạn 4 và phần thiết bị của giai đoạn 8 trong `plans/ZIGBEE_GATEWAY_PLAN.md`,
áp dụng riêng cho công tắc và ổ cắm.

## Hiện trạng (2026-12-15, commit ba573e9 và phần đang sửa chưa commit)

- Đã có: nhận diện hãng và model qua cluster Basic. Lệnh đọc chỉ gửi tới endpoint 1.
- Đã có: lưu danh sách thiết bị, bản đồ sóng, cập nhật qua WebSocket.
- Đã có: giải mã Report Attributes và Read Attributes Response, nhưng mới hiểu nhiệt độ, độ ẩm và pin.
- Đã có: bind cluster về gateway, nhưng chỉ cho cảm biến chạy pin. Việc bind chia thành từng bước, mỗi lần cảm biến
  thức làm một bước.
- Chưa có: hỏi thiết bị có những endpoint nào, mỗi endpoint có cluster gì. Công tắc nhiều nút cần thông tin này.
- Chưa có: gửi lệnh tới thiết bị, giữ trạng thái bật/tắt, đọc số đo điện.
- Chưa có `docs/devices.md`, nên chưa biết đang có những model công tắc và ổ cắm nào.
- `git pull` không chạy được: nhánh `main` chưa có trên remote. Plan này viết theo code đang có trên máy.

## Ràng buộc chung

- Không làm hỏng các phần đang chạy: ghép thiết bị, cảm biến nhiệt độ, bản đồ sóng, WiFi.
- Sửa ít nhất có thể. Dùng lại khung đang có:
  - Giải mã thuộc tính: thêm loại số đo mới vào chỗ đang giải mã nhiệt độ, độ ẩm.
  - Bind và đọc giá trị ban đầu: dùng lại cách đang làm cho cảm biến, nhưng thiết bị cắm điện luôn thức nên làm
    hết các bước một lượt.
  - Đẩy sự kiện lên web qua WebSocket đang có.
- Web vẫn viết bằng HTML/CSS/JS thuần. Không thêm thư viện, không thêm bước build. Tổng trang web nén vẫn dưới 200 KB.
- Giao diện theo skill `ui-design-system`. Sửa UI xong thì chụp màn hình kiểm tra bằng `tools/web_mock_server.py`
  trước khi commit.
- Trạng thái bật/tắt và số đo điện chỉ giữ trong RAM. Thông tin endpoint và cluster thì lưu vào flash.

## Không làm

- Không làm công tắc và ổ cắm Tuya TS0601 (cluster 0xEF00). Phần đó thuộc giai đoạn 5 của plan chính.
- Không làm đèn: độ sáng, màu, nhiệt độ màu. Không làm rèm.
- Không làm hẹn giờ, đếm ngược tắt, kịch bản tự động, nhóm thiết bị (Zigbee group).
- Không làm các cài đặt riêng của Tuya: khóa trẻ em, đèn báo trên ổ, trạng thái khi có điện lại, chế độ nút bấm.
- Không lưu lịch sử điện năng theo ngày hay tháng, không vẽ biểu đồ. Chỉ hiện số hiện tại.

## Các giai đoạn

Ghi chú triển khai (2026-12-15): `POST /api/devices/onoff` trả 202 ngay, kết quả và lỗi "Thiết bị không trả lời"
(sau 3 giây) đi qua WebSocket `onoff_result`, vì web server chỉ có một task, không chờ phản hồi Zigbee được.

### Giai đoạn 0 — 👤 Người làm: liệt kê công tắc và ổ cắm đang có

- **Việc làm**:
  - Ghép vào gateway ít nhất 1 ổ cắm có đo điện, 1 công tắc 1 nút và 1 công tắc 2 hoặc 3 nút. Nên là loại có dây N.
  - Ghi hãng và model mà web đang hiện (dạng `_TZ3000_xxx` / `TS011F`) vào `docs/devices.md`.
  - Ghi thêm thiết bị đó dùng điện lưới hay pin, có đo điện hay không.
- **Cách kiểm tra**: `docs/devices.md` có đủ các thiết bị trên. Model nào là TS0601 thì đánh dấu để chuyển sang plan
  chính.

### Giai đoạn 1 — Hỏi endpoint và cluster của thiết bị ✅ (2026-12-15, chưa build/thử trên mạch)

- **Việc làm**:
  - Sau khi nhận diện xong một thiết bị cắm điện, gateway hỏi danh sách endpoint của nó, rồi hỏi từng endpoint có những
    cluster vào/ra nào.
  - Lưu kết quả vào flash, giữ nguyên qua khởi động lại. Thiết bị vào lại mạng sau khi reset thì hỏi lại.
  - Thiết bị chạy pin không hỏi ở giai đoạn này, để không làm hỏng luồng cảm biến đang chạy.
  - Từ kết quả, tự xếp loại: có On/Off (0x0006) ở 1 endpoint là ổ cắm hoặc công tắc 1 nút. Có ở nhiều endpoint là
    công tắc nhiều nút. Có thêm 0x0B04 hoặc 0x0702 là ổ cắm có đo điện.
  - Trang chi tiết thiết bị trên web hiện danh sách endpoint và cluster.
  - Bổ sung dữ liệu giả lập trong `tools/web_mock_server.py`.
- **Cách kiểm tra**:
  - Công tắc 2 nút hiện 2 endpoint, mỗi endpoint có 0x0006.
  - Ổ cắm có đo điện hiện thêm 0x0B04 hoặc 0x0702.
  - Khởi động lại gateway: thông tin vẫn còn, log không hỏi lại.

### Giai đoạn 2 — Bật/tắt từ web ✅ (2026-12-15, chưa build/thử trên mạch)

- **Việc làm**:
  - Thêm API gửi lệnh bật, tắt, đảo trạng thái tới một endpoint của một thiết bị. Lệnh gửi qua task Zigbee.
  - Không nhận được phản hồi trong 3 giây thì API báo lỗi "Thiết bị không trả lời".
  - Ngay khi ghép xong và sau mỗi lần gateway khởi động, đọc trạng thái On/Off của từng endpoint, để web có trạng
    thái ban đầu.
  - Thẻ thiết bị trên web:
    - Mỗi endpoint có On/Off là một nút gạt. Công tắc nhiều nút hiện nhiều nút gạt, đặt tên mặc định "Nút 1",
      "Nút 2"…
    - Bấm thì nút gạt đổi ngay. Thiết bị báo lỗi thì trả nút gạt về như cũ và hiện thông báo.
  - Thay đổi trạng thái được đẩy qua WebSocket, nên máy khác đang mở web cũng thấy.
- **Cách kiểm tra**:
  - Bật/tắt ổ cắm và từng nút của công tắc 2 nút từ điện thoại: thiết bị đổi dưới 1 giây.
  - Mở web trên hai máy: bấm ở máy này thì máy kia đổi theo.
  - Rút điện ổ cắm rồi bấm trên web: sau 3 giây có báo lỗi, nút gạt trả về trạng thái cũ.

### Giai đoạn 3 — Trạng thái về web khi bấm tay ✅ (2026-12-15, chưa build/thử trên mạch)

- **Việc làm**:
  - Với mỗi endpoint có On/Off: bind cluster On/Off về gateway và cài báo cáo khi đổi trạng thái. Một số model
    Tuya không nhận lệnh cài báo cáo nhưng vẫn tự báo về sau khi bind. Trường hợp này coi là bình thường, chỉ ghi
    log.
  - Nhận báo cáo On/Off thì cập nhật trạng thái và đẩy lên web.
  - Phòng khi thiết bị không tự báo: cứ 60 giây đọc lại trạng thái của thiết bị cắm điện nào chưa báo gì trong
    khoảng đó.
  - Thiết bị cắm điện không trả lời 3 lần đọc liên tiếp thì đánh dấu "Mất kết nối" trên thẻ.
- **Cách kiểm tra**:
  - Bấm tay từng nút trên công tắc tường: thẻ web đổi dưới 2 giây.
  - Rút điện ổ cắm: trong khoảng 3 phút thẻ hiện "Mất kết nối".
  - Cắm điện lại: thẻ trở lại bình thường, trạng thái đúng.

### Giai đoạn 4 — Số đo điện của ổ cắm ✅ (2026-12-15, chưa build/thử trên mạch)

- **Việc làm**:
  - Với ổ cắm có 0x0B04 hoặc 0x0702: bind về gateway, cài báo cáo, rồi đọc ngay một lần:
    - Từ 0x0B04: công suất, điện áp, dòng điện.
    - Từ 0x0702: số điện đã dùng.
    - Các hệ số nhân/chia của từng cluster.
  - Quy đổi ra W, V, A, kWh theo đúng hệ số thiết bị báo. Không đọc được hệ số thì dùng giá trị mặc định của
    TS011F, tra từ Zigbee2MQTT và ghi rõ nguồn trong comment.
  - Thiết bị không tự báo thì đọc lại mỗi 60 giây khi ổ đang bật.
  - Thẻ ổ cắm hiện công suất hiện tại. Trang chi tiết hiện đủ 4 số kèm thời điểm đo.
- **Cách kiểm tra**:
  - Cắm bóng đèn hoặc thiết bị đã biết công suất. Số W trên web lệch dưới 10%, điện áp nằm trong khoảng 210–240 V.
  - Tắt ổ thì công suất về 0 trong vòng 1 phút.
  - kWh tăng dần, không nhảy giật cục.

### Giai đoạn 5 — 👤 Người làm: thử trên thiết bị thật

- **Việc làm**:
  - Nạp firmware, dùng mọi công tắc và ổ cắm trong `docs/devices.md` qua web trong 1 ngày.
  - Model nào không chạy đúng (không báo khi bấm tay, số điện sai hệ số) thì gửi log và nội dung
    `/api/zigbee/frames` cho agent.
- **Cách kiểm tra**: mọi model trong danh sách đều bật/tắt được và báo đúng trạng thái. Model nào bỏ qua thì ghi lý
  do vào `docs/devices.md`.

## Rủi ro / câu hỏi còn mở

- Một số ổ cắm TS011F đời mới chỉ báo số đo điện khi được đọc kiểu Tuya lúc ghép. Nếu gặp thì xử lý theo model ở
  giai đoạn 4.
- Công tắc không dây N thường là thiết bị cuối, không làm router và trả lời chậm hơn. Mục tiêu dưới 1 giây có thể
  không đạt với loại này.
- Thêm việc đọc định kỳ sẽ làm tăng lưu lượng mạng. Với khoảng 15 thiết bị và chu kỳ 60 giây thì không đáng kể, nhưng
  cần xem log khi chạy thử.
