<h1 align="center">AutoMarketing</h1>
<p align="center"><strong>Chủ sở hữu dự án · Haiyan</strong></p>
<p align="center">Ứng dụng web để xây dựng quy trình marketing, lên lịch chạy và theo dõi tiến độ từng bước.</p>

**Trạng thái dự án** · Kho mã hiện chứa tài liệu thiết kế và lược đồ MySQL. Lộ trình đặt mốc dùng thử đầu tiên ở cuối giai đoạn 3.

## <img src="https://api.iconify.design/lucide/workflow.svg?color=%23358880" width="20" height="20" alt=""> Một lượt chạy diễn ra thế nào?

Thành viên lưu quy trình rồi khởi chạy từ giao diện React. Sau khi nhận mã lượt chạy, thành viên có thể đóng tab. Worker tiếp tục xử lý và ghi tiến độ để thành viên xem lại khi mở trang.

```mermaid
sequenceDiagram
    participant UI as Giao diện React
    participant API as Web Axum
    participant DB as MySQL
    participant W as Worker
    UI->>API: Yêu cầu chạy quy trình đã lưu
    API->>DB: Lưu bản chụp quy trình và xếp hàng
    API-->>UI: Trả về địa chỉ lượt chạy
    UI->>API: Đọc trạng thái và mở kết nối SSE
    W->>DB: Nhận việc đang chờ
    W->>DB: Ghi tiến độ từng bước
    API-->>UI: Gửi cập nhật qua SSE
```

## <img src="https://api.iconify.design/lucide/layers.svg?color=%23358880" width="20" height="20" alt=""> Kiến trúc

Thiết kế dùng ba tiến trình Rust trên một Windows Server. **Web** dùng Axum để phục vụ giao diện React được đóng gói bằng Vite, cung cấp REST API và truyền sự kiện tiến độ (SSE). **Scheduler** đưa các lượt chạy đến hạn vào hàng đợi. **Worker** nhận việc và thực thi các bước. Cả ba dùng chung MySQL để lưu quy trình, lịch và trạng thái thực thi.

## Chạy thử luồng Messenger

Chạy `cargo test --locked --test messenger_harness` trên Windows có Rust và bộ công cụ build C/C++ cho MSVC. Bộ thử dùng hai Page giả có cùng SKU, tra câu trả lời đã duyệt và kiểm đề xuất của agent theo phạm vi run. Ca phục hồi khởi động worker trong tiến trình riêng và đếm số tin ở dịch vụ nhận mô phỏng sau khi worker dừng. Hai tệp SQLite tạm mô phỏng hai nơi commit độc lập. MySQL vẫn là kho dữ liệu trong thiết kế triển khai.

## <img src="https://api.iconify.design/lucide/book-open.svg?color=%23358880" width="20" height="20" alt=""> Tài liệu

| Bạn muốn tìm hiểu | Bắt đầu từ đây |
| --- | --- |
| Thành viên có thể làm gì và ai duyệt yêu cầu? | [Use case và luồng dữ liệu](docs/use-cases.md) |
| Mỗi giai đoạn triển khai cần đạt những gì? | [Lộ trình và điều kiện nghiệm thu](docs/roadmap.md) |
| Các thành phần phối hợp ra sao và mã nguồn sẽ được tổ chức thế nào? | [Kiến trúc hệ thống](architectures.md) · [Cấu trúc dự án đề xuất](docs/project-structure.md) |
| Giao diện gửi yêu cầu và nhận tiến độ bằng cách nào? | [Hợp đồng REST API](docs/rest-api.md) |
| Quy trình, lượt chạy và sự kiện được lưu ở đâu? | [Sơ đồ quan hệ dữ liệu](docs/erd.md) · [Lược đồ MySQL](docs/schema.mysql.sql) |
