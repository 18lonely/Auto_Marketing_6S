# Mô hình dữ liệu AutoMarketing

[Sơ đồ cấu trúc dự án](project-structure.md) · [Use case](use-cases.md) · [DDL MySQL](schema.mysql.sql)

Đọc mỗi quan hệ từ trái sang phải. Một đầu mút có vòng tròn cho phép số lượng bằng 0. Nhãn cạnh là cột khóa ngoại ở bảng con. Một số bảng xuất hiện ở nhiều hình để nối các luồng nghiệp vụ. Sơ đồ hiển thị các thuộc tính chính, DDL chứa toàn bộ kiểu, chỉ mục và ràng buộc.

## Tài khoản, tài nguyên và agent

```mermaid
erDiagram
    users {
        bigint id PK
        varchar email
        varchar password_hash
        enum role
        varchar zalo_chat_ref
        datetime created_at
    }
    sessions {
        bigint id PK
        bigint user_id
        binary token_hash
        datetime expires_at
        datetime revoked_at
    }
    invitations {
        bigint id PK
        varchar email
        bigint invited_by
        binary token_hash
        datetime expires_at
        enum status
        bigint activated_user_id
    }
    profiles {
        bigint id PK
        bigint owner_id
        varchar name
        varchar data_dir
        varchar credentials_ref
        enum status
    }
    pages {
        bigint id PK
        bigint owner_id
        varchar name
        varchar meta_page_id
        varchar official_name
        varchar token_ref
        varchar source_app_id
    }
    resource_grants {
        bigint id PK
        bigint grantee_id
        bigint granted_by
        bigint page_id
        bigint profile_id
        enum permission
    }
    cli_capabilities {
        bigint id PK
        varchar cli_name
        varchar version
        json capabilities
        boolean enabled
        datetime tested_at
    }
    agents {
        bigint id PK
        bigint owner_id
        varchar name
        varchar root_dir
    }
    agent_revisions {
        bigint id PK
        bigint agent_id
        int revision
        bigint cli_id
        varchar model
        varchar reasoning_level
        json manifest
    }
    knowledge_sources {
        bigint id PK
        bigint agent_id
        varchar relative_path
        binary version_hash
        varchar media_type
        enum status
        varchar index_ref
    }
    users ||--o{ sessions : "user_id"
    users ||--o{ invitations : "invited_by"
    users o|--o{ invitations : "activated_user_id"
    users ||--o{ profiles : "owner_id"
    users ||--o{ pages : "owner_id"
    users ||--o{ resource_grants : "grantee_id"
    users ||--o{ resource_grants : "granted_by"
    pages o|--o{ resource_grants : "page_id"
    profiles o|--o{ resource_grants : "profile_id"
    users ||--o{ agents : "owner_id"
    agents ||--o{ agent_revisions : "agent_id"
    cli_capabilities ||--o{ agent_revisions : "cli_id"
    agents ||--o{ knowledge_sources : "agent_id"
```

## Kích hoạt và thực thi

