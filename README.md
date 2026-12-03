# AutoMarketing

AutoMarketing là ứng dụng web giúp đội marketing giao việc cho agent AI và quản lý hoạt động trên nhiều Facebook Page. Thành viên chọn Page, agent, nguồn kiến thức và chính sách duyệt cho từng quy trình. Khi xem lại một lượt chạy, họ có thể biết agent đã dùng nguồn nào, ai duyệt nội dung và Meta đã xác nhận kết quả gì.

**Trạng thái hiện tại.** Phần có thể thử trong kho mã tập trung vào Messenger. Giao diện React đã có trang đăng nhập để duyệt tin nhắn và trang test câu trả lời theo Page. Phía Rust đã có xử lý phiên, duyệt bản nháp, nhận callback Meta, đối soát lệnh gửi và biên nhận giao/đọc. Các luồng này đã được kiểm thử trên Windows với dữ liệu mẫu. Việc kết nối Meta và Zalo thật trên domain triển khai còn chờ nghiệm thu. Các bộ tích hợp đăng bài, đăng reel và trả lời bình luận nằm trong lộ trình. [Kết quả kiểm thử và phạm vi đã nghiệm thu](docs/agent-acceptance.md)

## Đội marketing có thể làm gì theo thiết kế?

| Nhóm tính năng | Công việc của người dùng |
| --- | --- |
| Tài khoản và phân quyền | Quản trị viên mời thành viên qua Gmail SMTP. Thành viên kích hoạt bằng mã dùng một lần có thời hạn. Chủ tài nguyên cấp và thu hồi riêng quyền xem, chạy, sửa, duyệt và chia sẻ trên từng Page hoặc profile. |
| Fanpage và profile trình duyệt | Kiểm tra token để đối chiếu đúng Page, xem khả năng thực hiện từng hành động và đổi token. Tạo profile trên web cho bước cần mở trình duyệt. Mỗi profile có dữ liệu phiên riêng trên server và chỉ một lượt chạy được giữ profile tại một thời điểm. |
| Agent và kiến thức | Mỗi thành viên có thể tạo nhiều agent, chọn CLI, model, mức suy luận, skill, tool và MCP. Mỗi agent có cấu hình theo phiên bản và kho kiến thức riêng. Thiết kế RAG cục bộ hỗ trợ tìm trong tài liệu, chữ trên ảnh và đặc điểm hình ảnh, trả kết quả kèm nguồn. |
| Quy trình và lịch chạy | Lưu prompt, agent, tài nguyên và chính sách duyệt thành workflow. Chạy thủ công, hẹn lịch theo múi giờ hoặc kích hoạt từ bình luận và tin nhắn. Mỗi lần kích hoạt tạo một lượt chạy riêng để theo dõi hoặc hủy. |
| Duyệt trước khi gửi | Cho phép chạy ngay hoặc chỉ định người duyệt. Zalo gửi liên kết đến bản chờ duyệt trên web, hiển thị nội dung, đích gửi và hạn xử lý. Sửa nội dung cần duyệt lại. Hạn mặc định theo thiết kế là 30 phút và quản trị viên có thể điều chỉnh. |
| Lịch sử và vận hành | Theo dõi từng bước theo thời gian thực, mở lại kết quả sau khi đóng tab, xem lỗi và bằng chứng theo quyền. Quản trị viên chỉnh số lượt chạy đồng thời. Worker phục hồi công việc và đối soát tác động chưa rõ kết quả sau sự cố. |

### Bốn hành động trên Facebook Page

Các hành động dùng token của Page qua API chính thức của Meta. Worker kiểm lại quyền trên Page và điều kiện của hành động ngay trước khi gửi. Mỗi loại hành động có một tiêu chí riêng để người vận hành đọc đúng kết quả.

