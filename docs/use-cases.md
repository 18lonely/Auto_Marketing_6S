# Use case và luồng dữ liệu AutoMarketing

[Kiến trúc nguồn](../architectures.md) · [Cấu trúc triển khai](project-structure.md) · [ERD](erd.md) · [DDL](schema.mysql.sql)

Thành viên thao tác qua giao diện ReactJS. Giao diện gửi dữ liệu form và đọc trạng thái theo [hợp đồng REST API](rest-api.md). Admin quản lý lời mời, khả năng CLI và Settings. Người được chỉ định quyết định từng yêu cầu duyệt. Scheduler, webhook và worker tiếp tục xử lý kể cả khi người dùng đóng tab. Các nút, trạng thái giao diện và cách chia giao dịch dưới đây là thiết kế đề xuất. Tất cả thời điểm lưu theo UTC, giao diện hiển thị với múi giờ đã chọn.

## 01 · Mời thành viên và kích hoạt tài khoản

### UC-01A · Gửi hoặc gửi lại lời mời

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Admin mời một người tham gia hệ thống. |
| Tiền điều kiện | Admin đã đăng nhập. |
| Kích hoạt | Admin bấm **Gửi lời mời** cho một email. |
| Hậu điều kiện thành công | Lời mời mới ở trạng thái `pending`. Admin thấy kết quả tiếp nhận của SMTP. |

**Luồng chính**

1. Admin đăng nhập, nhập email, bấm **Gửi lời mời**. Web kiểm tra quyền admin, chuẩn hóa email và kiểm tra tài khoản đang tồn tại.
2. Web sinh mã ngẫu nhiên, ghi hash vào invitations với hạn khoảng 30 phút. Khi gửi lại, khóa bản ghi liên quan, thu hồi lời mời đang chờ và tạo mã mới trong một giao dịch. Chỉ gửi thư sau commit.
3. Dịch vụ mail lấy app password từ kho bí mật và gửi liên kết qua Gmail SMTP. Web báo thư đã được SMTP tiếp nhận hoặc báo lỗi để admin gửi lại. Mật khẩu SMTP và mã mời không xuất hiện trong log.

**Luồng thay thế và ngoại lệ**

Bước 3 · SMTP báo lỗi sau khi giao dịch đã commit. UI báo gửi lỗi và cho admin gửi lại.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Email đã có lời mời đang chờ | Admin gửi lại thành công | Mã cũ bị thu hồi. Chỉ mã mới còn dùng được để kích hoạt. |

### UC-01B · Kích hoạt tài khoản

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người nhận tạo tài khoản bằng lời mời. |
| Tiền điều kiện | Người nhận có liên kết mời. |
| Kích hoạt | Người nhận mở liên kết kích hoạt. |
| Hậu điều kiện thành công | Tài khoản được tạo, lời mời trỏ đến tài khoản và UI chuyển sang đăng nhập. |

**Luồng chính**

1. Người nhận mở `/activate#token=…`. React gửi mã tới API xem lời mời. Web tra hash, hiển thị email đã mời và form đặt mật khẩu. Khi bấm **Kích hoạt**, web kiểm tra lại mã, hạn, trạng thái và email ngay trong giao dịch có khóa, băm mật khẩu, thêm users, đánh dấu lời mời used và ghi activated_user_id.
2. API trả thông tin tài khoản vừa tạo sau commit, giao diện chuyển đến trang đăng nhập. Hai lần gửi form chỉ có một lần tạo tài khoản. Link cũ, hết hạn hoặc đã dùng trả trạng thái tương ứng. Scheduler chuyển lời mời quá hạn sang expired và kết thúc đăng ký đang chờ.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu mã đã dùng, bị thu hồi hoặc hết hạn, API trả trạng thái tương ứng và từ chối tạo tài khoản.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một lời mời còn hạn | Hai yêu cầu kích hoạt đến đồng thời | Chỉ có một tài khoản được tạo và `activated_user_id` trỏ đến tài khoản đó. |

## 02 · Đăng nhập, mở màn hình và đăng xuất

### UC-02A · Đăng nhập

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên mở phiên làm việc. |
| Tiền điều kiện | Tài khoản đã kích hoạt. |
| Kích hoạt | Thành viên gửi form đăng nhập. |
| Hậu điều kiện thành công | Trình duyệt nhận cookie phiên và có thể đọc thông tin người dùng hiện tại. |

**Luồng chính**

1. Tại `/login`, thành viên gửi email và mật khẩu. Web tra tài khoản trong `users` và kiểm tra hash mật khẩu.
2. Web tạo phiên, lưu hash và hạn vào `sessions`, trả cookie HttpOnly, Secure. React đọc người dùng và token CSRF qua `GET /api/v1/sessions/current`.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu email hoặc mật khẩu sai, dùng cùng thông báo lỗi đăng nhập.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một tài khoản đang hoạt động | Thành viên gửi đúng mật khẩu | Cookie phiên cho phép đọc lại đúng tài khoản sau khi tải lại trang. |

### UC-02B · Mở màn hình theo quyền

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên xem tài nguyên mình được phép truy cập. |
| Tiền điều kiện | Trình duyệt có cookie phiên. |
| Kích hoạt | Thành viên mở màn hình hoặc tải lại URL đã lưu. |
| Hậu điều kiện thành công | Danh sách và thao tác hiển thị theo quyền hiện hành. |

**Luồng chính**

1. API kiểm phiên và quyền trên đối tượng. Với yêu cầu thay đổi dữ liệu bằng cookie phiên, API kiểm thêm token CSRF.
2. Danh sách Profiles/Fanpages lấy tài nguyên sở hữu và tài nguyên có grant thích hợp. Danh sách agent giới hạn theo chủ. Nút thao tác phản ánh quyền hiện hành. API kiểm quyền lại khi nhận yêu cầu, kể cả với URL cũ.

**Luồng thay thế và ngoại lệ**

Bước 1 · Phiên hết hạn dẫn đến đăng nhập lại trước khi đọc thêm dữ liệu hoặc nối lại SSE. Thiếu quyền truy cập bị từ chối.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Thành viên đã mất quyền trên một Page | Mở lại URL của Page | API từ chối truy cập dù URL từng dùng được. |

### UC-02C · Đăng xuất

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên kết thúc phiên hiện tại. |
| Tiền điều kiện | Thành viên đang có phiên hợp lệ. |
| Kích hoạt | Thành viên bấm **Đăng xuất**. |
| Hậu điều kiện thành công | Phiên bị thu hồi và cookie được xóa. |

**Luồng chính**

1. React gửi `DELETE /api/v1/sessions/current`.
2. API ghi `revoked_at` và yêu cầu trình duyệt xóa cookie.

**Luồng thay thế và ngoại lệ**

Sau bước 2 · Nếu tab khác còn mở, yêu cầu tiếp theo dùng phiên cũ phải đăng nhập lại.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai tab dùng chung phiên | Đăng xuất từ một tab rồi đọc run từ tab kia | Yêu cầu dùng phiên cũ trả `401`. |

## 03 · Tạo, cấu hình và sử dụng profile

### UC-03A · Tạo profile

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên tạo profile để dùng trong workflow. |
| Tiền điều kiện | Thành viên đã đăng nhập. |
| Kích hoạt | Thành viên gửi form tạo profile. |
| Hậu điều kiện thành công | Profile có chủ sở hữu, vùng dữ liệu và tham chiếu credential. |

**Luồng chính**

1. Thành viên bấm **Tạo profile**, nhập tên, UID, mật khẩu và khóa TOTP. Web cấp profile ID, lưu credential ở kho bí mật, ghi owner, credentials_ref và data_dir vào profiles. Nếu ghi DB lỗi, dọn bí mật vừa tạo. UI trả tên và trạng thái new.

**Luồng thay thế và ngoại lệ**

Bước 1 · Ghi DB thất bại thì dọn credential vừa tạo.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Kho bí mật đã lưu credential | Ghi profile vào DB thất bại | Credential vừa tạo được dọn và UI không báo tạo thành công. |

### UC-03B · Cập nhật cấu hình profile

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ profile hoặc người có quyền `configure` cập nhật cấu hình. |
| Tiền điều kiện | Profile đã tồn tại. |
| Kích hoạt | Thành viên bấm lưu thay đổi. |
| Hậu điều kiện thành công | Cấu hình tham chiếu đúng credential sau cập nhật. |

**Luồng chính**

1. Chủ hoặc người có quyền configure mở cấu hình và lưu thay đổi. Web cập nhật tham chiếu an toàn. Màn hình quản lý hiển thị trạng thái, không cung cấp phiên tương tác cho máy khách.

**Luồng thay thế và ngoại lệ**

Bước 1 · API kiểm lại quyền khi lưu. Người thiếu quyền nhận lỗi `403`.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Người dùng chỉ có quyền `run` | Gửi thay đổi cấu hình | API từ chối và cấu hình đã lưu giữ nguyên. |

### UC-03C · Dùng profile cho bước trình duyệt

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker mở và đóng phiên trình duyệt cho một bước của run. |
| Tiền điều kiện | Bước chỉ định một profile. |
| Kích hoạt | Worker nhận bước cần trình duyệt. |
| Hậu điều kiện thành công | Phiên được ghi nhận và lease được trả sau khi tiến trình đã đóng. |

**Luồng chính**

1. Khi một bước cần trình duyệt, worker kiểm tra quyền run, giữ lease riêng của profile, kiểm tra đúng vùng dữ liệu Chrome rồi yêu cầu phần mềm trên server mở phiên. Ghi profile_sessions với run, profile, generation và giờ mở.
2. Dịch vụ đăng nhập khi cần và chỉ trả trạng thái đăng nhập cho agent.
3. Nếu Facebook yêu cầu xác minh hoặc đăng nhập lỗi, worker dừng lượt, ghi lỗi đã lọc và trả trạng thái lên UI. Khi hoàn tất, hủy, lỗi hay mất quyền, worker đóng phiên, ghi giờ đóng và trả lease sau khi xác nhận tiến trình đã đóng. Lượt khác muốn dùng cùng profile tiếp tục sau thời điểm này.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu profile đang bận, lượt chuyển `waiting_resource` và trả slot theo UC 11. Bước 2 · Nếu Facebook yêu cầu xác minh, xử lý theo bước 3.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai run cần cùng profile | Run đầu đang đóng trình duyệt | Run sau chỉ mở phiên sau khi xác nhận tiến trình cũ đã đóng và lease được trả. |

