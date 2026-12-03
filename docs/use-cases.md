# Use case và luồng dữ liệu AutoMarketing

[Kiến trúc nguồn](../architectures.md) · [Cấu trúc triển khai](project-structure.md) · [ERD](erd.md) · [DDL](schema.mysql.sql)

Thành viên thao tác qua giao diện ReactJS. Giao diện gửi dữ liệu form và đọc trạng thái theo [hợp đồng REST API](rest-api.md). Admin quản lý lời mời, khả năng CLI và Settings. Người được chỉ định quyết định từng yêu cầu duyệt. Scheduler, webhook và worker tiếp tục xử lý kể cả khi người dùng đóng tab. Các nút, trạng thái giao diện và cách chia giao dịch dưới đây là thiết kế đề xuất. Tất cả thời điểm lưu theo UTC, giao diện hiển thị với múi giờ đã chọn.

## 01 · Mời thành viên và kích hoạt tài khoản

1. Admin đăng nhập, nhập email, bấm **Gửi lời mời**. Web kiểm tra quyền admin, chuẩn hóa email và kiểm tra tài khoản đang tồn tại.
2. Web sinh mã ngẫu nhiên, ghi hash vào invitations với hạn khoảng 30 phút. Khi gửi lại, khóa bản ghi liên quan, thu hồi lời mời đang chờ và tạo mã mới trong một giao dịch. Chỉ gửi thư sau commit.
3. Dịch vụ mail lấy app password từ kho bí mật và gửi liên kết qua Gmail SMTP. Web báo thư đã được SMTP tiếp nhận hoặc báo lỗi để admin gửi lại. Mật khẩu SMTP và mã mời không xuất hiện trong log.
4. Người nhận mở `/activate#token=…`. React gửi mã tới API xem lời mời. Web tra hash, hiển thị email đã mời và form đặt mật khẩu. Khi bấm **Kích hoạt**, web kiểm tra lại mã, hạn, trạng thái và email ngay trong giao dịch có khóa, băm mật khẩu, thêm users, đánh dấu lời mời used và ghi activated_user_id.
5. API trả thông tin tài khoản vừa tạo sau commit, giao diện chuyển đến trang đăng nhập. Hai lần gửi form chỉ có một lần tạo tài khoản. Link cũ, hết hạn hoặc đã dùng trả trạng thái tương ứng. Scheduler chuyển lời mời quá hạn sang expired và kết thúc đăng ký đang chờ.

## 02 · Đăng nhập, mở màn hình và đăng xuất

1. Tại `/login`, thành viên nhập email/mật khẩu. Web tra users và kiểm tra hash. Sai thông tin trả lỗi đăng nhập chung.
2. Thành công, web sinh session, ghi hash và hạn vào sessions rồi trả cookie HttpOnly, Secure. Khi mở màn hình hoặc gửi form, web kiểm tra phiên, quyền đối tượng và CSRF cho thao tác thay đổi dữ liệu.
3. Danh sách Profiles/Fanpages lấy tài nguyên sở hữu và tài nguyên có grant thích hợp. Danh sách agent giới hạn theo chủ. Nút thao tác phản ánh quyền hiện hành. API kiểm quyền lại khi nhận yêu cầu, kể cả với URL cũ.
4. Bấm **Đăng xuất** ghi revoked_at và xóa cookie. Khi phiên hết hạn, giao diện yêu cầu đăng nhập lại trước khi xem thêm dữ liệu hoặc nối lại SSE.

## 03 · Tạo, cấu hình và sử dụng profile

