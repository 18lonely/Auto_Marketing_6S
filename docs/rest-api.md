# Luồng REST API của AutoMarketing

Đây là hợp đồng đề xuất cho giao tiếp giữa trình duyệt và web Rust. Các đường dẫn trong bảng dùng tiền tố `/api/v1`. Trang HTML dùng Fetch cùng origin để đọc và ghi JSON, dùng multipart cho tệp và EventSource để nhận tiến độ. API xác thực cookie phiên HttpOnly, Secure, kiểm quyền theo từng đối tượng và kiểm CSRF khi ghi bằng phiên. Lời mời dùng mã kích hoạt; webhook xác thực theo hợp đồng của Meta. [Use case và quy tắc nghiệp vụ](use-cases.md)

## Từ cấu hình đến kết quả

1. Thành viên lưu cấu hình bằng `POST /api/v1/workflows`. API kiểm tra agent, Page, profile và chính sách duyệt rồi trả `201 Created` cùng ID workflow. Một workflow có thể sinh nhiều run.
2. Khi bấm **Chạy**, trình duyệt tạo UUID cho lần bấm và gửi yêu cầu dưới đây kèm cookie phiên và token CSRF. Ví dụ dùng workflow 42 và run 103.

   ```http
   POST /api/v1/runs HTTP/1.1
   Content-Type: application/json
   Idempotency-Key: 9f329685-e768-44b4-b2ef-9f063d561ac9

   {"workflow_id":42}
   ```

   ```http
   HTTP/1.1 201 Created
   Location: /api/v1/runs/103
   Content-Type: application/json

   {"id":103,"workflow_id":42,"status":"queued","events_url":"/api/v1/runs/103/events"}
   ```

3. API trả phản hồi sau khi giao dịch tạo run và snapshot đã commit. Nếu mất phản hồi, client gửi lại cùng khóa và nội dung. API kiểm quyền, đối chiếu theo người khởi tạo và khóa, rồi trả `200 OK` với run cũ. Cùng khóa nhưng đổi nội dung trả `409 Conflict`. Ràng buộc duy nhất trên `(initiator_id, request_key)` xử lý cả hai yêu cầu đến đồng thời.
4. Worker nhận run từ MySQL. Client đọc `GET /api/v1/runs/103` để xem trạng thái, các bước và liên kết bằng chứng. Luồng `GET /api/v1/runs/103/events` trả `text/event-stream` với trường SSE `id` bằng số thứ tự sự kiện đã commit. Khi nối lại, server kiểm quyền và phát các sự kiện sau `Last-Event-ID`.
5. Nếu bước cần duyệt, worker ghi approval, đặt run ở `waiting_approval` và gửi liên kết qua Zalo. Mở link bằng GET chỉ hiển thị bản cần duyệt. Khi người được chỉ định xác nhận, giao diện gửi `POST /api/v1/approvals/{id}/decisions` với quyết định, mã duyệt và revision. API khóa bản ghi, kiểm quyền, mã, hạn và revision trước khi lưu. Lần đầu trả `201`, gửi lại cùng quyết định đã lưu trả `200` sau kiểm quyền; quyết định mâu thuẫn trả `409`.
6. Worker nhận lại lượt đã duyệt, thực hiện bước và ghi bằng chứng. Client thấy kết quả cuối qua SSE hoặc GET run. Với lịch, scheduler tự tạo run khi đến hạn. Với webhook, worker tạo run sau khi web đã xác thực và lưu sự kiện. Cả ba nguồn kích hoạt dùng cùng cách đọc kết quả.

## Tài nguyên theo use case

| Use case | Yêu cầu từ client | Kết quả |
| --- | --- | --- |
| 01–02 · Tài khoản | `POST /invitations`, `POST /users` với mã mời, `POST /sessions`, `DELETE /sessions/current` | Tạo lời mời, kích hoạt tài khoản, cấp cookie phiên và thu hồi phiên hiện tại. |
| 03–04 · Profile và Page | `GET /profiles`, `POST /profiles`, `PATCH /profiles/{id}`; `POST /page-verifications`, `GET /pages`, `POST /pages`, `PATCH /pages/{id}` | Test trả thông tin Page đã kiểm tra. Khi lưu hoặc đổi token, web xác nhận đúng token và Page. API chỉ trả trạng thái và thông tin được phép hiển thị. |
| 05 · Chia sẻ | `PUT /profiles/{id}/grants/{user_id}`, `DELETE /profiles/{id}/grants/{user_id}`; Page dùng cùng đường dẫn con dưới `/pages/{id}` | PUT thay tập quyền của người nhận. Muốn thu hồi một quyền, gửi tập còn lại. DELETE thu hồi toàn bộ quyền được cấp ở tài nguyên đó. |
| 06–07 · Agent và kiến thức | `POST /agents`, `POST /agents/{id}/revisions`, `POST /agents/{id}/sources` (multipart), `GET /agents/{id}/sources`, `GET /agents/{id}/sources?q=…` | Lưu cấu hình theo revision. Upload trả ID và trạng thái từng nguồn, worker lập chỉ mục nền. Truy vấn trả đoạn khớp cùng nguồn trong phạm vi agent. |
| 08–09 · Workflow và lịch | `POST /workflows`, `POST /runs`, `POST /workflows/{id}/schedules`, `PATCH /schedules/{id}` | Tạo cấu hình, xếp lượt chạy thủ công, lập hoặc cập nhật lịch. Tạm dừng lịch bằng `{"enabled":false}`. |
| 10 · Webhook Meta | Meta gọi `GET /webhooks/meta` để xác minh, `POST /webhooks/meta` để gửi sự kiện. Hai URL dùng trực tiếp từ gốc domain. | Web kiểm chữ ký của POST trên body gốc và chỉ xác nhận sau khi lưu bền vững. Bản gửi lại dùng cùng khóa sự kiện. |
| 11–13 · Điều khiển lượt chạy | `GET /runs/{id}/events`, `POST /runs/{id}/cancellations`, `GET /approvals/{id}`, `POST /approvals/{id}/decisions` | Yêu cầu hủy hợp lệ trả `202 Accepted`. Client đọc lại run để biết khi nào worker đã dọn xong. Worker gọi API ngoài cho bước hành động Page. |
| 14–15 · Theo dõi và quản trị | `GET /runs`, `GET /runs/{id}`, `GET /runs/{id}/evidence/{evidence_id}`, `GET /settings`, `PATCH /settings` | Thành viên xem lịch sử và bằng chứng theo quyền. Admin chỉnh giới hạn đồng thời và hạn duyệt. Worker ghi tiến độ phục hồi vào cùng run. |

## Phản hồi lỗi

API trả JSON có mã lỗi ổn định và thông báo hiển thị, ví dụ `{"error":{"code":"idempotency_conflict","message":"Khóa yêu cầu đã dùng cho nội dung khác."}}`. JSON sai cú pháp trả `400`, thiếu hoặc hết phiên trả `401`, thiếu quyền hoặc CSRF sai trả `403`, tài nguyên không tồn tại trả `404`, xung đột trạng thái trả `409`, dữ liệu đúng cú pháp nhưng không hợp lệ trả `422`. Lỗi của worker xảy ra sau khi tạo run được ghi trên bước và run để client đọc theo ID.