**Cần chốt.** Chủ dự án chỉ định 2fa.live làm nguồn OTP. Phương án này chuyển khóa TOTP dài hạn ra ngoài và cho phép bên nhận sinh mã tương lai. Quyết định cho phép chuyển khóa còn mở.

## 04 · Thêm Fanpage, Test và đổi token

### UC-04A · Kiểm tra và thêm Fanpage

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên xác định đúng Page trước khi lưu token. |
| Tiền điều kiện | Thành viên đã đăng nhập và có Page token. |
| Kích hoạt | Thành viên bấm **Test** rồi chọn lưu Page. |
| Hậu điều kiện thành công | Page có chủ, Page ID, kết quả kiểm tra và tham chiếu token. |

**Luồng chính**

1. Thành viên nhập **Tên Fanpage**, **Page token** rồi bấm **Test**. Web chuyển token đến dịch vụ Meta qua kênh nội bộ. Dịch vụ gửi yêu cầu chỉ đọc để lấy Page ID, tên chính thức và App nguồn nếu xác định được.
2. Web trả tên chính thức để đối chiếu, giờ Test, trạng thái token, khả năng từng hành động và trạng thái webhook theo chủ đề. Nếu thiếu dữ liệu, hiển thị “chưa xác minh”. Test token thành công chỉ xác nhận phần đã kiểm tra.
3. Bấm **Lưu**, web kiểm tra kết quả gắn đúng token vừa nhập, lưu token vào kho bí mật rồi ghi pages với owner, token_ref, Page ID và kết quả Test. Trùng Page ID trả lỗi xung đột. Thành viên có thể nhập token do App dự án cấp hoặc token đã có.

**Luồng thay thế và ngoại lệ**

Bước 3 · Nếu Page ID đã tồn tại, trả lỗi xung đột. Token lưu phải khớp với token của lần Test.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Token A đã Test | Thành viên đổi sang token B rồi bấm lưu | Kết quả Test của A không được dùng để lưu B. |

### UC-04B · Đổi token của Fanpage

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người có quyền `configure` thay credential của cùng Page. |
| Tiền điều kiện | Page đã được lưu. |
| Kích hoạt | Thành viên gửi token thay thế. |
| Hậu điều kiện thành công | Token mới trỏ đúng Page. Lịch vẫn tham chiếu Page đó. |

**Luồng chính**

1. Khi đổi token, kiểm configure và Test lại. Chỉ chuyển token_ref sau khi Page ID khớp, giữ lịch trỏ đến cùng Page. Sai ID hoặc Test lỗi trả lý do và tiếp tục sử dụng cấu hình đã lưu. Đánh giá lại khả năng hành động và xác minh lại webhook khi đổi App nguồn.
2. Bộ chọn task đọc capabilities để bật hoặc khóa từng hành động kèm lý do. Đăng ký và nhận sự kiện thử đúng Page/App/chủ đề mới cho phép bật trigger tương ứng. Worker kiểm tra điều kiện tại thời điểm gửi.

**Luồng thay thế và ngoại lệ**

Bước 1 · Sai Page ID hoặc Test lỗi thì giữ tham chiếu token cũ và hiển thị lý do.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Token mới thuộc App khác nhưng đúng Page | Thành viên đổi token thành công | Khả năng hành động được đánh giá lại. Trigger chỉ bật sau khi xác minh đúng Page, App và chủ đề. |

## 05 · Chia sẻ và thu hồi tài nguyên

### UC-05A · Cấp quyền trên tài nguyên

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ tài nguyên hoặc người có quyền `share` chia sẻ Page hoặc profile. |
| Tiền điều kiện | Tài nguyên và tài khoản nhận đã tồn tại. |
| Kích hoạt | Người cấp chọn người nhận và tập quyền. |
| Hậu điều kiện thành công | Tập quyền mới có hiệu lực trên đúng tài nguyên. |

**Luồng chính**

1. Chủ hoặc thành viên có share mở **Chia sẻ**, chọn người nhận và các quyền view, run, configure, approve, share; riêng Page có thêm `reply` (trả lời), `rate` (đánh giá) và `test` (thử agent) cho đúng Page hoặc profile. Web kiểm tra quyền được phép cấp và lưu từng quyền vào resource_grants trong một giao dịch.
2. UI người nhận đọc lại danh sách. Quyền chạy cho phép chọn tài nguyên trong task. Sửa và chia sẻ tiếp được kiểm tra độc lập. Quyền approve là điều kiện để được chọn làm người duyệt.

**Luồng thay thế và ngoại lệ**

Bước 1 · API từ chối tập quyền vượt phạm vi được phép cấp.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Người nhận chỉ được cấp `run` | Mở bộ chọn task rồi thử sửa cấu hình | Có thể chọn tài nguyên để chạy. API từ chối sửa cấu hình. |

### UC-05B · Thu hồi quyền trên tài nguyên

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người quản lý chia sẻ thu hồi một phần hoặc toàn bộ quyền đã cấp. |
| Tiền điều kiện | Người nhận đang có grant trên tài nguyên. |
| Kích hoạt | Người quản lý lưu tập quyền còn lại hoặc chọn thu hồi toàn bộ. |
| Hậu điều kiện thành công | Các yêu cầu mới và các lượt đang dùng tài nguyên chịu kiểm tra theo quyền còn hiệu lực. |

**Luồng chính**

1. API kiểm quyền người thao tác. `PUT` thay tập quyền bằng tập còn lại, `DELETE` xóa toàn bộ grant của người nhận trên tài nguyên.
2. Web báo worker đánh giá các lượt liên quan. Worker kiểm tra khi nhận việc, trước mỗi bước và trong lúc giữ phiên.

**Luồng thay thế và ngoại lệ**

Bước 2 · Khi mất quyền cần thiết, worker chặn bước, đóng phiên đang giữ, ghi lý do và phát sự kiện.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một run đang giữ profile, một run khác đang chờ cùng profile | Người giao mất quyền `run` | Run đang giữ đóng phiên. Run đang chờ bị chặn khi nhận việc. |

## 06 · Tạo agent, cài công cụ, chọn CLI/model

### UC-06A · Xác minh khả năng CLI

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Admin xác định tùy chọn CLI có thể cung cấp cho thành viên. |
| Tiền điều kiện | Adapter đã có trên máy Windows của dịch vụ. |
| Kích hoạt | Admin thử một phiên bản adapter. |
| Hậu điều kiện thành công | Khả năng đã xác minh được ghi theo phiên bản. |

**Luồng chính**

1. Admin thử từng adapter Antigravity, Codex, Claude trong phiên Windows của dịch vụ. Ghi version, khả năng tự động hóa, chọn model, nhận tiến độ, hủy, truyền cấu hình và kết quả cô lập tiến trình. UI chỉ bật CLI/tùy chọn đã xác minh. Chạy bằng tài khoản CLI dùng chung, tool thành viên chạy trong tài khoản/vùng hạn quyền và chỉ được gửi yêu cầu hành động đến worker.

**Luồng thay thế và ngoại lệ**

Bước 1 · Tùy chọn chưa xác minh không được bật trên giao diện.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một adapter chưa xác minh khả năng hủy | Thành viên xem thao tác trên lượt chạy | UI không bật nút hủy cho adapter đó. |

### UC-06B · Tạo agent

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên tạo agent với cấu hình chạy mặc định. |
| Tiền điều kiện | Có CLI và tùy chọn đã xác minh. |
| Kích hoạt | Thành viên bấm **Tạo agent**. |
| Hậu điều kiện thành công | Agent có revision ban đầu và thư mục riêng theo user/agent. |

**Luồng chính**

1. Thành viên bấm **Tạo agent**, đặt tên, chọn CLI, model và mức suy luận. Web tra cli_capabilities của bản CLI đã thử trên Windows rồi kiểm tra tùy chọn được hỗ trợ.
2. Web cấp agent ID, tạo vùng riêng theo user/agent và ACL. Lưu agents cùng agent_revisions gồm model, mức suy luận và manifest. Nếu cấp thư mục thất bại, trả lỗi trước khi cho phép chạy agent.

**Luồng thay thế và ngoại lệ**

Bước 2 · Nếu không cấp được thư mục, báo lỗi và chặn chạy agent.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Thư mục và ACL được cấp thành công | Thành viên tạo agent với model được hỗ trợ | Agent lưu đúng model, mức suy luận và manifest trong revision đầu. |

### UC-06C · Cập nhật công cụ và mặc định của agent

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ agent quản lý cấu hình cho các lượt chạy sau. |
| Tiền điều kiện | Agent đã tồn tại. |
| Kích hoạt | Chủ agent lưu thay đổi công cụ hoặc mặc định. |
| Hậu điều kiện thành công | Revision mới được lưu, các run cũ vẫn truy được revision đã dùng. |

**Luồng chính**

1. Thành viên thêm skill, chương trình, tool, khai báo MCP hoặc sửa mặc định. Web kiểm chủ sở hữu, lưu revision mới và tham chiếu bí mật. Mỗi lượt chụp revision và dùng workspace riêng, nhờ đó xem lại được đúng cấu hình đã dùng.
2. Người chạy ghi đè model nếu adapter hỗ trợ. Worker xác nhận cấu hình thực tế và lưu vào runs. Lần mở lại agent vẫn lấy mặc định từ revision.

**Luồng thay thế và ngoại lệ**

Bước 2 · Model ghi đè chỉ áp dụng cho lượt chạy khi adapter hỗ trợ.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một run đã chụp revision cũ | Chủ agent thay model mặc định | Run cũ vẫn trỏ về revision đã chụp. Mở lại agent hiển thị mặc định mới. |