1. Thành viên bấm **Tạo profile**, nhập tên, UID, mật khẩu và khóa TOTP. Web cấp profile ID, lưu credential ở kho bí mật, ghi owner, credentials_ref và data_dir vào profiles. Nếu ghi DB lỗi, dọn bí mật vừa tạo. UI trả tên và trạng thái new.
2. Chủ hoặc người có quyền configure mở cấu hình và lưu thay đổi. Web cập nhật tham chiếu an toàn. Màn hình quản lý hiển thị trạng thái, không cung cấp phiên tương tác cho máy khách.
3. Khi một bước cần trình duyệt, worker kiểm tra quyền run, giữ lease riêng của profile, kiểm tra đúng vùng dữ liệu Chrome rồi yêu cầu phần mềm trên server mở phiên. Ghi profile_sessions với run, profile, generation và giờ mở.
4. Khi cần đăng nhập, dịch vụ sử dụng credential. Nguồn OTP được chủ dự án chỉ định là 2fa.live. Phương án này chuyển khóa TOTP dài hạn cho bên ngoài, cho phép bên nhận sinh cả mã tương lai. Cần chốt ranh giới đó khi triển khai. Chỉ trạng thái đăng nhập được trả về agent.
5. Nếu Facebook yêu cầu xác minh hoặc đăng nhập lỗi, worker dừng lượt, ghi lỗi đã lọc và trả trạng thái lên UI. Khi hoàn tất, hủy, lỗi hay mất quyền, worker đóng phiên, ghi giờ đóng và trả lease sau khi xác nhận tiến trình đã đóng. Lượt khác muốn dùng cùng profile tiếp tục sau thời điểm này.

## 04 · Thêm Fanpage, Test và đổi token

1. Thành viên nhập **Tên Fanpage**, **Page token** rồi bấm **Test**. Web chuyển token đến dịch vụ Meta qua kênh nội bộ. Dịch vụ gửi yêu cầu chỉ đọc để lấy Page ID, tên chính thức và App nguồn nếu xác định được.
2. Web trả tên chính thức để đối chiếu, giờ Test, trạng thái token, khả năng từng hành động và trạng thái webhook theo chủ đề. Nếu thiếu dữ liệu, hiển thị “chưa xác minh”. Test token thành công chỉ xác nhận phần đã kiểm tra.
3. Bấm **Lưu**, web kiểm tra kết quả gắn đúng token vừa nhập, lưu token vào kho bí mật rồi ghi pages với owner, token_ref, Page ID và kết quả Test. Trùng Page ID trả lỗi xung đột. Thành viên có thể nhập token do App dự án cấp hoặc token đã có.
4. Khi đổi token, kiểm configure và Test lại. Chỉ chuyển token_ref sau khi Page ID khớp, giữ lịch trỏ đến cùng Page. Sai ID hoặc Test lỗi trả lý do và tiếp tục sử dụng cấu hình đã lưu. Đánh giá lại khả năng hành động và xác minh lại webhook khi đổi App nguồn.
5. Bộ chọn task đọc capabilities để bật hoặc khóa từng hành động kèm lý do. Đăng ký và nhận sự kiện thử đúng Page/App/chủ đề mới cho phép bật trigger tương ứng. Worker kiểm tra điều kiện tại thời điểm gửi.

## 05 · Chia sẻ và thu hồi tài nguyên

1. Chủ hoặc thành viên có share mở **Chia sẻ**, chọn người nhận và các quyền view, run, configure, approve, share cho đúng Page hoặc profile. Web kiểm tra quyền được phép cấp và lưu từng quyền vào resource_grants trong một giao dịch.
2. UI người nhận đọc lại danh sách. Quyền chạy cho phép chọn tài nguyên trong task. Sửa và chia sẻ tiếp được kiểm tra độc lập. Quyền approve là điều kiện để được chọn làm người duyệt.
3. Khi thu hồi, web kiểm quyền người thao tác, xóa grant tương ứng rồi báo worker đánh giá các lượt đang dùng tài nguyên. Worker kiểm tra lại trước mỗi bước và theo dõi quyền khi giữ phiên. Mất quyền thì chặn bước, đóng phiên đang giữ, ghi lý do và phát sự kiện. Lượt đang xếp hàng cũng phải qua kiểm tra này khi nhận việc.

## 06 · Tạo agent, cài công cụ, chọn CLI/model

