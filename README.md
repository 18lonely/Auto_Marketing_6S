# AutoMarketing

AutoMarketing giúp đội marketing quản lý nhiều Facebook Page và giao cho agent soạn nội dung từ kho kiến thức riêng. Phần có thể chạy thử hiện nay tập trung vào Messenger. Người phụ trách Page có thể thử câu trả lời, kiểm tra nguồn và duyệt bản nháp trước khi gửi cho khách.

## <img src="docs/icons/inbox.svg" width="21" height="21" alt=""> Messenger hiện có

| Chức năng | Cách dùng và kết quả |
| --- | --- |
| Thử câu trả lời | Mở `/messenger/tests`, đăng nhập bằng tài khoản có quyền thử trên Page, chọn Page rồi nhập câu hỏi và ngữ cảnh nếu cần. Màn hình cho biết agent sẽ trả lời gì hoặc vì sao cần bàn giao, kèm phiên bản agent và nguồn đã dùng. Phép thử không gửi tin cho khách. |
| Duyệt bản nháp | Người được giao duyệt mở liên kết từ thông báo Zalo, đăng nhập và kiểm tra đích gửi cùng nội dung. Chọn **Duyệt** để cho phép gửi đúng phiên bản đó hoặc **Từ chối** để dừng bản nháp. Khi nội dung được sửa, bản mới cần được duyệt lại. |
| Xử lý tin đến | Webhook tiếp nhận tin nhắn văn bản của khách. Hệ thống xếp tin theo từng cặp Page và người gửi, tính đến tin khách vừa bổ sung và kiểm tra bản nháp trước khi cấp lệnh gửi. |
| Theo dõi tin đi | Hệ thống lưu mã tin nhắn khi Meta tiếp nhận. Hai mốc **đã giao** và **đã đọc** được cập nhật khi có biên nhận khớp với tin trong đúng hội thoại. |
| Đối soát sau gián đoạn | Nếu worker dừng giữa lúc gửi, lệnh có kết quả chưa rõ được chuyển sang chờ đối soát. Hệ thống dùng bản sao tin đi do Meta gửi về để khớp Page, người nhận và nội dung, tránh gửi hai lần cho khách. |

Các luồng trên đã được thử trên Windows với dữ liệu mẫu và dịch vụ mô phỏng. Việc nhận callback từ Page thật, giao thông báo qua bot Zalo thật và vận hành trên domain HTTPS triển khai còn chờ nghiệm thu. [Phạm vi kiểm thử và kết quả](docs/agent-acceptance.md)

## <img src="docs/icons/workflow.svg" width="21" height="21" alt=""> Các chức năng theo thiết kế

### Thành viên, Page và agent

| Chức năng | Người dùng thực hiện việc gì? |
| --- | --- |
| Tài khoản và phân quyền | Quản trị viên gửi lời mời qua Gmail SMTP. Thành viên kích hoạt tài khoản bằng mã dùng một lần. Chủ Page hoặc profile cấp và thu hồi riêng từng quyền xem, chạy, sửa, duyệt và chia sẻ. |
| Quản lý Facebook Page | Chủ Page kiểm tra token để xác nhận đúng Page và biết token cho phép làm gì. Khi đổi token, hệ thống kiểm tra lại Page trước khi dùng thông tin mới. |
| Profile trình duyệt | Thành viên chọn profile cho bước cần mở trình duyệt trên server. Mỗi profile giữ phiên đăng nhập riêng. Trong lúc một lượt chạy sử dụng profile, các lượt khác phải chờ. |
| Cấu hình agent | Thành viên chọn CLI, model, mức suy luận, skill và công cụ cho từng agent. Cấu hình có phiên bản để khi xem lại một lượt chạy, người phụ trách biết agent đã dùng thiết lập nào. |
| Kho kiến thức | Thành viên đưa tài liệu và hình ảnh vào kho riêng của agent. Thiết kế tìm kiếm cục bộ cho phép tra văn bản, chữ trên ảnh và đặc điểm hình ảnh, đồng thời trả về nguồn để người duyệt đối chiếu. |

### Quy trình và hành động trên Page

Một workflow lưu yêu cầu cho agent, Page đích, tài nguyên cần dùng và người duyệt. Thành viên có thể chạy thủ công, hẹn lịch theo múi giờ hoặc dùng bình luận và tin nhắn làm sự kiện kích hoạt. Mỗi lần kích hoạt tạo một lượt chạy có lịch sử riêng.

| Hành động | Kết quả dùng để kiểm tra |
| --- | --- |
| Đăng bài | Lưu ID bài và liên kết khi lấy được để mở lại bài trên đúng Page. |
| Đăng reel | Lưu ID video và theo dõi trạng thái xuất bản sau bước tải lên. |
| Trả lời bình luận | Lưu ID bình luận gốc cùng ID phản hồi để tìm lại câu trả lời công khai. |
| Trả lời Messenger | Lưu ID tin nhắn và cập nhật biên nhận giao, đọc của hội thoại. |