## 07 · Upload, lập chỉ mục và truy vấn kiến thức

### UC-07A · Tải và lập chỉ mục nguồn kiến thức

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ agent bổ sung nguồn để tra cứu. |
| Tiền điều kiện | Agent đã tồn tại. |
| Kích hoạt | Chủ agent chọn tệp hoặc thư mục và bấm **Tải lên**. |
| Hậu điều kiện thành công | Mỗi tệp có ID, trạng thái riêng và chỉ được đánh dấu `ready` khi chỉ mục đã lưu. |

**Luồng chính**

1. Chủ agent chọn tệp văn bản, ảnh hoặc cả thư mục rồi bấm **Tải lên**. Web xác thực agent và chuyển tệp cho worker. Worker chuẩn hóa đường dẫn tương đối, chặn thoát vùng agent, lưu bản nguồn, tính hash phiên bản và ghi một knowledge_sources pending cho mỗi tệp.
2. Web trả danh sách tệp và trạng thái. Worker nhận việc, đổi thành indexing, giao nguồn và đúng thư mục index cho Python/RAG-Anything trên Windows.
3. Tiến trình cục bộ trích văn bản, OCR chữ trên ảnh, tạo mô tả thị giác, embedding và lập chỉ mục. Đánh dấu ready sau khi lưu chỉ mục thành công. Tệp lỗi có lý do riêng. Thiếu model cục bộ thì ghi unavailable và giữ nguồn cho lần xử lý lại.

**Luồng thay thế và ngoại lệ**

Bước 1 · Chặn đường dẫn thoát vùng agent. Bước 3 · Tệp lỗi có lý do riêng, thiếu model cục bộ thì giữ nguồn ở `unavailable`.

Ca Messenger đã duyệt được tạo nguồn pending từ UC-10I và đi vào cùng bước lập chỉ mục. Revision ca, agent, trạng thái nguồn và đáp án mẫu đã duyệt xác định nội dung được phép truy vấn.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai tệp được tải cùng đợt | Một tệp lập chỉ mục thành công, tệp kia lỗi | Tệp thành công ở `ready`. Tệp lỗi có trạng thái và lý do riêng. |

### UC-07B · Truy vấn kiến thức của agent

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên hoặc agent tra cứu nguồn thuộc đúng agent. |
| Tiền điều kiện | Có nguồn đã lập chỉ mục trong phạm vi được phép. |
| Kích hoạt | Thành viên tìm kiếm hoặc run yêu cầu tra cứu. |
| Hậu điều kiện thành công | Kết quả có đoạn khớp và nguồn. Run có bằng chứng về phiên bản đã dùng. |

**Luồng chính**

1. Worker xác định agent từ phiên hoặc run, truy vấn chỉ mục cục bộ của agent đó và lấy đoạn phù hợp cùng nguồn. Trước khi chuyển dữ liệu RAG cho model CLI, worker xác nhận model suy luận tại máy.
2. UI trả đoạn khớp và tệp gốc sau khi kiểm quyền. Với một run, worker lưu ID tệp, hash phiên bản và tham chiếu đoạn đã dùng vào bằng chứng.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu chưa xác minh model CLI suy luận tại máy, báo bước chưa khả dụng trước khi chuyển dữ liệu RAG cho model.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Chỉ agent A có ảnh bao bì đỏ mang mã thử | Tìm theo mã và theo mô tả màu trong agent A, rồi lặp lại trong agent B | Kết quả của A dẫn đến ảnh nguồn. Cả hai truy vấn trong B đều không trả nguồn của A. |

## 08 · Soạn workflow và chạy thủ công

### UC-08A · Tạo workflow

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên muốn lưu cấu hình để có thể chạy lại cùng một công việc. |
| Tiền điều kiện | Thành viên đã đăng nhập. |
| Kích hoạt | Thành viên mở **Workflows → Tạo**. |
| Hậu điều kiện thành công | Workflow đã có ID, cấu hình kích hoạt và chính sách duyệt đã được lưu. |

**Luồng chính**

1. Giao diện hiển thị các lựa chọn theo quyền hiện hành, khả năng của CLI và khả năng của Page. Thành viên chọn agent, nhập prompt, chọn hành động và Page đích. Nếu có bước dùng trình duyệt, thành viên chọn thêm profile.
2. Thành viên chọn cách kích hoạt (thủ công, theo lịch hoặc theo sự kiện) và chính sách thực hiện. Với từng nhánh cần duyệt, thành viên chỉ định người có quyền `approve` trên tài nguyên liên quan.
3. Thành viên bấm **Lưu**. Giao diện gửi `POST /api/v1/workflows`. API kiểm tra quyền và tính hợp lệ của toàn bộ cấu hình tại thời điểm lưu.
4. API lưu hành động vào `workflows.action` cùng cấu hình kích hoạt tương ứng và trả `201 Created` kèm ID workflow. Với lịch và sự kiện, người đứng tên workflow là người khởi tạo lượt chạy. Hệ thống kiểm tra quyền của người này tại thời điểm thực hiện (UC 09–10).

**Ngoại lệ tại bước 3.** Nếu thành viên thiếu quyền trên tài nguyên đã chọn, API trả `403`. Nếu tổ hợp cấu hình không hợp lệ, API trả `422`. Trong cả hai trường hợp, giao diện chỉ rõ lựa chọn cần sửa và hệ thống không tạo workflow.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Thành viên đã chọn kích hoạt thủ công và một nhánh cần duyệt có người duyệt hợp lệ | Thành viên lưu cấu hình | API trả ID workflow. Cấu hình đã lưu giữ đúng nhánh và người duyệt. Chưa có run cho workflow này. |
| Thành viên đã chọn Page rồi bị thu hồi quyền chạy trên Page đó | Thành viên bấm **Lưu** | API trả `403`, giao diện chỉ ra Page cần sửa và không có workflow mới. |

### UC-08B · Chạy workflow thủ công

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên muốn chạy một workflow đã lưu và theo dõi lượt chạy bằng run ID. |
| Tiền điều kiện | Thành viên đã đăng nhập và workflow đã tồn tại. |
| Kích hoạt | Thành viên bấm **Chạy**, có thể chọn model ghi đè nếu CLI hỗ trợ. |
| Hậu điều kiện thành công | Run được tạo với trạng thái ban đầu `queued` và bản chụp cấu hình bất biến. Worker nhận việc theo UC 11. |

**Luồng chính**

1. Giao diện tạo một UUID cho lần bấm, gửi `POST /api/v1/runs` với ID workflow, model ghi đè nếu có và header `Idempotency-Key`. Khi gửi lại cùng yêu cầu do mất phản hồi, giao diện dùng lại UUID này.
2. API kiểm tra phiên, quyền của người chạy trên các tài nguyên, phiên bản cấu hình agent, model và chính sách duyệt.
3. Với khóa mới của người chạy, API ghi run ở trạng thái `queued` cùng bản chụp cấu hình trong một giao dịch.
4. Sau khi giao dịch hoàn tất, API trả `201 Created`, run ID và `Location` trỏ tới `/api/v1/runs/{id}`. Giao diện mở trang `/runs/{id}`. Thành viên có thể tải lại trang để xem tiến độ và kết quả khi worker xử lý.

**Luồng thay thế và ngoại lệ**

| Bước | Điều kiện | Kết quả |
| --- | --- | --- |
| 2 | Quyền chạy trên tài nguyên đã bị thu hồi | API trả `403`. Giao diện hiển thị lý do và hệ thống không tạo run. |
| 3 | Cùng người chạy gửi lại cùng khóa và cùng nội dung, quyền vẫn hợp lệ | API trả `200 OK` với run ID đã tạo. |
| 3 | Cùng người chạy dùng lại khóa với nội dung khác | API trả `409 Conflict` với mã `idempotency_conflict`. Run cũ giữ nguyên. |

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Worker đã dùng hết slot | Thành viên chạy workflow hợp lệ với khóa mới | API trả `201`. Trang chi tiết hiển thị lượt đang xếp hàng và vẫn mở được sau khi tải lại. |
| Hai yêu cầu hợp lệ có cùng người chạy, khóa và nội dung | API nhận đồng thời cả hai | Chỉ một run được tạo. Hai phản hồi trỏ tới cùng run ID, một phản hồi `201` và một phản hồi `200`. |
| Run đã tạo nhưng giao diện mất phản hồi | Giao diện gửi lại cùng khóa với một model khác hợp lệ | API trả `409`. Bản chụp cấu hình ban đầu giữ nguyên và không có run thứ hai. |

[Hợp đồng REST cho workflow và run](rest-api.md)

## 09 · Tạo lịch, đổi lịch và kích hoạt đúng một lượt

### UC-09A · Lập và điều chỉnh lịch

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên quản lý các lần kích hoạt trong tương lai. |
| Tiền điều kiện | Workflow đã được lưu và thành viên có quyền quản lý lịch. |
| Kích hoạt | Thành viên tạo, sửa hoặc tạm dừng lịch. |
| Hậu điều kiện thành công | Lịch lưu trạng thái bật và mốc kế tiếp theo UTC. Các run đã tạo giữ nguyên snapshot. |

**Luồng chính**

1. Thành viên chọn biểu thức lịch, múi giờ, bật lịch. Web kiểm quyền workflow và biểu thức, hiển thị thời điểm chạy tới theo múi giờ chọn, ghi schedules.next_due_at theo UTC.
2. Bấm **Sửa/Tạm dừng** khóa dòng lịch rồi cập nhật biểu thức, múi giờ, mốc tới hoặc enabled. Các lượt đã tạo giữ snapshot để có thể tra lại quyết định lúc kích hoạt.

**Luồng thay thế và ngoại lệ**

Bước 1 · Biểu thức không hợp lệ bị từ chối. Bước 2 · Khi sửa hoặc tạm dừng, khóa cùng dòng mà scheduler dùng để nhận lịch.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một lịch đã sinh run | Thành viên đổi múi giờ hoặc tạm dừng lịch | Run cũ giữ thời điểm và snapshot ban đầu. Scheduler đọc cấu hình mới khi xét mốc tiếp theo. |