```mermaid
erDiagram
    workflows {
        bigint id PK
        bigint creator_id
        bigint agent_id
        varchar name
        text prompt
        enum action
        bigint page_id
        bigint profile_id
    }
    schedules {
        bigint id PK
        bigint workflow_id
        varchar expression
        varchar time_zone
        datetime next_due_at
        boolean enabled
    }
    webhook_events {
        bigint id PK
        bigint page_id
        varbinary event_key
        enum topic
        json payload
        datetime received_at
        enum status
    }
    runs {
        bigint id PK
        bigint workflow_id
        bigint initiator_id
        bigint agent_id
        bigint revision_id
        varchar cli_version
        varchar model
        int tool_call_limit
        int tool_calls_used
    }
    run_steps {
        bigint id PK
        bigint run_id
        int position
        varchar action
        int revision
        json payload
        enum status
    }
    worker_leases {
        bigint id PK
        bigint run_id
        bigint profile_id
        enum kind
        varchar holder
        binary generation
        json process_info
    }
    profile_sessions {
        bigint id PK
        bigint run_id
        bigint profile_id
        binary generation
        datetime opened_at
        datetime closed_at
        varchar close_reason
    }
    settings {
        bigint id PK
        tinyint singleton
        smallint max_parallel
        int approval_timeout_minutes
    }
    users ||--o{ workflows : "creator_id"
    agents ||--o{ workflows : "agent_id"
    pages o|--o{ workflows : "page_id"
    profiles o|--o{ workflows : "profile_id"
    users o|--o{ workflows : "approver_id"
    workflows ||--o{ schedules : "workflow_id"
    pages ||--o{ webhook_events : "page_id"
    workflows ||--o{ runs : "workflow_id"
    users ||--o{ runs : "initiator_id"
    agents ||--o{ runs : "agent_id"
    schedules o|--o{ runs : "schedule_id"
    webhook_events o|--o{ runs : "webhook_event_id"
    agent_revisions ||--o{ runs : "revision_id, agent_id"
    runs ||--o{ run_steps : "run_id"
    runs ||--o{ worker_leases : "run_id"
    profiles o|--o| worker_leases : "profile_id"
    runs ||--o{ profile_sessions : "run_id"
    profiles ||--o{ profile_sessions : "profile_id"
```

## Tiến độ, phê duyệt và kết quả

```mermaid
erDiagram
    run_events {
        bigint id PK
        bigint run_id
        bigint seq
        bigint step_id
        varchar kind
        json payload
        datetime created_at
    }
    evidence {
        bigint id PK
        bigint step_id
        varchar kind
        varchar external_id
        varchar artifact_ref
        json details
        datetime created_at
    }
    approvals {
        bigint id PK
        bigint step_id
        int revision
        bigint approver_id
        json content_snapshot
        binary token_hash
        datetime expires_at
    }
    notification_outbox {
        bigint id PK
        bigint approval_id
        enum status
        varchar message_ref
        int attempts
        datetime next_attempt_at
        datetime claim_until
    }
    runs ||--o{ run_events : "run_id"
    run_steps o|--o{ run_events : "step_id, run_id"
    run_steps ||--o{ evidence : "step_id"
    run_steps ||--o{ approvals : "step_id"
    users ||--o{ approvals : "approver_id"
    approvals o|--o| notification_outbox : "approval_id"
```

## Hộp thư và ca học

```mermaid
erDiagram
    pages o|--o{ agents : "messenger_page_id"
    agents ||--o| messenger_routes : "agent_id, page_id"
    workflows ||--o| messenger_routes : "workflow_id, agent_id, page_id"
    pages ||--o{ messenger_conversations : "page_id"
    runs o|--o| messenger_conversations : "active_run_id"
    messenger_conversations ||--o{ messenger_messages : "conversation_id"
    runs o|--o{ messenger_messages : "run_id"
    messenger_conversations ||--o{ messenger_transitions : "conversation_id"
    messenger_transitions o|--o| notification_outbox : "transition_id"
    messenger_messages ||--o{ messenger_reviews : "message_id"
    knowledge_sources o|--o| messenger_reviews : "source_id"
```

Mỗi Page có tối đa một tuyến trả lời hiện hành. Khi lưu tuyến, dịch vụ khóa agent, kiểm chủ sở hữu, trigger message và action messenger_reply; chỉ gán messenger_page_id lần đầu. Agent từng dùng vẫn thuộc Page gốc sau khi đổi tuyến. Khóa hội thoại tuần tự hóa tiếp nhận tin, gửi và chuyển trạng thái. Tin chưa được xử lý nằm trong lịch sử, có tác giả, giờ xảy ra và liên kết run khi đủ điều kiện. Cùng giao dịch bàn giao tạo transition cho thông báo web và một outbox Zalo duy nhất. Hai khóa ngoại tùy chọn ở outbox xác định duy nhất một nguồn là approval hoặc transition.

