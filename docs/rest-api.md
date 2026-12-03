# Luồng REST API của AutoMarketing

Đây là hợp đồng đề xuất cho giao tiếp giữa trình duyệt và web Rust. Các đường dẫn trong bảng dùng tiền tố `/api/v1`. React dùng Fetch cùng origin để đọc và ghi JSON, dùng multipart cho tệp và WebSocket để nhận cập nhật và gửi chỉ dẫn. API xác thực cookie phiên HttpOnly, Secure, kiểm quyền theo từng đối tượng và kiểm CSRF khi ghi bằng phiên. Lời mời dùng mã kích hoạt. Webhook xác thực theo hợp đồng của Meta. [Use case và quy tắc nghiệp vụ](use-cases.md)

## Phiên và dữ liệu cho các màn hình React

Binary `web` đã triển khai các endpoint phiên và duyệt Messenger. `POST /sessions` nhận `email` và `password`, kiểm hash Argon2 và cấp phiên 8 giờ. `GET /approvals/{id}` trả `id`, `revision`, `status`, `expires_at`, `page`, `conversation_id` và `text`. Body quyết định gồm `decision` (`approve` hoặc `reject`), `revision` và `token` (32 byte dạng hex). `DELETE /sessions/current` thu hồi phiên và xóa cookie.

Sau đăng nhập và khi tải lại trang cần xác thực, React gọi `GET /api/v1/sessions/current`. Phản hồi `200` gồm `user` (ID, email, role) và `csrf_token`, với `Cache-Control: no-store`. React giữ token CSRF trong bộ nhớ và gửi header `X-CSRF-Token` cho yêu cầu ghi dùng cookie phiên. Khi nhận `401`, giao diện yêu cầu đăng nhập tại trang đang mở rồi đọc lại dữ liệu theo phiên mới. Với `403`, hiển thị lý do API trả về.

| Trang React | Dữ liệu và thao tác chính dưới `/api/v1` | Quyền |
| --- | --- | --- |
| `/login`, `/activate#token=…` | `POST /sessions` đăng nhập. `POST /invitations/preview` nhận mã trong JSON, trả email và hạn để hiển thị. `POST /users` kích hoạt bằng mã. | Xem trước chỉ đọc. API kiểm lại mã một lần khi kích hoạt. |
| `/workflows`, `/workflows/new` | `GET /workflows` liệt kê ID, tên và trạng thái bật. `GET /agents` trả ID, tên, CLI và model mặc định. `GET /cli-capabilities` trả tùy chọn của bản CLI đã xác minh. `GET /pages` và `GET /profiles` trả quyền hiệu lực, Page kèm khả năng hành động. Khi chọn duyệt, `GET /approval-candidates` nhận ID các tài nguyên của bước và trả ID, email của người đủ quyền duyệt trên các đích đó. `POST /workflows` lưu form, `POST /runs` chạy workflow. | Chỉ liệt kê workflow và agent của thành viên. Bộ chọn chỉ cho dùng tài nguyên có quyền chạy. Server kiểm lại khi ghi. |
| `/runs`, `/runs/{id}` | `GET /runs` cho lịch sử. Trang chi tiết đọc run, theo dõi WebSocket và mở bằng chứng qua endpoint của run. | Kiểm quyền xem cả khi mở lại URL hoặc nối lại luồng. |
| `/approvals/{id}#token=…` | `GET /approvals/{id}` đọc bản cần duyệt sau đăng nhập. Khi xác nhận, React gửi mã trong phần thân của `POST /approvals/{id}/decisions` cùng quyết định và revision. | API kiểm người duyệt và quyền trên đích. Tải trang hoặc xem trước liên kết không tiêu thụ mã. |

## Từ cấu hình đến kết quả

1. Thành viên lưu cấu hình bằng `POST /api/v1/workflows`. API kiểm tra agent, Page, profile và chính sách duyệt rồi trả `201 Created` cùng ID workflow. Một workflow có thể sinh nhiều run.
2. Khi bấm **Chạy**, trình duyệt tạo UUID cho lần bấm và gửi yêu cầu dưới đây kèm cookie phiên và token CSRF. Ví dụ dùng workflow 42 và run 103.

   ```http
   POST /api/v1/runs HTTP/1.1
   Content-Type: application/json
   X-CSRF-Token: <csrf_token>
   Idempotency-Key: 9f329685-e768-44b4-b2ef-9f063d561ac9

   {"workflow_id":42}
   ```

   ```http
   HTTP/1.1 201 Created
   Location: /api/v1/runs/103
   Content-Type: application/json

   {"id":103,"workflow_id":42,"status":"queued","realtime_url":"/api/v1/realtime"}
   ```