### UC-09B · Tạo lượt chạy đến hạn

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Scheduler tạo một run cho mỗi mốc đến hạn của lịch đang bật. |
| Tiền điều kiện | Workflow và lịch còn hiệu lực. |
| Kích hoạt | Scheduler phát hiện mốc đến hạn. |
| Hậu điều kiện thành công | Run ở `queued`, có `schedule_id`, `scheduled_for` và mốc kế tiếp đã được cập nhật. |

**Luồng chính**

1. Đến hạn, scheduler khóa dòng lịch trong giao dịch, đọc lại trạng thái lịch/workflow, tạo run với snapshot, schedule_id và scheduled_for. Tính mốc kế tiếp và cập nhật cùng giao dịch. UNIQUE theo lịch/mốc chặn hai scheduler hoặc lần khởi động lại tạo trùng.
2. Sau commit, lịch sử hiển thị lượt đã xếp hàng. Nếu worker bận, run giữ thời điểm dự kiến và chờ slot.

**Luồng thay thế và ngoại lệ**

Bước 1 · Khi khóa được dòng, scheduler đọc lại trạng thái. Lịch đã tạm dừng không sinh run mới.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai scheduler cùng phát hiện một lịch đến hạn | Cả hai xử lý cùng mốc | Chỉ một run tồn tại cho cặp lịch và mốc đó. |

**Cần chốt.** Khi server ngừng qua nhiều mốc, phương án đề xuất là chạy bù lần lượt theo cùng khóa duy nhất.

## 10 · Webhook bình luận, tin nhắn và trạng thái Messenger

### UC-10A · Xác minh callback của Page

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Admin kết nối Page để nhận sự kiện. |
| Tiền điều kiện | Có App, Page đích và callback HTTPS. |
| Kích hoạt | Admin cấu hình callback và thực hiện xác minh. |
| Hậu điều kiện thành công | Chủ đề đã thử thành công trên đúng Page và App đủ điều kiện bật trigger. |

**Luồng chính**

1. Admin cấu hình callback HTTPS trên domain hiện có. Web kiểm token xác thực callback, trả challenge phù hợp. Kiểm tra DNS, TLS và sự kiện thử từ App cho đúng Page trước khi bật trigger.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu DNS, TLS, token xác thực hoặc sự kiện thử chưa đạt, chủ đề chưa đủ điều kiện bật.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Callback đã trả challenge nhưng chưa nhận sự kiện thử đúng Page | Admin kiểm tra trigger | Chủ đề vẫn hiển thị chưa xác minh. |

### UC-10B · Tạo run từ bình luận hoặc tin nhắn

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Meta gửi sự kiện, web tiếp nhận và worker kích hoạt các workflow phù hợp. |
| Tiền điều kiện | Đã cấu hình webhook và ánh xạ Page. |
| Kích hoạt | Meta gửi batch đến `POST /webhooks/meta`. |
| Hậu điều kiện thành công | Mỗi workflow theo dõi có một run cho sự kiện nguồn. Tuyến trả lời Messenger gom tin theo UC-10E. |

**Luồng chính**

1. Người dùng Facebook bình luận hoặc gửi tin. Meta gửi callback. Web kiểm chữ ký trên body gốc, ánh xạ Page ID, tách từng sự kiện trong batch, rút khóa ổn định từ ID nguồn và loại sự kiện, lưu payload cần thiết sau lọc. Chỉ xác nhận nhận thành công khi đã lưu bền vững.
2. Callback sai chữ ký bị từ chối. UNIQUE theo Page/event_key nhận diện bản gửi lại. Tin đi của Page không kích hoạt lượt trả lời. Worker đối chiếu với lệnh gửi đã ghi để cập nhật lịch sử và phát hiện tin nhân viên theo UC-10G.
3. Worker khóa sự kiện pending, tìm workflow đang bật đúng Page và loại sự kiện đã xác minh. Trong cùng giao dịch, ghi run theo dõi theo khóa workflow/sự kiện, ghi tin và xếp việc trả lời theo UC-10E rồi đánh dấu processed. Tin đi và delivery/read chỉ cập nhật lịch sử, tác giả hoặc bằng chứng. UI lịch sử dẫn từ run về nguồn.

**Luồng thay thế và ngoại lệ**

Bước 1 · Chữ ký sai bị từ chối trước khi kích hoạt. Bước 2 · Bản gửi lại được nhận diện theo Page và khóa sự kiện.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai workflow theo dõi đang bật cùng nhận một chủ đề | Meta gửi hai lần cùng một sự kiện hợp lệ | Mỗi workflow có đúng một run, cả hai run truy được về cùng sự kiện. |

### UC-10C · Cập nhật trạng thái giao hoặc đọc tin

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Meta báo tiến độ của tin Messenger đã gửi. |
| Tiền điều kiện | Webhook tiếp nhận được callback trạng thái. |
| Kích hoạt | Web nhận sự kiện `delivery` hoặc `read`. |
| Hậu điều kiện thành công | Bằng chứng Messenger được cập nhật khi xác định được tin tương ứng. |

**Luồng chính**

1. Web kiểm chữ ký trên body gốc và lưu sự kiện theo quy tắc tiếp nhận của UC-10B.
2. Callback delivery/read được đối chiếu với bằng chứng Messenger qua định danh hoặc watermark hội thoại do Meta cung cấp. Chỉ cập nhật trạng thái khi khớp đủ dữ liệu. Thiếu dữ liệu giữ sự kiện để đối soát.

**Luồng thay thế và ngoại lệ**

Bước 2 · Nếu định danh hoặc watermark chưa đủ để đối chiếu, giữ sự kiện để xử lý sau.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một callback đã lưu chưa khớp được với bằng chứng của tin | Worker đối chiếu callback | Trạng thái hiện tại của tin giữ nguyên và sự kiện còn để đối soát. |

### UC-10D · Chọn agent trả lời tự động cho Page

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ Page chỉ định agent phụ trách Messenger. |
| Tiền điều kiện | Page đã xác minh chủ đề tin nhắn theo UC-10A. Chủ Page có agent để chọn. |
| Kích hoạt | Chủ Page lưu cấu hình trả lời tự động. |
| Hậu điều kiện thành công | Page đang bật có đúng một agent và một workflow được phép gửi trả lời tự động. |

**Luồng chính**

1. Web hiển thị Page và các agent của chủ Page. Chủ Page chọn một agent và workflow trả lời. Mỗi agent Messenger chỉ phục vụ một Page. Khi lưu, server kiểm và ràng buộc việc gán agent với Page trong cùng giao dịch, kể cả khi hai Page chọn agent đồng thời. Mỗi lượt vẫn lấy Page, hội thoại và nguồn áp dụng theo UC-10E.
2. Server kiểm người thao tác theo `pages.owner_id`, kiểm agent và workflow thuộc cấu hình đã chọn rồi lưu tuyến trả lời của Page. Tăng phiên bản tuyến khi đổi và chặn bản nháp thuộc phiên bản cũ. Giữ liên kết Page gốc của agent đã dùng để ca học không đi sang Page khác. Chủ Page đặt khoảng chờ (giây dương hoặc tắt hẹn giờ), chọn bot/nhóm Zalo riêng và gửi báo thử để đối chiếu đúng nhóm.
3. Các workflow theo dõi vẫn nhận sự kiện theo UC-10B. Worker chỉ cấp quyền gửi tự động cho workflow trả lời đã chọn.

**Luồng thay thế và ngoại lệ**

Bước 2 · Từ chối yêu cầu đổi cấu hình từ tài khoản chỉ có quyền configure hoặc thành viên nhóm Zalo không sở hữu Page.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai workflow nhận cùng tin nhắn | Worker thực hiện hai run | Chỉ workflow trả lời đã chọn được cấp quyền gửi. |
| Agent đã phục vụ Page A | Chủ Page B chọn cùng agent | Server từ chối. Page B cần agent riêng. |
| Có bản nháp chưa gửi của agent A | Chủ Page chuyển sang agent B | Bản nháp của A mất quyền gửi. |

### UC-10E · Xếp hàng và trả lời đúng hội thoại

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker trả lời khách bằng kiến thức của agent phụ trách Page. |
| Tiền điều kiện | Webhook đã lưu bền vững theo UC-10B. |
| Kích hoạt | Worker xử lý sự kiện tin nhắn đến. |
| Hậu điều kiện thành công | Tin được ghi đúng hội thoại. Lượt trả lời truy được về các tin đầu vào, agent, phiên bản cấu hình và nguồn RAG. |

**Luồng chính**

1. Từ sự kiện đã xác thực, worker xác định hội thoại theo (Page ID, PSID của khách trên Page). Trong cùng giao dịch, ghi tin vào lịch sử theo khóa sự kiện và xếp việc nếu hội thoại đang bật.
2. Worker khóa hàng hội thoại. Khi chưa có lượt đang giữ, tạo run từ sự kiện đầu, gán active_run_id và liên kết các tin đủ điều kiện với run. Tin tới trước bước sending được ghép vào cùng run. Ngay trước khi ghi sending, so lại các tin đã dùng soạn nháp dưới khóa và soạn lại nếu có tin mới. Tin tới sau mốc sending chờ lượt kế tiếp. Khi kết thúc, dưới cùng khóa, trả lượt cũ và xếp một lượt kế cho các tin còn chờ nếu hội thoại vẫn bật. Nếu kết quả gửi chưa rõ, giữ lượt ở reconcile để đối soát.
3. Từ cấu hình phía server, lấy agent và revision theo UC-10D. Chỉ nạp lịch sử của hội thoại đang xử lý và nguồn RAG sẵn sàng của agent áp dụng cho Page đó. Ghi lại đoạn nguồn và phiên bản dùng cho câu trả lời.
4. Ngay trước khi gửi, kiểm lại tuyến, phiên bản trạng thái, mốc tin mới nhất và mọi tin đi còn chưa rõ tác giả dưới khóa hội thoại. Lấy token của Page và PSID từ hội thoại, kiểm điều kiện gửi theo UC-13D rồi lưu kết quả.