Ba bộ tích hợp đăng bài, đăng reel và trả lời bình luận nằm trong lộ trình. Với quy trình cần duyệt, người phụ trách kiểm tra nội dung và đích gửi trước khi worker thực hiện hành động. Hạn duyệt mặc định theo thiết kế là 30 phút và quản trị viên có thể điều chỉnh. [Các giai đoạn triển khai](docs/roadmap.md)

### Bàn giao hội thoại và theo dõi công việc

- **Bàn giao cho nhân viên.** Khi khách cần người hỗ trợ hoặc nhân viên trực tiếp trả lời, bot tạm dừng ở hội thoại đó. Nhóm phụ trách nhận thông báo qua Zalo. Chủ Page có thể bật lại bot hoặc hẹn giờ tiếp tục.
- **Dùng lại câu trả lời đã duyệt.** Người đánh giá chấm câu trả lời từ 1 đến 10, ghi nhận xét và đề xuất bản sửa. Chủ Page chọn đáp án mẫu để bổ sung vào kho kiến thức của agent phụ trách.
- **Theo dõi lượt chạy.** Thành viên xem tiến độ từng bước, hủy lượt chạy hoặc mở lại lịch sử sau khi đóng tab. Lịch sử lưu lỗi, quyết định duyệt và bằng chứng của hành động. Quản trị viên đặt giới hạn số lượt chạy đồng thời.

## <img src="docs/icons/architecture.svg" width="21" height="21" alt=""> Kiến trúc triển khai

Thiết kế hướng tới một Windows Server phục vụ khoảng 20 thành viên và 20 profile trình duyệt. Đây là quy mô mục tiêu, còn cần kiểm thử tải trên máy triển khai. [Thiết kế kiến trúc](architectures.md)

[![Sơ đồ triển khai từ giao diện React xuống các dịch vụ tích hợp](docs/deployment.svg)](docs/deployment.svg)

Trong kiến trúc đích, React gửi chỉ dẫn qua WebSocket và nhận kế hoạch, câu trả lời cùng tin Messenger ngay khi có cập nhật. Axum và worker ghi MySQL trước khi báo thay đổi qua Redis. Đóng tab rồi mở lại sẽ đọc tiếp lịch sử từ vị trí cuối. Phần realtime đang ở giai đoạn thiết kế. [Hợp đồng giao tiếp](docs/rest-api.md) · [Tiến độ triển khai](docs/roadmap.md)

## Chạy thử Messenger trên Windows

Cài Rust hỗ trợ edition 2024 cùng bộ công cụ build C/C++ cho MSVC. Từ thư mục gốc của dự án, chạy bộ thử độc lập bằng lệnh sau.

```powershell
cargo test --locked --test messenger_harness
```

Bộ thử dùng hai Page giả có cùng mã sản phẩm, hai tệp SQLite tạm và dịch vụ nhận tin mô phỏng. Các ca thử kiểm tra việc cách ly nguồn giữa hai Page, chọn đúng người nhận và phục hồi sau khi worker dừng. Một ca hiển thị `ignored` vì ca phục hồi tự gọi nó trong tiến trình riêng. Để thử giao diện duyệt và API với MySQL, xem [hướng dẫn nghiệm thu](docs/agent-acceptance.md).

## Tài liệu dự án

| Khi cần | Tài liệu |
| --- | --- |
| Hiểu phạm vi sản phẩm và trách nhiệm của từng thành phần | [Kiến trúc hệ thống](architectures.md) |
| Tra vai trò, luồng nghiệp vụ và các trường hợp ngoại lệ | [Use case và luồng dữ liệu](docs/use-cases.md) |
| Tích hợp giao diện hoặc tra mã lỗi | [Hợp đồng REST API](docs/rest-api.md) |
| Tra quan hệ dữ liệu và định nghĩa bảng | [Mô hình quan hệ](docs/erd.md) · [Lược đồ MySQL](docs/schema.mysql.sql) |
| Tìm vị trí mã nguồn, bản build và dữ liệu trên server | [Cấu trúc dự án](docs/project-structure.md) |
| Xem thứ tự triển khai và phần còn chờ nghiệm thu | [Lộ trình](docs/roadmap.md) · [Kết quả kiểm thử](docs/agent-acceptance.md) |

### Triển khai HTTPS và đo tải Messenger