| Hành động | Bằng chứng cần lưu |
| --- | --- |
| Đăng bài | ID bài đăng và liên kết khi lấy được. |
| Đăng reel | Video ID và trạng thái xuất bản cuối sau khi tải video. |
| Trả lời công khai một bình luận | ID bình luận gốc và ID phản hồi để mở đúng cuộc trao đổi. |
| Trả lời qua Messenger | Message ID khi Meta tiếp nhận. Sự kiện giao và đọc cập nhật các mốc tiếp theo. |

### Hộp thư Messenger, bàn giao và học từ hội thoại

- **Trả lời đúng khách.** Chủ Page chọn agent và workflow trả lời. Hệ thống xếp tin theo cặp Page và người gửi, gom tin khách vừa bổ sung và kiểm lại bản nháp trước khi cấp lệnh gửi.
- **Bàn giao cho nhân viên.** Theo thiết kế, khi cần người xử lý hoặc khi nhân viên trả lời từ hộp thư hay Meta Business Suite, bot tạm dừng trên hội thoại đó. Web lưu lịch sử và bot Zalo báo cho nhóm phụ trách Page. Hội thoại có thể bật lại theo hẹn hoặc do chủ Page chủ động bật.
- **Học từ ca đã duyệt.** Người có quyền đánh giá chấm câu trả lời từ 1–10, ghi nhận xét và đề xuất bản sửa. Chủ Page chọn đáp án mẫu để đưa ca đó vào kho kiến thức của đúng agent.
- **Test trước khi bật tự động.** Màn hình test nhận câu hỏi và ngữ cảnh mẫu, trả về bản trả lời hoặc quyết định bàn giao cùng nguồn và phiên bản đã dùng. Chế độ thử chỉ đọc dữ liệu và có thể chạy trên hai Page có cùng mã sản phẩm để kiểm tra cách ly kiến thức. [Kịch bản hộp thư và quyền theo vai trò](docs/use-cases.md)

## Kiến trúc hệ thống

Thiết kế nhắm tới một Windows Server phục vụ khoảng 20 thành viên và 20 profile. Đây là quy mô mục tiêu. Ba tiến trình Rust dùng chung MySQL và có thể khởi động lại độc lập. Sơ đồ thể hiện luồng triển khai đích. [Thiết kế kiến trúc](architectures.md)

```mermaid
flowchart LR
    UI["Giao diện React"] -->|"REST qua HTTPS"| Web["Web · Axum"]
    Meta["Meta"] -->|"Webhook"| Web
    Web -->|"Ghi yêu cầu, đọc trạng thái"| DB[("MySQL")]
    Web -->|"Tiến độ qua SSE"| UI
    Scheduler["Scheduler"] -->|"Tạo lượt đến hạn"| DB
    Worker["Worker"] <-->|"Nhận việc, lưu bước và bằng chứng"| DB
    Worker --> Agent["CLI, công cụ và RAG cục bộ"]
    Worker --> Browser["Profile trình duyệt trên server"]
    Worker -->|"Hành động trên Page"| Meta
    Worker -->|"Thông báo duyệt hoặc bàn giao"| Zalo["Zalo"]
```

- **Web tiếp nhận, worker thực thi.** Axum phục vụ bản build React/Vite, REST API và luồng sự kiện SSE trên cùng origin. Khi xếp hàng, hệ thống lưu bản chụp cấu hình của lượt chạy. Thành viên có thể đóng tab rồi mở lại, đọc trạng thái và nhận tiếp sự kiện từ số thứ tự cuối.
- **MySQL điều phối công việc.** Khóa chống trùng gắn với yêu cầu chạy, mốc lịch hoặc sự kiện webhook. Worker giữ chỗ chạy và khóa profile khi cần. Khi chờ duyệt, worker trả tài nguyên để lượt khác tiếp tục. Quyết định duyệt gắn với người duyệt, đích gửi, nội dung và phiên bản cụ thể.
- **Agent soạn, worker cấp lệnh gửi.** Agent đề xuất nội dung trong phạm vi dữ liệu đã cấp. Worker xác định đích từ workflow hoặc hội thoại và kiểm quyền trước tác động. Token tích hợp nằm phía server. Thiết kế có bộ tích hợp cho Codex CLI, Claude CLI và Antigravity CLI, với khả năng từng CLI cần được xác minh trên máy đích.
- **Có dấu vết để phục hồi.** MySQL giữ trạng thái, sự kiện và tham chiếu bằng chứng. Thư mục ngoài repository chứa nguồn, chỉ mục, dữ liệu profile và tệp theo lượt chạy. Với Messenger, nếu worker dừng sau khi dịch vụ ngoài đã nhận tin, lệnh cần được đối soát với bằng chứng đúng Page và người nhận trước khi quyết định gửi lại.