**Luồng thay thế và ngoại lệ**

Bước 1 · Webhook trùng không tạo thêm tin hay việc trả lời. Hội thoại đã dừng chỉ ghi nhận tin đến. Bước 3 · Khi thiếu căn cứ cho thông tin nghiệp vụ, agent xử lý theo hướng dẫn RAG hoặc skill đã thiết lập và chỉ đưa ra thông tin có nguồn hỗ trợ. Bước 4 · Kết quả gửi chưa rõ thì đối soát trước khi thử lại.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai Page có chính sách giá khác nhau | Khách hỏi giá trên Page A | Worker dùng nguồn áp dụng cho A, gửi bằng token A tới PSID trên A và lưu nguồn đã dùng. |
| Worker đang soạn cho khách | Khách bổ sung một tin và webhook chuyển trùng tin đó | Lịch sử ghi tin bổ sung một lần. Lượt gửi bao quát cả hai tin. |
| Hai worker nhận hai tin của cùng khách và một webhook phát lại trước bước sending | Worker đồng thời xử lý | Có hai tin vào, một run được quyền gửi và một lệnh gửi bao quát cả hai. Sau restart các tin vẫn truy được về cùng run. |

### UC-10F · Theo dõi tiến độ và lịch sử khách hàng

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người có quyền xem Page theo dõi khách đang chờ và tra lại câu trả lời. |
| Tiền điều kiện | Page có hội thoại Messenger đã ghi nhận. |
| Kích hoạt | Người dùng mở hộp thư của Page rồi chọn khách. |
| Hậu điều kiện thành công | Người xem biết tin nào còn chờ, ai đã trả lời và kết quả gửi đến đâu. |

**Luồng chính**

1. Web kiểm quyền xem Page, liệt kê khách, tin cuối, số tin chờ và trạng thái hội thoại.
2. Mở hội thoại theo Page và khách. Dòng thời gian hiển thị tin đến, tin đi, tác giả khi xác định được và các lần tắt/bật kèm lý do, người hoặc quy tắc thực hiện.
3. Mở một câu trả lời để xem tin đầu vào, nguồn RAG và tiến độ của lượt xử lý từ xếp hàng, soạn đến gửi. Sau khi Meta tiếp nhận, web bổ sung trạng thái giao hoặc đọc theo UC-10C.

**Luồng thay thế và ngoại lệ**

Bước 3 · Khi chưa ghép được callback giao/đọc với tin, hiển thị trạng thái gần nhất có bằng chứng.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai khách cùng nhắn một Page | Mở lịch sử của khách thứ nhất | Chỉ thấy tin, lượt trả lời và mốc bàn giao của khách đó. |
| Meta đã trả message ID | Chưa có callback giao/đọc khớp | Tin hiển thị ở trạng thái Meta đã tiếp nhận. |

### UC-10G · Dừng bot và báo bàn giao trên web, Zalo

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ Page hoặc worker chuyển một hội thoại cho người trực. |
| Tiền điều kiện | Hội thoại đang bật tự động hoặc chủ Page muốn chuyển hội thoại đang hẹn bật lại sang dừng thủ công. |
| Kích hoạt | Chủ Page tắt cho khách, hệ thống xác định nhân viên trực tiếp gửi tin qua AutoMarketing hoặc Meta Business Suite, hoặc agent yêu cầu bàn giao theo hướng dẫn nghiệp vụ người dùng thiết lập bằng RAG hoặc skill. |
| Hậu điều kiện thành công | Bot dừng cho đúng khách, web ghi nhận bàn giao và yêu cầu báo nhóm Zalo được lưu bền vững. |

**Luồng chính**

1. Khi chủ Page bấm tắt, server kiểm `pages.owner_id`. Khi gửi qua AutoMarketing, server kiểm người gửi là chủ Page hoặc người được cấp quyền trả lời trên Page đó, rồi ghi tác giả và dừng bot trong cùng bước nhận lệnh gửi. Với Meta Business Suite, dừng ngay khi nhận diện được tin do nhân viên gửi. Đối chiếu message ID và lệnh gửi đã ghi. Khi chưa phân biệt được nhân viên với echo của bot, lưu tác giả unknown, giữ việc gửi tự động để đối soát. Khi xác định được nhân viên thì bàn giao. Khi khớp echo bot, cập nhật tin đã gửi rồi xét lại việc đang chờ. Khóa đúng hội thoại và kiểm phiên bản.
2. Trong cùng giao dịch, ghi trạng thái dừng và phiên bản mới, lý do, người hoặc quy tắc kích hoạt, thông báo web và yêu cầu gửi Zalo. Bản nháp chưa được quyền gửi mất hiệu lực. Việc bàn giao diễn ra im lặng phía khách.
3. Worker lấy bot Zalo riêng theo Page của hội thoại và gửi báo cáo vào nhóm Zalo riêng của Page đó. Báo cáo nêu nhu cầu của khách và vấn đề khách đang gặp dựa trên hội thoại. Nếu khách chưa nêu rõ, ghi “chưa rõ”. Các trường bổ sung chờ xác nhận. Outbox chụp tham chiếu bot và nhóm của đợt bàn giao để lần thử lại vẫn tới đúng đích. Web hiển thị thông báo dẫn tới đúng hội thoại sau khi đăng nhập và kiểm quyền. Mỗi đợt bàn giao có một thông báo logic cho mỗi kênh.
4. Web tiếp tục ghi nhận tin đến. Lệnh Messenger đã phát đi trước khi dừng được theo dõi đến khi có kết quả.

**Luồng thay thế và ngoại lệ**

Bước 1 · Từ chối yêu cầu tắt thủ công từ người không sở hữu Page, lệnh gửi từ tài khoản thiếu quyền trả lời hoặc thao tác dựa trên phiên bản cũ. Bước 3 · Nếu Zalo lỗi, ghi trạng thái và thử lại cùng yêu cầu. Hội thoại vẫn dừng và thông báo web vẫn hiển thị.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Bot đang soạn cho Lan trên Page A | Chủ Page tắt cho Lan trước khi lượt soạn được quyền gửi | Bản nháp bị chặn. Khách khác trên A vẫn được phục vụ. |
| Đợt bàn giao đã ghi nhưng Zalo tạm lỗi | Khách nhắn thêm | Web hiện thông báo và tin mới. Worker thử lại yêu cầu Zalo của đợt đó, bot Messenger vẫn dừng. |
| Chủ Page chủ động bấm tắt trong lúc đang hẹn bật lại | Server ghi lý do dừng thủ công | Hủy hạn hiện tại. Chỉ chủ Page được bật lại hội thoại này. |
| Hai Page có agent riêng | Hệ thống nhận diện tin nhân viên trên Page A qua một trong hai kênh | Chỉ hội thoại tương ứng trên A dừng. Bot Zalo của A báo nhóm, callback trùng không mở đợt bàn giao mới. |
| Worker nhận bản sao tin do bot Messenger gửi | Đối chiếu khớp lệnh gửi | Lịch sử cập nhật, không kích hoạt bàn giao hoặc trả lời chính mình. |

### UC-10H · Bật lại trả lời tự động cho một khách

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ Page cho bot tiếp tục phục vụ khách đã bàn giao. |
| Tiền điều kiện | Hội thoại đang dừng và Page có tuyến trả lời hợp lệ. |
| Kích hoạt | Chủ Page bấm bật lại cho khách hoặc đến hạn bật lại theo khoảng thời gian đã thiết lập cho Page. |
| Hậu điều kiện thành công | Đúng hội thoại được bật lại và có mốc lịch sử cho thao tác. |

**Luồng chính**

1. Khi bật thủ công, server xác định Page từ hội thoại và kiểm người thao tác là chủ hiện tại. Khi bật theo thời gian, worker kiểm cấu hình của đúng Page và hạn của đợt dừng hiện tại. Với đợt dừng có hẹn giờ, mỗi tin mới của khách hoặc tin nhân viên trực tiếp gửi qua AutoMarketing hay Meta Business Suite trong lúc dừng đặt lại hạn bằng thời điểm tin mới nhất cộng khoảng chờ của Page. Webhook trùng không gia hạn. Khi chủ Page chủ động bấm tắt, hủy hẹn giờ và chỉ cho bật lại thủ công, kể cả khi khách hoặc nhân viên nhắn thêm. Khóa hội thoại và kiểm phiên bản để bỏ qua tác vụ hẹn giờ cũ.
2. Scheduler quét hội thoại handoff đến hạn cả sau restart. Dưới khóa, xử lý sự kiện đã nhận còn chờ của hội thoại, so lại mode, phiên bản và hạn. Giữ mốc hoạt động lớn nhất theo giờ xảy ra để callback muộn không rút ngắn hạn. Tin có thời điểm trước mốc bật thực tế chỉ cập nhật lịch sử. Khi thiếu thứ tự tin cậy, giữ để đối soát. Ghi trạng thái bật, phiên bản mới, người thao tác hoặc lịch tự động và thời điểm bật lại. Bản nháp cũ tiếp tục mất hiệu lực.
3. Nếu Page không đặt thời gian bật lại, hội thoại tiếp tục dừng đến khi chủ Page bật thủ công. Sau khi bật lại bằng một trong hai cách, worker đợi tin mới tiếp theo của khách. Tin trong thời gian dừng chỉ nằm trong lịch sử.

**Luồng thay thế và ngoại lệ**

