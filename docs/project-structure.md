# Cấu trúc dự án AutoMarketing

[Kiến trúc nguồn](../architectures.md) · [Use case](use-cases.md) · [ERD](erd.md) · [Schema MySQL](schema.mysql.sql)

Thiết kế triển khai trên một Windows Server cho khoảng 20 thành viên và 20 profile. Cây dưới đây là bố cục đề xuất cho giai đoạn viết ứng dụng. Cargo package hiện có module quyết định trả lời Messenger và harness tích hợp. Binary `scheduler` đã chạy vòng quét hạn duyệt Messenger. Binary `web` phục vụ trang React cùng API phiên và duyệt Messenger. Binary `worker` nhận thông báo duyệt từ outbox, gọi Zalo Bot và phát hiện lệnh gửi Messenger bị gián đoạn; vòng xử lý run tổng quát còn trong kế hoạch triển khai.

```text
AutoMarketing/
├── architectures.md
├── docs/
│   ├── project-structure.md
│   ├── use-cases.md
│   ├── rest-api.md
│   ├── erd.md
│   └── schema.mysql.sql          # DDL khởi tạo
├── Cargo.toml
├── Cargo.lock
├── src/
│   ├── lib.rs                   # Module dùng chung cho ba binary
│   ├── bin/
│   │   ├── web.rs               # HTTP, webhook, WebSocket
│   │   ├── scheduler.rs         # Lịch đến hạn, hết hạn duyệt và lời mời
│   │   └── worker.rs            # Nhận run, chạy bước, xử lý việc nền và outbox
│   ├── web/                     # Bản build React, REST API /api/v1, session, CSRF và WebSocket
│   ├── auth/                    # Mật khẩu, lời mời, quyền theo tài nguyên
│   ├── agents/                  # Revision, nguồn kiến thức, cấu hình thực thi
│   ├── workflows/               # Trigger, snapshot, kế hoạch, duyệt, kết quả
│   ├── storage/                 # Truy vấn MySQL, giao dịch, vùng tệp được cấp
│   ├── execution/               # Slot, khóa profile, tiến trình Windows, phục hồi
│   └── integrations/
│       ├── cli/                 # Adapter Antigravity, Codex, Claude
│       ├── browser/             # Vòng đời profile, đăng nhập, đóng phiên
│       ├── rag/                 # Giao thức với tiến trình Python cục bộ
│       ├── meta/                # Page Test, webhook và bốn hành động Page
│       ├── zalo/                # Gửi thông báo duyệt
│       └── mail/                # Thư mời qua Gmail SMTP
├── frontend/
│   ├── package.json             # Script dev và build của Vite
│   ├── package-lock.json
│   ├── vite.config.js           # Proxy API khi phát triển
│   ├── index.html
│   ├── src/                     # Trang React, điều hướng, Fetch và WebSocket
│   └── dist/                    # Sản phẩm build để phát hành
├── python/rag/                  # Entry point index/query, dependency lock
└── tests/                       # Kiểm chứng tích hợp theo tiêu chí kiến trúc
```

## Thư viện và phần mềm

Rust, MySQL, RAG-Anything và các tích hợp nghiệp vụ đến từ kiến trúc nguồn. Frontend dùng ReactJS và Vite. Các crate dưới đây là đề xuất. Khi triển khai, khóa phiên bản sau khi thử trong phiên Windows chạy dịch vụ.