1. Với database đã có dữ liệu, chạy [migration bộ đếm đăng nhập](docs/migrations/001-login-windows.sql) một lần trước khi cập nhật web. Database mới đã có bảng này trong lược đồ khởi tạo.
2. [Cấu hình nginx](deploy/nginx.conf) dành cho proxy chạy cùng máy với web. Thay hai tên miền mẫu, đặt chứng chỉ TLS và khóa tương ứng trong thư mục `certs` cạnh file cấu hình, rồi kiểm tra bằng `nginx -t` trước khi nạp. Host Meta chỉ chuyển tiếp webhook. Host vận hành yêu cầu chứng chỉ khách do CA nội bộ trong `operator-ca.crt` cấp, sau đó người dùng đăng nhập vào ứng dụng. Cấp chứng chỉ riêng cho từng người vận hành và cấu hình danh sách thu hồi của CA khi triển khai.
3. Cấu hình này giả định nginx trực tiếp nhận IP khách. Proxy cho phép trung bình 10 yêu cầu đăng nhập/phút/IP và một nhóm 5 yêu cầu vượt tốc độ tức thời. Web cho phép 10 lần thử/tài khoản trong cửa sổ 60 giây, dùng chung qua MySQL. Cấp bí mật Meta cho web và token thông báo Zalo cho worker gửi thông báo qua cấu hình dịch vụ. Khi thay token, khởi động lại tiến trình liên quan rồi kiểm tra bằng Page và người nhận thử nghiệm.
4. Đặt `AUTOMARKETING_WEB_DB_CONNECTIONS` và `AUTOMARKETING_WORKER_DB_CONNECTIONS` theo số kết nối dành cho **mỗi tiến trình** (mặc định 10). Scheduler dùng một kết nối. Khi thêm bản sao, cộng hạn mức của tất cả tiến trình và dành kết nối cho quản trị, sao lưu cùng các tác vụ khác. Có thể thêm web trên cổng loopback thứ hai vào nhóm `upstream` sau khi kiểm tra khả năng tiếp nhận request của tiến trình đó.
5. Để đo lại, trỏ `AUTOMARKETING_MYSQL_TEST_URL` tới database **trống**, tên bắt đầu bằng `automarketing_test_`. Bật `AUTOMARKETING_POOL_TIMING=1` cho lần đo, chạy `cargo test --test mysql_approval approval_and_crash_recovery -- --ignored --nocapture`. Test dùng Node, webhook ký bằng khóa fixture và bộ gửi giả lập. Kết quả gồm p95 của webhook theo kích thước lô, xem và gửi quyết định, thời gian lấy kết nối cho từng lượt ghi inbox (µs), số sự kiện còn chờ và tuổi sự kiện cũ nhất khi kết thúc. Bỏ biến timing sau khi đo.

Để so sánh **một và hai worker** trên luồng biên nhận giao tin, chạy `cargo test --test mysql_worker_latency -- --ignored --nocapture` hai lần. Đặt `AUTOMARKETING_BENCH_WORKERS` lần lượt là `1` và `2`, mỗi lần trỏ `AUTOMARKETING_MYSQL_TEST_URL` tới một database thử trống riêng. Chạy tuần tự trên cùng máy. Mỗi cấu hình chạy ba đợt, mỗi đợt gửi 64 biên nhận qua webhook rồi phát lại cả lô trước khi khởi động worker. Test giữ lịch sử giữa các đợt để hai cấu hình gặp cùng mức tích lũy dữ liệu.

`p95_ms` tính từ lúc MySQL ghi nhận biên nhận đến lần đầu bài đo quan sát thấy trạng thái đã xử lý, lấy mẫu cách nhau khoảng 10 ms. `drain_ms` tính từ lúc khởi động worker đến khi quan sát đủ 64 kết quả. Bài thử chạy worker ở chế độ `--recovery-only`, chỉ đối soát và phục hồi.

Với worker chạy bình thường, dùng `cargo test --test mysql_messenger_admission -- --ignored --nocapture` trên một database thử trống riêng để đo từ webhook đầu tiên đến lúc đầu vào đã sẵn sàng cho bước soạn nháp. Hai worker cùng nhận việc, cố định revision của agent và gộp các tin cùng hội thoại. Mỗi run mới dành hai lượt gọi tool cho đánh giá và gửi.

**Chạy đến bộ nhận Messenger cục bộ.** Đặt `AUTOMARKETING_MESSENGER_MOCK_ADDR` trên worker thành địa chỉ IP loopback và cổng của bộ nhận thử. Worker gửi `POST /messages` với `message_id`, `page`, `psid` (mảng byte) và `text`. Bộ nhận trả JSON có `message_id` dạng chuỗi. Worker lấy slot theo `settings.max_parallel`, đánh giá nguồn, thực hiện chính sách duyệt của workflow và đóng run khi có biên nhận. Khi kết quả gửi chưa rõ, worker giữ run ở `reconcile` để chờ bằng chứng từ webhook. Khi bỏ biến địa chỉ, worker dừng ở hàng đợi soạn nháp.

Chạy `cargo test --locked --test mysql_messenger_executor -- --ignored --nocapture` với một database thử trống riêng để kiểm toàn luồng, gồm hai worker, Messenger và Zalo giả, quyết định duyệt qua API, bàn giao, tin đến trong khi chờ duyệt và khởi động lại sau khi mất biên nhận. Bài thử tự mở các cổng loopback. Để đo với E5 và Qwen thật, đặt thêm `AUTOMARKETING_EVAL_MODEL`, `AUTOMARKETING_EMBED_ADDR` và `AUTOMARKETING_CHAT_ADDR` theo [cấu hình model cục bộ](docs/agent-acceptance.md).

**Chủ sở hữu dự án** · Haiyan