Bước 1 · Từ chối tài khoản chỉ có quyền configure. Nếu trạng thái đã thay đổi từ lúc mở tab, yêu cầu tải lại hội thoại.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Lan và Minh đều đã dừng trên cùng Page | Chủ Page bật lại cho Lan | Chỉ Lan được bật lại. Bản nháp cũ của Lan không được gửi. |
| Người có grant configure mở được hộp thư | Gọi trực tiếp API bật lại | Server từ chối và hội thoại vẫn dừng. |
| Khoảng chờ 2 giờ, đợt dừng có hạn 11:00 | Khách nhắn lúc 10:30 rồi nhân viên trả lời lúc 11:15 | Hạn lần lượt chuyển thành 12:30 và 13:15. Cả hai tác vụ cũ lúc 11:00 và 12:30 đều không bật bot. |
| Có tin đến trong thời gian dừng | Đến hạn mới nhất của hội thoại | Bot không chủ động gửi. Khi khách nhắn tiếp, tin mới đủ điều kiện xếp hàng. |
| Sau restart đã qua hạn cũ nhưng còn callback nhân viên đang chờ | Callback làm dời hạn về sau | Hội thoại tiếp tục dừng tới hạn mới. Replay callback cũ không rút ngắn hạn. |

### UC-10I · Đánh giá câu trả lời và lưu ca vào RAG

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người dùng đánh giá câu trả lời để agent có thể tra cứu kinh nghiệm từ các ca đã xử lý. |
| Tiền điều kiện | Có câu trả lời của agent trong lịch sử hội thoại, truy được về Page, tin đầu vào và nguồn đã dùng. |
| Kích hoạt | Người dùng chọn câu trả lời và gửi đánh giá. |
| Hậu điều kiện thành công | Đánh giá gắn đúng câu trả lời và người đánh giá. Ca đủ điều kiện theo chính sách được duyệt có thể tra cứu trong phạm vi RAG được phép. |

**Luồng chính**

1. Từ lịch sử UC-10F, chủ Page hoặc người có quyền đánh giá trên Page xem câu trả lời, chấm từ 1 đến 10 điểm và viết nhận xét. Server kiểm quyền và khoảng điểm khi lưu.
2. Lưu toàn bộ ca gồm hội thoại, thông tin khách, câu trả lời gốc, nguồn, Page, agent, phiên bản, điểm, nhận xét và tác giả. Với câu đúng, ghi nhận đánh giá tốt. Với câu sai, người dùng nhập bản sửa và liên kết tin nhân viên thực tế đã gửi từ lịch sử. Giữ nguyên cả ba nội dung để chủ Page đối chiếu.
3. Chỉ chủ Page của ca được duyệt nội dung dùng làm mẫu. Server kiểm `pages.owner_id` và ghi người duyệt, thời điểm, phiên bản nội dung. Khi chủ Page duyệt, worker lập chỉ mục ca đã duyệt một lần theo phiên bản vào RAG của đúng agent trên Page đó (dùng chung bước lập chỉ mục cục bộ của UC-07A). Với câu đúng, chủ Page duyệt câu gốc. Với câu sai, chủ Page chọn bản sửa hoặc tin nhân viên thực gửi làm đáp án. Giữ toàn bộ ca trong lịch sử; chỉ lập chỉ mục ngữ cảnh và đáp án được duyệt. Yêu cầu gửi lại cho cùng ca và phiên bản dùng lại kết quả đã có. Chỉ agent của Page này được tra ca theo UC-07B và UC-10E, lưu nguồn đã dùng để người đánh giá kiểm lại.

**Luồng thay thế và ngoại lệ**

Bước 2 · Nếu nhân viên chưa gửi câu trả lời thực tế, giữ ca ở trạng thái chờ bổ sung. Bước 3 · Từ chối yêu cầu duyệt từ tài khoản chỉ có quyền đánh giá. Ca chưa duyệt chưa được đưa vào chỉ mục. Bước 3 · Lập chỉ mục lỗi thì ghi lỗi theo nguồn, giữ đánh giá và chỉ cho tra ca sau khi lập chỉ mục thành công.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Hai câu trả lời trong cùng hội thoại | Người dùng đánh giá câu thứ hai | Đánh giá truy về đúng câu thứ hai, người đánh giá và phiên bản agent. |
| Người có quyền đánh giá sửa câu sai | Chủ Page mở ca trước khi duyệt | Thấy toàn bộ hội thoại, câu gốc, bản sửa, tin thực tế, điểm và nhận xét. Ca chưa xuất hiện trong truy vấn RAG. |
| Ca trên Page A được duyệt, yêu cầu lập chỉ mục được gửi hai lần | Agent A và agent B trên Page khác tra cứu | Agent A có một bản cho phiên bản ca đã duyệt. Agent B không truy xuất được ca đó. |
| Ca đã được phép dùng và lập chỉ mục thành công | Lượt sau dùng ca làm nguồn | Lịch sử lượt mới dẫn được về ca đã học. |

**Cần chốt.** Thang 1–10 đã xác định. Cách mở trường sửa câu sai (đánh dấu thủ công hay theo ngưỡng điểm) còn mở.

### UC-10J · Test câu trả lời của agent trên một Page

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người dùng có quyền chạy test kiểm tra agent sẽ trả lời hoặc bàn giao thế nào với cấu hình của Page. |
| Tiền điều kiện | Page đã chọn agent. Có câu hỏi hoặc đoạn hội thoại mẫu làm đầu vào. |
| Kích hoạt | Người dùng chọn Page, nhập nội dung và bấm **Test câu trả lời**. |
| Hậu điều kiện thành công | Web hiển thị kết quả thử, agent, revision, nguồn RAG và skill đã dùng để người dùng kiểm tra. |

**Luồng chính**

1. Server kiểm quyền test được cấp trên Page đã chọn rồi hiển thị Page và agent đang phụ trách. Quyền đánh giá câu trả lời không tự cấp quyền test. Người dùng nhập câu hỏi và ngữ cảnh muốn thử.
2. Worker dùng cùng cơ chế chọn agent, RAG và skill như lượt thật của Page. Nếu agent chọn bàn giao, kết quả ghi quyết định và lý do. Toàn bộ tác động gửi Messenger, gửi Zalo, xếp hàng thật và thay đổi trạng thái hội thoại bị chặn trong lượt test.
3. Web hiển thị câu trả lời hoặc quyết định bàn giao cùng căn cứ. Người dùng có thể chạy lại cùng đầu vào sau khi cập nhật RAG hoặc skill để đối chiếu kết quả.

**Luồng thay thế và ngoại lệ**

Bước 2 · Nếu nguồn hoặc skill cần dùng chưa sẵn sàng, hiển thị nguyên nhân của lượt test. Kết quả test chỉ được dùng để kiểm tra, không tự tạo ca học đã duyệt.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Tài khoản chỉ được cấp quyền test trên Page A | Gọi trực tiếp chức năng test của Page B | Server từ chối trước khi chạy agent hoặc đọc RAG. |
| Hai Page có agent và nguồn riêng | Chạy cùng câu hỏi trên từng Page | Mỗi kết quả hiển thị đúng Page, revision và nguồn áp dụng cho Page đó. |
| Skill hướng dẫn bàn giao với đầu vào mẫu | Người dùng chạy test | Web hiện lý do bàn giao. Không có tin Messenger, thông báo Zalo hoặc thay đổi trong hộp thư thật. |

### UC-10K · Nhân viên gửi tin từ hộp thư AutoMarketing

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Chủ Page hoặc người có quyền reply gửi tin cho khách. |
| Tiền điều kiện | Người gửi đăng nhập và có quyền trên đúng Page. |
| Kích hoạt | Người dùng soạn tin trong hội thoại và bấm **Gửi**. |
| Hậu điều kiện thành công | Lịch sử ghi tác giả, tin đi và kết quả Meta. Bot dừng cho đúng khách. |

**Luồng chính**

1. Server kiểm quyền, hội thoại và điều kiện gửi rồi khóa hội thoại. Với khóa yêu cầu mới, ghi lệnh gửi của nhân viên và bàn giao theo UC-10G trong cùng giao dịch. Nếu đã dừng, giữ loại dừng và đợt báo hiện hành.
2. Worker kiểm lại quyền và điều kiện gửi, ghi sending, gửi tới PSID bằng token đúng Page rồi lưu message ID. Khi có echo hoặc callback, cập nhật cùng bản tin. Tin gửi được xác nhận làm mới mốc hoạt động của đợt dừng có hẹn giờ.
3. Web hiển thị trạng thái tin. Nếu Meta từ chối, đánh dấu failed và hiển thị lý do. Khi kết quả chưa rõ, chuyển reconcile theo UC-15B. Cả hai trường hợp giữ trạng thái tiếp quản đã ghi.

**Luồng thay thế và ngoại lệ**

Bước 1 · Lỗi kiểm quyền hoặc điều kiện trước khi nhận lệnh thì trả lỗi ngay. Gửi lại cùng khóa và nội dung trả lệnh cũ. Dùng lại khóa với nội dung khác trả xung đột.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Đã ghi lệnh và bàn giao | Meta từ chối gửi | Web hiện lỗi, bot vẫn dừng, người trực biết khách chưa nhận câu trả lời. |
| Mất phản hồi sau khi gửi | Web gửi lại khóa cũ rồi nhận echo khớp | Một bản tin, một đợt bàn giao và một kết quả gửi. |

## 11 · Nhận lượt, lập kế hoạch, phát tiến độ và hủy

### UC-11A · Nhận run và lập kế hoạch thực hiện

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker nhận việc trong giới hạn đồng thời và chuẩn bị các bước. |
| Tiền điều kiện | Có run `queued` đủ điều kiện. |
| Kích hoạt | Worker xét hàng đợi. |
| Hậu điều kiện thành công | Run nhận được slot, có kế hoạch và được kiểm tra quyền trước từng tác động. |

**Luồng chính**

1. Worker khóa hàng settings và lượt queued đủ điều kiện, kiểm số slot đang giữ rồi cấp worker_leases và chuyển run sang running trong cùng giao dịch. Khi giảm giới hạn, áp dụng cho lần nhận tiếp theo.
2. Worker lấy snapshot, xác nhận phiên bản/khả năng CLI, tạo workspace và khởi chạy CLI với model thực tế. Agent lập kế hoạch từ prompt và nguồn được phép. Worker ghi run_steps theo thứ tự cùng đích và tham số đã lọc.
3. Trước mỗi tool hoặc tác động, worker kiểm tra người giao, agent, tài nguyên, chính sách duyệt và revision nội dung. Bước cần profile lấy khóa độc quyền. Nếu profile bận, ghi waiting_resource, trả slot và xếp lại khi tài nguyên sẵn sàng.