| Khu vực | Thư viện hoặc chương trình | Dữ liệu vào và trách nhiệm |
| --- | --- | --- |
| HTTP và giao diện | Rust `axum`, `tokio`, ReactJS, Vite, Fetch và WebSocket | Axum phục vụ tệp tĩnh, REST API và WebSocket. React dựng màn hình trong trình duyệt. [Luồng HTTP](rest-api.md) |
| Lưu trữ | MySQL/InnoDB, Rust `sqlx` với driver MySQL | Pool kết nối, bind tham số, giao dịch cấp việc, truy vấn quyền và lịch sử. |
| Kiểu dữ liệu | `serde`, `serde_json`, `uuid` | DTO có kiểu, snapshot JSON và mã yêu cầu chống trùng. |
| Lịch | `chrono`, `chrono-tz`, `cron` | Tính lần chạy kế tiếp theo biểu thức và múi giờ, lưu thời điểm UTC. |
| Tài khoản và tính toàn vẹn | `argon2`, `rand`, `sha2`, `hmac` | Băm mật khẩu bằng Argon2id, sinh mã ngẫu nhiên, băm token phiên/lời mời/duyệt, kiểm tra chữ ký webhook trên body gốc. |
| HTTP đi và SMTP | `reqwest` với TLS, `lettre` | Meta Graph, Messenger, Zalo Bot và Gmail SMTP. Credential do dịch vụ giữ. |
| Quan sát | `tracing`, `tracing-subscriber` | Log theo run/step, lọc trường nhạy cảm trước khi ghi hoặc phát WebSocket. |
| Cô lập Windows | `windows` (Windows API), `tokio::process` | ACL theo agent, tài khoản hạn quyền, Job Objects và quản lý cây tiến trình. |
| Agent | Antigravity CLI, Codex CLI, Claude CLI | Mỗi adapter khám phá khả năng của bản cài thực tế, dùng tài khoản CLI chung trên server. |
| Profile | stealth-browser-mcp đã cài | Gắn định danh vào vùng Chrome bền vững, mở/đóng phiên theo khóa độc quyền. |
| RAG | Python, `raganything` (RAG-Anything), backend OCR, model thị giác và embedding cục bộ | Lập chỉ mục và truy vấn văn bản/ảnh ngay trên máy. Chốt model/backend khi thử ảnh thực tế, kể cả khi chặn Internet. |

## Phát triển và triển khai giao diện

Khi phát triển, Vite phục vụ giao diện và chuyển tiếp `/api/v1/*` tới Axum, kể cả luồng WebSocket. Dùng HTTPS để thử cookie `Secure` và kiểm tra sự kiện được chuyển tới trình duyệt ngay sau khi ghi.

Khi đóng gói, chạy `npm ci` và `npm run build` trong `frontend/`, phát hành `dist/` cùng phiên bản backend. Axum phục vụ các tệp này trên Windows Server. Node chỉ tham gia bước phát triển và build. Axum định tuyến `/api/v1/*` và `/webhooks/meta` trước, giữ nguyên mã lỗi và kiểu phản hồi của từng endpoint. Các yêu cầu GET tới trang React như `/runs/103` trả `index.html` để mở trực tiếp hoặc tải lại. Tệp thiếu dưới `/assets/` trả `404`.

## Dữ liệu ngoài repository

```text
<data-root>/
├── agents/<user-id>/<agent-id>/
│   ├── revisions/<revision>/    # Manifest CLI/model, skill, tool, khai báo MCP
│   ├── sources/<source-id>/     # Tệp upload có phiên bản
│   ├── index/                   # Chỉ mục RAG riêng
│   └── runs/<run-id>/           # Workspace, bản kết quả, tệp đính kèm và bằng chứng
├── profiles/<profile-id>/       # Dữ liệu Chrome bền vững do dịch vụ quản lý
└── integration-secrets/         # Kho bí mật bảo vệ bằng ACL và mã hóa phía server
```

Web giải quyết định danh nội bộ thành đường dẫn sau khi kiểm quyền. Worker lưu tham chiếu vào MySQL. Chương trình thành viên chỉ được chạy bằng quyền Windows thông thường trong vùng agent được cấp. Tách tài khoản tiến trình giữ token, đăng nhập CLI và kết nối MySQL khỏi mã của thành viên. Worker có thể giao công việc cho Python qua stdin/stdout với thông điệp có kiểu. Chỉ tiến trình suy luận cục bộ được nhận tệp, truy vấn và trích đoạn RAG.

Domain HTTPS hiện có dẫn webhook và liên kết duyệt tới web. Scheduler ghi run vào MySQL. Worker đọc hàng đợi, ghi trạng thái và sự kiện trước khi web phát WebSocket. Service account, đường dẫn dữ liệu tuyệt đối, khả năng gắn lại profile sau reboot và mức cô lập của từng CLI phải xác minh trên máy đích. `STEALTH_BROWSER_MCP_DATA_DIR` là thư mục đầu ra MCP. Thư mục Chrome bền vững cần cấu hình và thử riêng.