1. Thành viên bấm **Tạo agent**, đặt tên, chọn CLI, model và mức suy luận. Web tra cli_capabilities của bản CLI đã thử trên Windows rồi kiểm tra tùy chọn được hỗ trợ.
2. Web cấp agent ID, tạo vùng riêng theo user/agent và ACL. Lưu agents cùng agent_revisions gồm model, mức suy luận và manifest. Nếu cấp thư mục thất bại, trả lỗi trước khi cho phép chạy agent.
3. Thành viên thêm skill, chương trình, tool, khai báo MCP hoặc sửa mặc định. Web kiểm chủ sở hữu, lưu revision mới và tham chiếu bí mật. Mỗi lượt chụp revision và dùng workspace riêng, nhờ đó xem lại được đúng cấu hình đã dùng.
4. Admin thử từng adapter Antigravity, Codex, Claude trong phiên Windows của dịch vụ. Ghi version, khả năng tự động hóa, chọn model, nhận tiến độ, hủy, truyền cấu hình và kết quả cô lập tiến trình. UI chỉ bật CLI/tùy chọn đã xác minh. Chạy bằng tài khoản CLI dùng chung, tool thành viên chạy trong tài khoản/vùng hạn quyền và chỉ được gửi yêu cầu hành động đến worker.
5. Người chạy ghi đè model nếu adapter hỗ trợ. Worker xác nhận cấu hình thực tế và lưu vào runs. Lần mở lại agent vẫn lấy mặc định từ revision.

## 07 · Upload, lập chỉ mục và truy vấn kiến thức

1. Chủ agent chọn tệp văn bản, ảnh hoặc cả thư mục rồi bấm **Tải lên**. Web xác thực agent và chuyển tệp cho worker. Worker chuẩn hóa đường dẫn tương đối, chặn thoát vùng agent, lưu bản nguồn, tính hash phiên bản và ghi một knowledge_sources pending cho mỗi tệp.
2. Web trả danh sách tệp và trạng thái. Worker nhận việc, đổi thành indexing, giao nguồn và đúng thư mục index cho Python/RAG-Anything trên Windows.
3. Tiến trình cục bộ trích văn bản, OCR chữ trên ảnh, tạo mô tả thị giác, embedding và lập chỉ mục. Đánh dấu ready sau khi lưu chỉ mục thành công. Tệp lỗi có lý do riêng. Thiếu model cục bộ thì ghi unavailable và giữ nguồn cho lần xử lý lại.
4. Khi người dùng tìm hoặc agent cần tra cứu, worker xác định agent từ phiên/run, gửi truy vấn đến đúng index cục bộ và lấy đoạn phù hợp cùng nguồn. Model CLI chỉ được nhận dữ liệu RAG nếu suy luận tại máy. Nếu điều kiện này chưa được xác minh, báo bước chưa khả dụng.
5. UI trả đoạn khớp và tệp gốc sau kiểm quyền. Với một run, lưu ID tệp, hash và tham chiếu đoạn đã dùng trong evidence. Đối chiếu riêng truy vấn mã in trên nhãn và truy vấn “bao bì màu đỏ”, rồi lặp lại bằng agent khác để kiểm tra cách ly.

## 08 · Soạn workflow và chạy thủ công

1. Mở **Workflows → Tạo**, chọn agent, nhập prompt, chọn hành động/Page, thêm profile khi skill có bước trình duyệt. Web trả các lựa chọn theo quyền người dùng, khả năng CLI và khả năng Page.
2. Chọn thủ công, lịch hoặc sự kiện. Chọn thực hiện ngay hoặc các nhánh phải duyệt, chỉ định người có approve trên tài nguyên liên quan. Web kiểm toàn bộ tổ hợp, lưu workflows và cấu hình trigger tương ứng. Nếu thiếu quyền, báo chính xác lựa chọn cần sửa.
3. Bấm **Chạy** với model ghi đè tùy chọn. Giao diện gửi `POST /api/v1/runs` với ID workflow và `Idempotency-Key` ổn định cho lần bấm. Web nhận yêu cầu, xác thực lại người giao, tài nguyên, agent revision, model và chính sách. Ghi runs queued với snapshot bất biến trong giao dịch. Gửi lại cùng mã trả run ID đã tạo sau khi kiểm tra cùng nội dung yêu cầu.
4. Web trả `201 Created`, run ID và `Location` của tài nguyên API ngay sau commit. React mở `/runs/{id}` để người dùng có thể lưu hoặc tải lại trang. Kết quả nghiệp vụ xuất hiện sau khi worker hoàn tất từng bước. Với các trigger tự động, initiator là người đứng tên workflow, quyền được tính tại lúc thực hiện.

## 09 · Tạo lịch, đổi lịch và kích hoạt đúng một lượt