Ví dụ, một workflow có thể yêu cầu agent mở profile A để đọc mô tả sản phẩm nội bộ, soạn bài cho Page B rồi gửi liên kết duyệt qua Zalo. Worker trả khóa profile sau bước đọc. Khi người phụ trách duyệt đúng phiên bản, worker kiểm lại quyền trên Page B, đăng bằng token của Page và lưu ID bài vào lịch sử. [Luồng dữ liệu và điều kiện nghiệm thu](architectures.md)

## Chạy thử Messenger trên Windows

Từ thư mục gốc, dùng Rust hỗ trợ edition 2024 và bộ công cụ build C/C++ cho MSVC, chạy bộ thử độc lập sau.

```powershell
cargo test --locked --test messenger_harness
```

Bộ thử dùng hai Page giả có cùng SKU, hai tệp SQLite tạm và dịch vụ nhận tin mô phỏng. Các ca kiểm tra phạm vi truy xuất, quyền chọn hành động và người nhận, giới hạn gọi công cụ đồng thời và khả năng phục hồi sau khi worker dừng. Một ca phụ trợ được đánh dấu `ignored` vì ca phục hồi tự khởi chạy nó trong tiến trình riêng.

Để kiểm tra sâu hơn, tài liệu nghiệm thu ghi cấu hình MySQL, các phép thử qua HTTP và trình duyệt, cùng kết quả chạy model cục bộ với câu hỏi tiếng Việt. Mốc tiếp theo còn gồm xác minh tích hợp trên Page thật, vòng đời lượt chạy và profile trên Windows Server, chất lượng trả lời do nhân viên đánh giá và tải vận hành. [Hướng dẫn chạy lại và kết quả đo](docs/agent-acceptance.md)

## Tài liệu dự án

| Tài liệu | Nội dung |
| --- | --- |
| [Kiến trúc hệ thống](architectures.md) | Phạm vi sản phẩm, trách nhiệm từng thành phần, ví dụ workflow và các quyết định còn mở. |
| [Use case và luồng dữ liệu](docs/use-cases.md) | 15 nhóm nghiệp vụ, vai trò, luồng chính, ngoại lệ và điều kiện hoàn thành. |
| [Hợp đồng REST API](docs/rest-api.md) | Phiên đăng nhập, tài nguyên, vòng đời run, SSE, hộp thư và mã lỗi. |
| [Mô hình quan hệ](docs/erd.md) · [Lược đồ MySQL](docs/schema.mysql.sql) | Quan hệ giữa tài khoản, agent, workflow, lượt chạy, bằng chứng và hội thoại, kèm DDL. |
| [Cấu trúc dự án](docs/project-structure.md) | Tổ chức mã nguồn đề xuất, thư viện, bản build frontend và thư mục dữ liệu trên máy chủ. |
| [Lộ trình triển khai](docs/roadmap.md) | 10 giai đoạn từ nền tảng Windows đến nghiệm thu và bàn giao. |
| [Nghiệm thu agent và Messenger](docs/agent-acceptance.md) | Môi trường thử, kết quả đã đo, cách chạy lại và phần cần xác minh trên máy đích. |

**Chủ sở hữu dự án** · Haiyan