**Luồng thay thế và ngoại lệ**

Bước 1 · Hết slot thì run tiếp tục chờ. Bước 3 · Profile bận thì chuyển `waiting_resource` và trả slot.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Còn đúng một slot | Hai worker đồng thời nhận việc | Chỉ một run được cấp slot. Số lease đang giữ không vượt giới hạn. |

### UC-11B · Theo dõi tiến độ và nối lại SSE

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người có quyền xem theo dõi run qua trình duyệt. |
| Tiền điều kiện | Run đã có ID. |
| Kích hoạt | Thành viên mở trang chi tiết hoặc trình duyệt nối lại SSE. |
| Hậu điều kiện thành công | UI dựng lại tiến độ từ snapshot và sự kiện đã commit theo đúng thứ tự. |

**Luồng chính**

1. Mỗi lần đổi trạng thái, khóa run, tăng last_seq, ghi run_events và cập nhật bước trong cùng giao dịch. Web phát SSE sau commit. CLI chỉ có stdout vẫn tạo mốc bắt đầu, yêu cầu công cụ, lỗi và kết thúc từ các sự kiện worker quan sát được.
2. Tab đọc trạng thái và `last_seq` của run rồi mở EventSource với `?after={last_seq}`. Khi trình duyệt tự nối lại, web ưu tiên `Last-Event-ID`, kiểm quyền xem và phát các sự kiện sau con trỏ theo thứ tự. Client bỏ seq đã hiện. Sau mất mạng có thể dựng lại tiến độ và bằng chứng.

**Luồng thay thế và ngoại lệ**

Bước 2 · Server kiểm lại quyền khi nối lại. Client bỏ các `seq` đã hiển thị.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Tab mở với `after=12`, đã nhận đến sự kiện 15 rồi mất mạng | Trình duyệt nối lại với `Last-Event-ID: 15` | Server phát từ sự kiện sau 15 theo thứ tự. Các bước đã hiện không bị lặp. |

### UC-11C · Hủy lượt chạy

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên có quyền hủy yêu cầu worker dừng run. |
| Tiền điều kiện | Run dùng adapter hỗ trợ hủy. |
| Kích hoạt | Thành viên bấm **Hủy**. |
| Hậu điều kiện thành công | Worker chặn bước mới và giải phóng tài nguyên sau khi tiến trình dừng. |

**Luồng chính**

1. API kiểm quyền và nhận yêu cầu hủy hợp lệ bằng `202 Accepted`.
2. Worker chặn bước tiếp, ngắt cây tiến trình, đóng profile và ghi `cancelled` sau khi dọn xong. UI đọc lại run để lấy kết quả.

**Luồng thay thế và ngoại lệ**

Bước 2 · Tác động đã gửi nhưng chưa biết kết quả chuyển sang `reconcile` theo UC 15.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| API đã trả `202` và trình duyệt của profile vẫn đang đóng | Thành viên đọc lại trạng thái | Run chỉ được ghi `cancelled` sau khi dọn xong. |

## 12 · Dừng chờ duyệt, thông báo Zalo và tiếp tục

### UC-12A · Tạo yêu cầu duyệt và thông báo

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker tạm dừng nhánh và thông báo cho người duyệt. |
| Tiền điều kiện | Workflow chỉ định người duyệt cho nhánh. |
| Kích hoạt | Worker gặp bước cần duyệt. |
| Hậu điều kiện thành công | Approval, hạn và outbox đã được lưu. Run chờ duyệt và trả tài nguyên. |

**Luồng chính**

1. Khi gặp nhánh cần duyệt, worker khóa bước, lưu approvals với bản nội dung, đích, hash tệp, revision, người duyệt, hash mã và hạn UTC tính từ Settings (mặc định 30 phút). Ghi notification_outbox và waiting_approval cùng giao dịch. Đóng phiên và trả profile/slot.
2. Worker nhận hàng outbox có thời hạn giữ việc, lấy thông điệp bảo vệ, gọi Zalo Bot sendMessage tới chat đã liên kết. Thông báo nêu run ID, nội dung cần duyệt, hạn và link tạm thời. Ghi mã phản hồi hoặc lỗi và lần thử sau. Nếu gửi hỏng, UI vẫn cho thấy bước đang chờ và hạn ban đầu.

**Luồng thay thế và ngoại lệ**

Bước 2 · Nếu gửi Zalo lỗi, ghi lỗi và lần thử sau. UI vẫn hiển thị yêu cầu với hạn ban đầu.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Outbox đã lưu nhưng Zalo tạm thời lỗi | Worker thử gửi lại | Thông báo trỏ về cùng approval và hạn ban đầu. Run không giữ slot trong lúc chờ. |

### UC-12B · Quyết định yêu cầu duyệt

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Người được chỉ định duyệt hoặc từ chối đúng phiên bản nội dung. |
| Tiền điều kiện | Đã có yêu cầu duyệt cho một đích và revision cụ thể. |
| Kích hoạt | Người duyệt mở liên kết rồi chọn quyết định. |
| Hậu điều kiện thành công | Quyết định hợp lệ được lưu một lần. Nhánh được xếp chạy tiếp khi duyệt hoặc dừng khi từ chối. |

**Luồng chính**

1. Zalo xem trước hoặc người duyệt mở `/approvals/{id}#token=…` bằng GET chỉ tải trang. Nếu cần đăng nhập, React hiển thị form tại URL hiện tại để giữ mã cho bước xác nhận. Sau đăng nhập, web kiểm đúng người và quyền approve trên đích, hiển thị đúng bản nội dung, đích gửi, tệp và hạn.
2. Khi người duyệt bấm **Duyệt/Từ chối**, React gửi quyết định, mã và revision tới `POST /api/v1/approvals/{id}/decisions`. API khóa approval và bước, kiểm người, quyền, mã, hạn, trạng thái và revision. Quyết định đầu trả `201`. Duyệt chuyển sang `approved` và xếp lượt chạy tiếp. Từ chối ghi `rejected` và dừng nhánh.

**Luồng thay thế và ngoại lệ**

- **Gửi lại ở bước 2.** Sau khi kiểm quyền, API trả `200` cho cùng quyết định đã lưu và `409` cho quyết định mâu thuẫn.
- **Quá hạn ở bước 2.** API hoặc scheduler khóa cùng dòng approval, chuyển yêu cầu đang chờ sang `expired` và kết thúc nhánh.
- **Thay đổi nội dung hoặc đích.** Hệ thống tăng revision, đánh dấu bản cũ `superseded` và tạo yêu cầu duyệt mới. Quyết định cho bản cũ không cho phép gửi bản mới.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Approval còn `pending` | Zalo xem trước URL bằng GET | Trạng thái vẫn `pending` và mã vẫn dùng được cho thao tác xác nhận. |

**Cần chốt.** Với workflow tuyến tính, `cancelled` là trạng thái kết thúc được đề xuất cho toàn run khi nhánh bắt buộc bị từ chối.

### UC-12C · Tiếp tục bước đã duyệt

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker tiếp tục run theo quyết định đã lưu. |
| Tiền điều kiện | Approval ở trạng thái `approved` và run đã được xếp lại. |
| Kích hoạt | Worker nhận lại run. |
| Hậu điều kiện thành công | Bước đủ điều kiện được chuyển sang thực hiện theo đúng nội dung và đích đã duyệt. |

**Luồng chính**

1. Worker lấy lại slot/profile khi cần, xác nhận lại snapshot đã duyệt, đích, quyền người giao và điều kiện Meta hiện hành. Sai khác dừng trước khi gửi. Người dùng nhận tiến độ qua SSE.

**Luồng thay thế và ngoại lệ**

Bước 1 · Sai revision, sai đích, mất quyền hoặc điều kiện Meta không còn hợp lệ thì dừng trước khi gửi.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Người duyệt đã chấp thuận bản A cho Page B | Quyền chạy trên B bị thu hồi trước khi worker nhận lại run | Worker chặn bước gửi và người dùng thấy tiến độ cập nhật. |

## 13 · Thực hiện bốn hành động Page và trả bằng chứng

Các use case UC-13A đến UC-13D dùng chung tác nhân, tiền điều kiện và trình tự ghi nhận sau đây. Hợp đồng Meta tham chiếu theo [kiến trúc dự án](../architectures.md).

| Mục | Đặc tả chung |
| --- | --- |
| Tác nhân và mục tiêu | Worker thực hiện hành động Page mà thành viên đã cấu hình và trả bằng chứng cho người có quyền xem run. |
| Tiền điều kiện | Run có bước hành động trên Page đích, đã qua kiểm tra ở UC 11 và có bản duyệt hợp lệ nếu nhánh yêu cầu UC 12. |
| Kích hoạt | Worker nhận bước sẵn sàng gửi từ run thủ công, lịch hoặc webhook. |
| Hậu điều kiện thành công | Bằng chứng, trạng thái bước và sự kiện của run được lưu trong cùng giao dịch. |

**Luồng chính**

1. Worker khóa bước, kiểm tra lại đích, bản duyệt và khả năng thực tế của App trên Page. Worker lấy token từ kho bí mật.
2. Worker kiểm tra điều kiện riêng của hành động, ghi `sending` trước yêu cầu ra ngoài và thực hiện theo use case tương ứng.