Đánh giá tham chiếu tin gốc và phiên bản agent đã tạo câu trả lời. Server kiểm tin nhân viên cùng hội thoại, chủ Page và phiên bản ca dưới khóa trước khi lập nguồn. Mỗi phiên bản ca được duyệt có một nguồn ở đường dẫn ổn định theo ca/revision trong vùng agent. Lưu nguồn pending và source_id trong cùng giao dịch, tiếp tục lập chỉ mục theo trạng thái nguồn sau restart. Khi duyệt bản thay thế, đổi trạng thái nguồn cũ thành superseded để truy vấn chỉ lấy bản đang áp dụng.

## Quyết định mô hình hóa

- **Quyền.** Chủ sở hữu lấy từ tài nguyên. Mỗi dòng grant cấp một quyền cho một người trên đúng một Page hoặc profile. Hai khóa UNIQUE chặn cấp lặp. Dịch vụ kiểm tra quyền chia sẻ và giới hạn quyền người cấp trước khi ghi.
- **Agent.** Mỗi lần lưu cấu hình tạo revision bất biến. Manifest chứa phiên bản skill, tool, MCP và đường dẫn tương đối tới bản cấu hình. Nguồn upload và chỉ mục thuộc một agent. Khi truy xuất, lưu ID nguồn, hash phiên bản và đoạn tham chiếu vào evidence của bước.
- **Workflow và lượt chạy.** Phương án ban đầu cho mỗi workflow chọn tối đa một Page và một profile theo ví dụ nguồn. Mỗi lịch giữ múi giờ riêng. Dịch vụ đối chiếu workflow của lịch, Page và loại sự kiện trước khi tạo run. FK kép giữ revision đúng agent. Snapshot giữ prompt, đích, chính sách, người duyệt, trigger và cấu hình thực tế để truy vết khi workflow đổi.
- **Phê duyệt.** Một bước có nhiều phiên bản, mỗi phiên bản có tối đa một yêu cầu duyệt. Snapshot giữ nội dung, đích và hash tệp bất biến. Quyết định, thời hạn UTC và trạng thái xác định mã còn hiệu lực. Outbox tham chiếu thông điệp bảo vệ phía server để gửi lại liên kết trong hạn mà MySQL chỉ cần giữ hash mã.
- **Tài nguyên chạy.** settings chứa một hàng điều khiển. Các worker khóa hàng đó trước khi đếm và cấp slot. UNIQUE trên profile_id khóa một profile cho toàn máy. Slot có profile_id NULL. Generation phân biệt hai lần nhận việc. Khi trả khóa, lịch sử mở/đóng vẫn nằm trong profile_sessions. Người giao task và agent tra qua run_id.
- **Bằng chứng.** external_id lưu định danh dịch vụ. artifact_ref trỏ vào vùng tệp do server bảo vệ. details chứa trạng thái, permalink hoặc con trỏ nguồn tùy hành động. Bằng chứng Messenger có thể được bổ sung sau khi bước gửi đã thành công.
- **Lưu giữ lịch sử.** FK mặc định chặn xóa bản ghi đang được tham chiếu. Tắt lịch/workflow bằng enabled. Thu hồi grant bằng cách xóa dòng cấp quyền. Worker luôn đọc lại grant hiện hành trước khi sử dụng tài nguyên.

## Khởi tạo

Tạo database trống bằng tài khoản triển khai, chọn database đó trong MySQL client rồi chạy `SOURCE docs/schema.mysql.sql` từ thư mục gốc repo. DDL dành cho MySQL 8.0.16 trở lên có thực thi CHECK. Bộ ký tự là utf8mb4. Chuẩn hóa email trước khi tra và ghi vì collation của schema phân biệt hoa thường. Giá trị khởi tạo là một slot và hạn duyệt 30 phút. Đặt UTC cho từng kết nối. Quản lý nâng cấp sau lần khởi tạo bằng migration có phiên bản.