3. API trả phản hồi sau khi giao dịch tạo run và snapshot đã commit. Nếu mất phản hồi, client gửi lại cùng khóa và nội dung. API kiểm quyền, đối chiếu theo người khởi tạo và khóa, rồi trả `200 OK` với run cũ. Cùng khóa nhưng đổi nội dung trả `409 Conflict`. Ràng buộc duy nhất trên `(initiator_id, request_key)` xử lý cả hai yêu cầu đến đồng thời.
4. React đọc snapshot của run qua REST, gồm trạng thái, các bước, bằng chứng và `last_seq` từ cùng một ảnh chụp MySQL. Sau khi nâng cấp kết nối tại `/api/v1/realtime`, tab gửi `{"type":"subscribe","run_id":103,"after":12}`. Axum phát các bản ghi đã commit theo thứ tự với `run_id`, `seq`, `kind` và `payload`. Tab mở lại WebSocket sau mất mạng và đăng ký từ số cuối đã áp dụng. Nếu thấy khoảng trống, tab đọc bù trước khi áp dụng sự kiện sau. Hộp thư dùng cùng giao thức với `page_id` và con trỏ riêng của Page.

5. Nếu bước cần duyệt, worker ghi approval, đặt run ở `waiting_approval` và gửi liên kết qua Zalo. Mở link bằng GET chỉ hiển thị bản cần duyệt. Khi người được chỉ định xác nhận, giao diện gửi `POST /api/v1/approvals/{id}/decisions` với quyết định, mã duyệt và revision. API khóa bản ghi, kiểm quyền, mã, hạn và revision trước khi lưu. Lần đầu trả `201`, gửi lại cùng quyết định đã lưu trả `200` sau kiểm quyền; quyết định mâu thuẫn trả `409`.
6. Worker nhận lại lượt đã duyệt, thực hiện bước và ghi bằng chứng. Client thấy kết quả cuối qua WebSocket hoặc GET run. Với lịch, scheduler tự tạo run khi đến hạn. Với webhook, worker tạo run sau khi web đã xác thực và lưu sự kiện. Cả ba nguồn kích hoạt dùng cùng cách đọc kết quả.

### Gửi chỉ dẫn trong lượt chạy

Tab gửi `{"type":"command","run_id":103,"command_id":"c17","action":"input","text":"Chỉ lên lịch cho Facebook"}`. Web kiểm Origin cùng origin và cookie phiên khi nâng cấp, kiểm quyền theo tài nguyên khi đăng ký hoặc gửi lệnh, ngừng phát khi mất quyền hoặc hết phiên. Worker kiểm lại quyền điều khiển, lease, trạng thái run và khả năng nhận input của adapter trước khi chuyển lệnh.

Web xác nhận `accepted` sau khi ghi lệnh bền vững. Gửi lại cùng ID và nội dung trả trạng thái đã lưu. Dùng lại ID với nội dung khác trả lỗi xung đột. Worker ghi kết quả vào lịch sử run với cùng ID, gồm `acknowledged` khi CLI xác nhận, `rejected` khi run đã kết thúc hoặc adapter từ chối, và `unknown` khi chưa thể đối soát. Mất kết nối WebSocket không hủy run.

## Tài nguyên theo use case

| Use case | Yêu cầu từ client | Kết quả |
| --- | --- | --- |
| 01–02 · Tài khoản | `POST /invitations`, `POST /users` với mã mời, `POST /sessions`, `DELETE /sessions/current` | Tạo lời mời, kích hoạt tài khoản, cấp cookie phiên và thu hồi phiên hiện tại. |
| 03–04 · Profile và Page | `GET /profiles`, `POST /profiles`, `PATCH /profiles/{id}`; `POST /page-verifications`, `GET /pages`, `POST /pages`, `PATCH /pages/{id}` | Test trả thông tin Page đã kiểm tra. Khi lưu hoặc đổi token, web xác nhận đúng token và Page. API chỉ trả trạng thái và thông tin được phép hiển thị. |
| 05 · Chia sẻ | `PUT /profiles/{id}/grants/{user_id}`, `DELETE /profiles/{id}/grants/{user_id}`; Page dùng cùng đường dẫn con dưới `/pages/{id}` | PUT thay tập quyền của người nhận. Muốn thu hồi một quyền, gửi tập còn lại. DELETE thu hồi toàn bộ quyền được cấp ở tài nguyên đó. |
| 06–07 · Agent và kiến thức | `POST /agents`, `POST /agents/{id}/revisions`, `POST /agents/{id}/sources` (multipart), `GET /agents/{id}/sources`, `GET /agents/{id}/sources?q=…` | Lưu cấu hình theo revision. Upload trả ID và trạng thái từng nguồn, worker lập chỉ mục nền. Truy vấn trả đoạn khớp cùng nguồn trong phạm vi agent. |
| 08–09 · Workflow và lịch | `POST /workflows`, `POST /runs`, `POST /workflows/{id}/schedules`, `PATCH /schedules/{id}` | Tạo cấu hình, xếp lượt chạy thủ công, lập hoặc cập nhật lịch. Tạm dừng lịch bằng `{"enabled":false}`. |
| 10 · Webhook Meta | Meta gọi `GET /webhooks/meta` để xác minh, `POST /webhooks/meta` để gửi sự kiện. Hai URL dùng trực tiếp từ gốc domain. | Web kiểm chữ ký của POST trên body gốc và chỉ xác nhận sau khi lưu bền vững. Bản gửi lại dùng cùng khóa sự kiện. |
| 11–13 · Điều khiển lượt chạy | `GET /realtime (WebSocket upgrade)`, `POST /runs/{id}/cancellations`, `GET /approvals/{id}`, `POST /approvals/{id}/decisions` | Yêu cầu hủy hợp lệ trả `202 Accepted`. Client đọc lại run để biết khi nào worker đã dọn xong. Worker gọi API ngoài cho bước hành động Page. |
| 14–15 · Theo dõi và quản trị | `GET /runs`, `GET /runs/{id}`, `GET /runs/{id}/evidence/{evidence_id}`, `GET /settings`, `PATCH /settings` | Thành viên xem lịch sử và bằng chứng theo quyền. Admin chỉnh giới hạn đồng thời và hạn duyệt. Worker ghi tiến độ phục hồi vào cùng run. |