| Use case | Điều kiện và thao tác ở bước 2 | Bằng chứng và điều kiện thành công |
| --- | --- | --- |
| UC-13A · Đăng bài | Agent trả văn bản hoặc URL. Worker kiểm Page và pages_manage_posts, gọi POST /{page-id}/feed. Nếu bước có ảnh/video, chọn luồng media phù hợp, lưu ID upload rồi hoàn tất xuất bản theo luồng đó. | Lưu ID bài vào evidence, thêm permalink khi lấy được. UI báo thành công sau phản hồi xác nhận đăng. |
| UC-13B · Đăng reel | Worker kiểm file, CREATE_CONTENT và các quyền pages_show_list, pages_read_engagement, pages_manage_posts. Mở phiên qua /{page-id}/video_reels, lưu video ID, tải tệp, yêu cầu xuất bản rồi theo dõi trạng thái. | UI phân biệt tải lên, đang xử lý, đã xuất bản hoặc lỗi. Lưu video ID và trạng thái cuối. Khi worker khởi động lại, tra video ID trước khi quyết định bước tiếp. |
| UC-13C · Trả lời bình luận | Từ sự kiện hoặc đầu vào, xác định ID bình luận gốc và Page sở hữu. Kiểm can_comment, tác vụ MODERATE và pages_manage_engagement. Gửi nội dung đã chốt đến POST /{comment-id}/comments. | Lưu ID bình luận gốc và ID phản hồi. Bình luận bị xóa/khóa hoặc quyền bị thu hồi trả lỗi đã lọc kèm hướng xử lý. |
| UC-13D · Trả lời Messenger | Lấy PSID đúng Page, nội dung và ngữ cảnh hội thoại. Kiểm pages_messaging, điều kiện gửi và cửa sổ trả lời ngay trước POST /{page-id}/messages. Kiến trúc nêu cửa sổ chuẩn thường là 24 giờ và có trường hợp riêng. | Message ID xác nhận Meta tiếp nhận. Khi có webhook khớp, bổ sung trạng thái giao/đọc. Ngoài cửa sổ hợp lệ thì khóa bước và hiển thị lý do. |

3. Worker ghi nhận kết quả của hành động. Web hiển thị bằng chứng cho người có quyền.

**Ngoại lệ tại bước 2.** Token hết hạn hoặc quyền thiếu thì hiển thị nguyên nhân và hướng dẫn kiểm tra token hoặc quyền Page. Mất kết nối sau khi gửi mà chưa biết kết quả thì chuyển sang `reconcile` theo UC 15.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| UC-13A đã gửi bài | Meta xác nhận xuất bản và trả post ID | UI báo đăng thành công và bằng chứng chứa đúng post ID. |
| UC-13B đã lưu video ID trước khi worker khởi động lại | Worker nhận lại bước | Worker tra trạng thái của video đó. UI chỉ báo đã xuất bản khi trạng thái xác nhận xuất bản. |
| Bình luận nguồn của UC-13C bị xóa | Worker thực hiện bước trả lời | UI hiển thị lỗi đã lọc và hướng xử lý. Bước không được ghi thành công. |
| UC-13D đã nhận message ID | Chưa có callback giao hoặc đọc khớp với tin | Bằng chứng ghi Meta đã tiếp nhận. Trạng thái giao hoặc đọc chỉ cập nhật khi UC-10C đối chiếu được. |

## 14 · Lịch sử, bằng chứng và Settings

### UC-14A · Xem lịch sử và bằng chứng

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Thành viên tra cứu diễn biến và kết quả của một run. |
| Tiền điều kiện | Thành viên đã đăng nhập. |
| Kích hoạt | Thành viên mở **Lịch sử** rồi chọn run hoặc bằng chứng. |
| Hậu điều kiện thành công | UI hiển thị thông tin và bằng chứng thuộc phạm vi được xem. |

**Luồng chính**

1. Bấm **Lịch sử**, web lấy các run được phép xem, kèm người giao, trigger, agent, model/mức suy luận thực tế, giờ bắt đầu xử lý từ sự kiện và giờ kết thúc. Bấm một run để xem từng bước, nguồn RAG, quyết định duyệt, tiến độ và lỗi.
2. Bấm bằng chứng, web tra step → run, kiểm quyền hiện hành và trả ID/link ngoài hoặc stream tệp nội bộ dưới data-root. Mật khẩu, token, TOTP, OTP và bí mật CLI phải được lọc trước khi lưu log, bằng chứng, đầu ra CLI hoặc sự kiện.

**Luồng thay thế và ngoại lệ**

Bước 2 · Khi quyền xem bị thu hồi, URL bằng chứng đã lưu cũng bị từ chối.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Thành viên mở URL bằng chứng sau khi mất quyền xem run | API kiểm tra quan hệ giữa bước và run | API từ chối và không trả nội dung tệp. |

### UC-14B · Đổi giới hạn đồng thời và hạn chờ duyệt

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Admin điều chỉnh cách worker nhận việc và hạn cho approval mới. |
| Tiền điều kiện | Admin đã đăng nhập. |
| Kích hoạt | Admin lưu thay đổi trong **Settings**. |
| Hậu điều kiện thành công | UI hiển thị giá trị đã lưu. Các approval đã tạo giữ hạn ban đầu. |

**Luồng chính**

1. Admin mở **Settings**, sửa số task đồng thời hoặc hạn chờ duyệt, bấm **Lưu**. Web kiểm role, giá trị nguyên dương, khóa và cập nhật hàng settings. UI trả giá trị đã lưu. Worker đọc giới hạn tại lần nhận việc sau. Các yêu cầu duyệt đã tạo giữ expires_at ban đầu.

**Luồng thay thế và ngoại lệ**

Bước 1 · API từ chối người thiếu quyền admin hoặc giá trị không phải số nguyên dương.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Đã có approval đang chờ | Admin đổi hạn chờ duyệt | `expires_at` của approval cũ giữ nguyên. Approval mới tính hạn theo giá trị vừa lưu. |

## 15 · Khôi phục sau sự cố và đối soát kết quả

### UC-15A · Khôi phục run và tài nguyên sau sự cố

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker lấy lại công việc còn dang dở mà vẫn bảo đảm quyền giữ tài nguyên. |
| Tiền điều kiện | Trạng thái run và lease đã lưu bền vững. |
| Kích hoạt | Worker khởi động lại và phát hiện lease hết hạn. |
| Hậu điều kiện thành công | Run có thể tiếp tục an toàn hoặc được chuyển sang đối soát. |

**Luồng chính**

1. Khi khởi động lại, worker đọc lease hết hạn, generation, thông tin tiến trình và bước cuối. Đối chiếu tiến trình CLI/browser cùng workspace trước khi giải phóng tài nguyên. Tiến trình cũ phải được dừng hoặc xác nhận đã kết thúc trước khi cấp lease mới.
2. Bước chưa gửi và có thể chạy lại an toàn được xếp lại. Approval pending tiếp tục với snapshot và hạn cũ. Outbox duyệt hết hạn giữ việc có thể gửi lại thông báo trong hạn, cùng trỏ tới một quyết định dùng một lần. Outbox bàn giao phục hồi độc lập theo đợt và đích đã lưu. Khi phục hồi hội thoại, đối soát run đang giữ quyền gửi và các tin sending trước khi nhận lượt mới; scheduler xử lý hạn bật theo UC-10H.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu chưa xác nhận tiến trình cũ đã dừng, chưa cấp lease mới. Bước 2 · Bước đang `sending` có kết quả chưa rõ chuyển sang UC-15B.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Một approval còn hạn và worker bị khởi động lại | Worker phục hồi outbox có lease hết hạn | Các lần thông báo lại vẫn dẫn về cùng quyết định, snapshot và hạn cũ. |

### UC-15B · Đối soát tác động và kết thúc run

| Mục | Đặc tả |
| --- | --- |
| Tác nhân và mục tiêu | Worker xác định kết quả của yêu cầu đã gửi và ghi kết quả cuối cho người vận hành. |
| Tiền điều kiện | Bước đã gửi nhưng kết quả chưa được ghi. |
| Kích hoạt | Worker phát hiện bước `sending` dang dở hoặc mất phản hồi sau khi gửi. |
| Hậu điều kiện thành công | Kết quả xác minh được có bằng chứng. Run hoàn tất khi mọi bước bắt buộc đã đạt điều kiện riêng. |

**Luồng chính**

1. Nếu đã vào sending mà kết quả chưa ghi, worker đánh dấu reconcile và phát sự kiện. Dịch vụ tra ID hoặc trạng thái đã biết. Nếu xác nhận tác động thành công, lưu bằng chứng và tiếp tục. Chỉ gửi lại khi chứng minh lần trước chưa tạo tác động hoặc thao tác lặp an toàn. Trường hợp chưa đủ dữ liệu giữ trạng thái cần đối soát cho người vận hành.
2. Ghi lại quá trình phục hồi theo seq. Khi mọi bước bắt buộc đạt điều kiện thành công riêng, worker đặt succeeded, ghi finished_at, trả slot và phát sự kiện cuối. UI nối lại vẫn đọc được kết quả đã commit.

**Luồng thay thế và ngoại lệ**

Bước 1 · Nếu chưa đủ bằng chứng, giữ `reconcile` cho người vận hành. Chỉ gửi lại khi xác minh lần trước chưa tạo tác động hoặc thao tác lặp an toàn.

**Tiêu chí nghiệm thu**

| Cho trước | Khi | Thì |
| --- | --- | --- |
| Meta đã tạo bài nhưng worker mất phản hồi | Worker tra được ID xác nhận bài đã tồn tại | Worker lưu bằng chứng, tiếp tục run và không đăng bài lần thứ hai. |

## Ví dụ xuyên suốt

Thành viên có quyền run trên profile A và Page B bấm **Chạy** với prompt “Đọc mô tả sản phẩm trên trang nội bộ rồi soạn bài cho B”. Web trả run ID. Worker nhận slot, mở A trên server, đọc mô tả, đóng phiên và ghi giờ trả khóa. Agent soạn nội dung. Worker lưu bản duyệt hướng tới B, trả slot rồi gửi link Zalo. Người duyệt xem đúng bản, bấm **Duyệt**. Worker nhận lại slot, kiểm quyền Page B, gửi bài qua Meta, lưu post ID rồi phát sự kiện cuối. Trong Lịch sử, thành viên lần theo cùng run ID từ lần mở profile đến bản nội dung được duyệt và bài đã đăng.