1. Thành viên chọn biểu thức lịch, múi giờ, bật lịch. Web kiểm quyền workflow và biểu thức, hiển thị thời điểm chạy tới theo múi giờ chọn, ghi schedules.next_due_at theo UTC.
2. Đến hạn, scheduler khóa dòng lịch trong giao dịch, đọc lại trạng thái lịch/workflow, tạo run với snapshot, schedule_id và scheduled_for. Tính mốc kế tiếp và cập nhật cùng giao dịch. UNIQUE theo lịch/mốc chặn hai scheduler hoặc lần khởi động lại tạo trùng.
3. Sau commit, lịch sử hiện lượt queued. Nếu worker bận, lượt giữ thời điểm dự kiến và chờ slot. Phương án đề xuất khi server ngừng là xử lý lần lượt các mốc bị lỡ theo cùng khóa duy nhất.
4. Bấm **Sửa/Tạm dừng** khóa dòng lịch rồi cập nhật biểu thức, múi giờ, mốc tới hoặc enabled. Các lượt đã tạo giữ snapshot để có thể tra lại quyết định lúc kích hoạt.

## 10 · Webhook bình luận, tin nhắn và trạng thái Messenger

1. Admin cấu hình callback HTTPS trên domain hiện có. Web kiểm token xác thực callback, trả challenge phù hợp. Kiểm tra DNS, TLS và sự kiện thử từ App cho đúng Page trước khi bật trigger.
2. Người dùng Facebook bình luận hoặc gửi tin. Meta gửi callback. Web kiểm chữ ký trên body gốc, ánh xạ Page ID, tách từng sự kiện trong batch, rút khóa ổn định từ ID nguồn và loại sự kiện, lưu payload cần thiết sau lọc. Chỉ xác nhận nhận thành công khi đã lưu bền vững.
3. Callback sai chữ ký bị từ chối. UNIQUE theo Page/event_key nhận diện bản gửi lại. Sự kiện do chính Page tạo được đánh dấu ignored để chặn vòng lặp.
4. Worker khóa sự kiện pending, tìm workflow đang bật đúng Page và loại sự kiện đã xác minh. Ghi run cho từng workflow và đánh dấu processed trong cùng giao dịch. UNIQUE theo workflow/sự kiện cho phép nhiều workflow riêng cùng nhận một sự kiện. UI lịch sử dẫn từ run về nguồn.
5. Callback delivery/read được đối chiếu với bằng chứng Messenger qua định danh hoặc watermark hội thoại do Meta cung cấp. Chỉ cập nhật trạng thái khi khớp đủ dữ liệu. Thiếu dữ liệu giữ sự kiện để đối soát.

## 11 · Nhận lượt, lập kế hoạch, phát tiến độ và hủy

1. Worker khóa hàng settings và lượt queued đủ điều kiện, kiểm số slot đang giữ rồi cấp worker_leases và chuyển run sang running trong cùng giao dịch. Khi giảm giới hạn, áp dụng cho lần nhận tiếp theo.
2. Worker lấy snapshot, xác nhận phiên bản/khả năng CLI, tạo workspace và khởi chạy CLI với model thực tế. Agent lập kế hoạch từ prompt và nguồn được phép. Worker ghi run_steps theo thứ tự cùng đích và tham số đã lọc.
3. Trước mỗi tool hoặc tác động, worker kiểm tra người giao, agent, tài nguyên, chính sách duyệt và revision nội dung. Bước cần profile lấy khóa độc quyền. Nếu profile bận, ghi waiting_resource, trả slot và xếp lại khi tài nguyên sẵn sàng.
4. Mỗi lần đổi trạng thái, khóa run, tăng last_seq, ghi run_events và cập nhật bước trong cùng giao dịch. Web phát SSE sau commit. CLI chỉ có stdout vẫn tạo mốc bắt đầu, yêu cầu công cụ, lỗi và kết thúc từ các sự kiện worker quan sát được.
5. Tab đọc trạng thái và `last_seq` của run rồi mở EventSource với `?after={last_seq}`. Khi trình duyệt tự nối lại, web ưu tiên `Last-Event-ID`, kiểm quyền xem và phát các sự kiện sau con trỏ theo thứ tự. Client bỏ seq đã hiện. Sau mất mạng có thể dựng lại tiến độ và bằng chứng.
6. Khi bấm **Hủy** với adapter hỗ trợ, web kiểm quyền, worker chặn bước tiếp, ngắt cây tiến trình, đóng profile và ghi cancelled sau khi dọn xong. Tác động đã gửi nhưng chưa biết kết quả chuyển reconcile.