## Hộp thư, ca học và test Messenger

Các đường dẫn dưới đây dùng tiền tố `/api/v1/pages/{page_id}`. Server tra tài nguyên con theo Page của URL, lấy PSID và agent từ bản ghi phía server. Kiểm quyền khi ghi, đọc lại kết quả và trước khi gửi. UC-05 dùng thêm ba grant cấp độc lập trên Page: `reply`, `rate`, `test`.

| Thao tác | Yêu cầu và kết quả | Quyền |
| --- | --- | --- |
| Cấu hình Messenger | `GET/PUT /messenger/settings` đọc/lưu agent, workflow, phiên bản, khoảng chờ theo giây (null để tắt hẹn), tham chiếu bot và nhóm. `POST /messenger/zalo-tests` gửi báo thử vào đích cấu hình. Khi đọc chỉ trả định danh hiển thị và trạng thái. | Chủ Page |
| Hộp thư, thông báo web | `GET /conversations` có lọc trạng thái, `GET /conversations/{id}` trả phiên bản, tin, lịch sử chuyển trạng thái và kết quả gửi. `GET /handoffs` đọc thông báo bàn giao theo con trỏ. | view hoặc chủ Page |
| Nhân viên trả lời | `POST /conversations/{id}/messages` nhận nội dung và Idempotency-Key, trả 202 cùng ID tin. Cùng khóa/nội dung trả cùng tin sau kiểm quyền. Lịch sử cho biết accepted, failed hoặc reconcile. | reply hoặc chủ Page |
| Bật/tắt thủ công | `PUT /conversations/{id}/automation` nhận trạng thái đích và phiên bản dự kiến, trả trạng thái đã ghi. Tab dùng phiên bản cũ nhận 409. | Chủ Page |
| Đánh giá | `POST /conversations/{id}/reviews` nhận ID câu trả lời, điểm, nhận xét, bản sửa và ID tin thực tế khi áp dụng. Trả ID và revision. Server kiểm tác giả và đối chiếu hội thoại của các tin. | rate hoặc chủ Page |
| Bổ sung và duyệt | `PUT /reviews/{id}` lưu phiên bản bổ sung theo revision dự kiến. `POST /reviews/{id}/approvals` chốt revision và nội dung mẫu, trả trạng thái nguồn. Gửi lại cùng quyết định trả kết quả cũ. Revision lỗi thời trả 409. | rate khi bổ sung, chủ Page khi duyệt |
| Test agent | `POST /messenger/tests` nhận câu hỏi và ngữ cảnh mẫu, trả kết quả thử, quyết định, nguồn và revision. Worker thực hiện với quyền test trên Page, cô lập tác động theo UC-10J. | test hoặc chủ Page |

Khi lưu workflow bằng `POST /api/v1/workflows`, trường `action` nhận một trong `post`, `reel`, `comment_reply`, `messenger_reply`. Server kiểm khả năng Page, lưu hành động và chụp vào snapshot của run. Workflow chỉ theo dõi sự kiện hoặc chỉ dùng profile có thể để action null. Worker kiểm hành động thật thuộc cấu hình đã lưu trước khi gửi.

## Phản hồi lỗi

API trả JSON có mã lỗi ổn định và thông báo hiển thị, ví dụ `{"error":{"code":"idempotency_conflict","message":"Khóa yêu cầu đã dùng cho nội dung khác."}}`. JSON sai cú pháp trả `400`, thiếu hoặc hết phiên trả `401`, thiếu quyền hoặc CSRF sai trả `403`, tài nguyên không tồn tại trả `404`, xung đột trạng thái trả `409`, dữ liệu đúng cú pháp nhưng không hợp lệ trả `422`. Lỗi của worker xảy ra sau khi tạo run được ghi trên bước và run để client đọc theo ID.