## 12 · Dừng chờ duyệt, thông báo Zalo và tiếp tục

1. Khi gặp nhánh cần duyệt, worker khóa bước, lưu approvals với bản nội dung, đích, hash tệp, revision, người duyệt, hash mã và hạn UTC tính từ Settings (mặc định 30 phút). Ghi notification_outbox và waiting_approval cùng giao dịch. Đóng phiên và trả profile/slot.
2. Worker nhận hàng outbox có thời hạn giữ việc, lấy thông điệp bảo vệ, gọi Zalo Bot sendMessage tới chat đã liên kết. Thông báo nêu run ID, nội dung cần duyệt, hạn và link tạm thời. Ghi mã phản hồi hoặc lỗi và lần thử sau. Nếu gửi hỏng, UI vẫn cho thấy bước đang chờ và hạn ban đầu.
3. Zalo xem trước hoặc người duyệt mở `/approvals/{id}#token=…` bằng GET chỉ tải trang. Nếu cần đăng nhập, React hiển thị form tại URL hiện tại để giữ mã cho bước xác nhận. Sau đăng nhập, web kiểm đúng người và quyền approve trên đích, hiển thị đúng bản nội dung, đích gửi, tệp và hạn.
4. Bấm **Duyệt/Từ chối** mới gửi `POST /api/v1/approvals/{id}/decisions`. Giao dịch khóa approval và bước, kiểm người, quyền, mã, hạn, trạng thái pending và revision. Duyệt thì đánh dấu approved và xếp lượt chạy tiếp. Từ chối thì ghi rejected và dừng nhánh. Phương án cho workflow tuyến tính là kết thúc run cancelled khi nhánh bắt buộc bị từ chối.
5. Hết hạn, request hoặc scheduler khóa cùng dòng, chuyển expired và kết thúc nhánh. Bấm hai lần trả quyết định đã lưu. Khi nội dung hoặc đích đổi, tăng revision, đánh dấu bản cũ superseded và tạo yêu cầu duyệt mới.
6. Worker lấy lại slot/profile khi cần, xác nhận lại snapshot đã duyệt, đích, quyền người giao và điều kiện Meta hiện hành. Sai khác dừng trước khi gửi. Người dùng nhận tiến độ qua SSE.

## 13 · Thực hiện bốn hành động Page và trả bằng chứng

Mỗi hàng bắt đầu khi người dùng chọn hành động ở UC 08 hoặc trigger tạo run tương đương. Worker đi qua UC 11–12, khóa bước, kiểm đích và bản duyệt, lấy Page token từ kho bí mật rồi ghi trạng thái sending trước yêu cầu ra ngoài. Bảng dùng hợp đồng Meta được ghi trong architectures.md. Việc bật hành động phụ thuộc quyền thực của App và kết quả thử trên Page đích.

| Hành động | Dữ liệu và trình tự gửi | Kết quả người dùng nhìn thấy |
| --- | --- | --- |
| Đăng bài | Agent trả văn bản hoặc URL. Worker kiểm Page và pages_manage_posts, gọi POST /{page-id}/feed. Nếu bước có ảnh/video, chọn luồng media phù hợp, lưu ID upload rồi hoàn tất xuất bản theo luồng đó. | Lưu ID bài vào evidence, thêm permalink khi lấy được. UI báo thành công sau phản hồi xác nhận đăng. |
| Đăng reel | Worker kiểm file, CREATE_CONTENT và các quyền pages_show_list, pages_read_engagement, pages_manage_posts. Mở phiên qua /{page-id}/video_reels, lưu video ID, tải tệp, yêu cầu xuất bản rồi theo dõi trạng thái. | UI phân biệt tải lên, đang xử lý, đã xuất bản hoặc lỗi. Lưu video ID và trạng thái cuối. Khi worker khởi động lại, tra video ID trước khi quyết định bước tiếp. |
| Trả lời bình luận | Từ sự kiện hoặc đầu vào, xác định ID bình luận gốc và Page sở hữu. Kiểm can_comment, tác vụ MODERATE và pages_manage_engagement. Gửi nội dung đã chốt đến POST /{comment-id}/comments. | Lưu ID bình luận gốc và ID phản hồi. Bình luận bị xóa/khóa hoặc quyền bị thu hồi trả lỗi đã lọc kèm hướng xử lý. |
| Trả lời Messenger | Lấy PSID đúng Page, nội dung và ngữ cảnh hội thoại. Kiểm pages_messaging, điều kiện gửi và cửa sổ trả lời ngay trước POST /{page-id}/messages. Kiến trúc nêu cửa sổ chuẩn thường là 24 giờ và có trường hợp riêng. | Message ID xác nhận Meta tiếp nhận. Khi có webhook khớp, bổ sung trạng thái giao/đọc. Ngoài cửa sổ hợp lệ thì khóa bước và hiển thị lý do. |

Worker ghi evidence, trạng thái bước và run_event trong giao dịch. Web trả chi tiết cho người có quyền. Token hết hạn hoặc thiếu quyền thì hiển thị lỗi và hướng dẫn kiểm tra token/quyền Page. Mất kết nối sau khi gửi tạo trạng thái reconcile để xử lý theo UC 15.

## 14 · Lịch sử, bằng chứng và Settings

1. Bấm **Lịch sử**, web lấy các run được phép xem, kèm người giao, trigger, agent, model/mức suy luận thực tế, giờ bắt đầu xử lý từ sự kiện và giờ kết thúc. Bấm một run để xem từng bước, nguồn RAG, quyết định duyệt, tiến độ và lỗi.
2. Bấm bằng chứng, web tra step → run, kiểm quyền hiện hành và trả ID/link ngoài hoặc stream tệp nội bộ dưới data-root. Mật khẩu, token, TOTP, OTP và bí mật CLI phải được lọc trước khi lưu log, bằng chứng, đầu ra CLI hoặc sự kiện.
3. Admin mở **Settings**, sửa số task đồng thời hoặc hạn chờ duyệt, bấm **Lưu**. Web kiểm role, giá trị nguyên dương, khóa và cập nhật hàng settings. UI trả giá trị đã lưu. Worker đọc giới hạn tại lần nhận việc sau. Các yêu cầu duyệt đã tạo giữ expires_at ban đầu.

## 15 · Khôi phục sau sự cố và đối soát kết quả

1. Khi khởi động lại, worker đọc lease hết hạn, generation, thông tin tiến trình và bước cuối. Đối chiếu tiến trình CLI/browser cùng workspace trước khi giải phóng tài nguyên. Tiến trình cũ phải được dừng hoặc xác nhận đã kết thúc trước khi cấp lease mới.
2. Bước chưa gửi và có thể chạy lại an toàn được xếp lại. Approval pending tiếp tục với snapshot và hạn cũ. Outbox hết hạn giữ việc có thể gửi lại thông báo trong hạn. Mọi bản thông báo cùng trỏ tới một quyết định dùng một lần.
3. Nếu đã vào sending mà kết quả chưa ghi, worker đánh dấu reconcile và phát sự kiện. Dịch vụ tra ID hoặc trạng thái đã biết. Nếu xác nhận tác động thành công, lưu bằng chứng và tiếp tục. Chỉ gửi lại khi chứng minh lần trước chưa tạo tác động hoặc thao tác lặp an toàn. Trường hợp chưa đủ dữ liệu giữ trạng thái cần đối soát cho người vận hành.
4. Ghi lại quá trình phục hồi theo seq. Khi mọi bước bắt buộc đạt điều kiện thành công riêng, worker đặt succeeded, ghi finished_at, trả slot và phát sự kiện cuối. UI nối lại vẫn đọc được kết quả đã commit.

## Ví dụ xuyên suốt

Thành viên có quyền run trên profile A và Page B bấm **Chạy** với prompt “Đọc mô tả sản phẩm trên trang nội bộ rồi soạn bài cho B”. Web trả run ID. Worker nhận slot, mở A trên server, đọc mô tả, đóng phiên và ghi giờ trả khóa. Agent soạn nội dung. Worker lưu bản duyệt hướng tới B, trả slot rồi gửi link Zalo. Người duyệt xem đúng bản, bấm **Duyệt**. Worker nhận lại slot, kiểm quyền Page B, gửi bài qua Meta, lưu post ID rồi phát sự kiện cuối. Trong Lịch sử, thành viên lần theo cùng run ID từ lần mở profile đến bản nội dung được duyệt và bài đã đăng.
