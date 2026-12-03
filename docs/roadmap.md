# Lộ trình triển khai AutoMarketing

Lộ trình bắt đầu từ kho tài liệu và DDL hiện có, kết thúc khi đội vận hành tiếp nhận hệ thống trên một Windows Server phục vụ khoảng 20 thành viên và 20 profile. Các ô dưới đây là công việc dự kiến. Chuyển sang giai đoạn kế tiếp khi đã kiểm chứng được kết quả nghiệm thu. Mốc dùng thử đầu tiên nằm ở cuối giai đoạn 3.

Phạm vi và điều kiện nghiệm thu lấy từ [kiến trúc](../architectures.md) và [15 nhóm use case](use-cases.md). Khi viết mã, dùng [cấu trúc dự án](project-structure.md) để đặt module, [REST API](rest-api.md) để nối React với Axum, [ERD](erd.md) và [DDL MySQL](schema.mysql.sql) để đối chiếu giao dịch và ràng buộc dữ liệu.

## Kiểm chứng agent trước lần đăng bài thử

Kết quả chạy trên máy Windows hiện tại, hợp đồng bốn hành động, phép thử duyệt/phục hồi MySQL và bảng đo RAG được ghi trong [biên bản kiểm chứng agent](agent-acceptance.md).

- [x] Chạy harness Messenger với hai Page giả, cùng mã sản phẩm nhưng khác đáp án. Kiểm nguồn cũ, đích khác, quyền gửi bị thu hồi và hành động ngoài phạm vi. Dừng tiến trình quanh thời điểm gửi rồi đối chiếu số tác động tại dịch vụ nhận.
- [ ] Chạy một adapter CLI thật trên máy đích. Dùng hai tài khoản thực thi và dữ liệu đánh dấu để kiểm thư mục, tiến trình con, mạng, log và bí mật. Kiểm hủy, timeout và giới hạn số bước. Chỉ bật khả năng đã kiểm được của từng adapter.
  - Trên Windows 11 Pro, chạy `cargo run --locked --example codex_sandbox` với Codex CLI 0.171.0-alpha.13.2. Lệnh kiểm tiến trình con của `codex sandbox` bằng hai thư mục tạm và một cổng TCP loopback. Tiến trình đọc được tệp A, bị từ chối khi đọc B và kết nối được cổng cục bộ. Biến đánh dấu truyền từ cha xuất hiện khi kế thừa môi trường và biến mất khi dùng danh sách biến Windows cho phép.
  - Dùng `cargo run --locked --example codex_sandbox -- --require-isolation` để trả mã lỗi khi cấu hình đã lọc môi trường vẫn đọc được B, thấy biến đánh dấu hoặc kết nối được cổng thử. Cần chạy tiếp dưới hai danh tính dịch vụ trên Windows Server, xác định đích mạng được phép và kiểm đường chạy model, ACL thư mục credential, log, hủy cây tiến trình, timeout và giới hạn bước.
  - Hai lần gọi sandbox trong phép thử hiện chạy trong Windows Job Object với hạn 30 giây mỗi lần. Chạy `cargo test --locked --test windows_job` để kiểm hủy trước khi khởi chạy và thu hồi tiến trình con khi hủy hoặc hết hạn sau khi tiến trình cha thoát. Phép thử xác nhận tiến trình con đã mở tệp độc quyền và tệp được giải phóng trong vòng một giây sau khi hàm giám sát trả về.
  - Harness Messenger lưu hạn mức gọi công cụ trên từng run. Server chọn hạn mức khi tạo run. Mỗi lần tra nguồn hoặc gửi đều chiếm một lượt bằng lệnh UPDATE có điều kiện, commit trước khi gọi. Thử lại bước đọc dùng thêm một lượt. Bước gửi đã ghi nhận hoặc cần đối soát giữ nguyên bộ đếm. Hạn mức 0 chặn ngay lần gọi đầu tiên. Chạy `cargo test --locked --test messenger_harness` để kiểm cả khởi động lại và tranh lượt cuối trên SQLite. Đã kiểm riêng trên MySQL Community 8.4.6/InnoDB bằng driver Rust: rollback, mở lại kết nối sau commit, bốn kết nối tranh lượt cuối và run đã hủy. Để chạy lại, đặt `AUTOMARKETING_MYSQL_TEST_URL` trỏ tới database thử trống có tên bắt đầu bằng `automarketing_test_`, rồi chạy `cargo test --locked --test mysql_budget -- --ignored`. Test nạp toàn bộ DDL và giữ dữ liệu mẫu trong database thử. Adapter Codex đã chuyển yêu cầu đọc trạng thái nguồn về worker trong phép thử dưới đây.
  - Codex CLI 0.171.0-alpha.13.2 gửi yêu cầu `item/tool/call` thật qua stdio cho tool `knowledge_source_ready`. Harness dùng Responses API mô phỏng trên loopback. Worker Rust lấy run từ harness, đối chiếu thread/turn, kiểm chủ agent, nguồn và ngân sách trong MySQL. Tool trả trạng thái sau commit. Đã kiểm từ chối tham số dư, sai turn, nguồn agent khác và hết lượt. Phép thử chỉ bao phủ dynamic tool này. Các tool tích hợp sẵn trong CLI và hành động gửi Messenger cần nghiệm thu riêng.
  - Chạy lại bằng MySQL thử trống. Nạp lần lượt `docs/schema.mysql.sql`, `tests/fixtures/budget.sql`, `tests/fixtures/codex_tool.sql`. Đặt `AUTOMARKETING_MYSQL_TEST_URL` trỏ vào database đó. Từ gốc repo trên Windows, chạy `cargo build --locked --example codex_tool_worker`, rồi `node tests/codex_tool.mjs target/debug/examples/codex_tool_worker.exe 1 1` với Codex CLI trong PATH. Dùng database mới cho mỗi lượt để bộ đếm ban đầu bằng 0.
- [ ] Nối kiểm quyền vào worker MySQL với route, phiên bản hội thoại, chế độ tiếp quản và quyền hiện hành tại thời điểm nhận quyền gửi. Đối soát phải gắn bằng chứng của nhà cung cấp với đúng lệnh. Giữ trạng thái chờ xử lý khi chưa xác định kết quả.
  - Đã kiểm nhánh webhook Messenger gửi ngay trên MySQL 8.4.6 với dịch vụ nhận giả. Worker lấy ngữ cảnh trước khi soạn, khóa và kiểm lại khi cấp quyền gửi. Bản ghi `sending` và lượt công cụ commit trong cùng giao dịch. Đây là mốc phân định khi tiếp quản hoặc thu hồi quyền đồng thời. Tin đã được cấp quyền trước mốc tiếp quản có thể đang trên đường gửi.
  - Với nhánh này, snapshot của run và chính sách workflow cùng có `approval_policy.mode = immediate`; Page có `capabilities.pages_messaging = true`, token hợp lệ và tin khách mới nhất còn trong cửa sổ chuẩn 24 giờ. Worker dùng chủ Page hoặc grant `run` của người giao workflow. Grant `reply` dành cho nhân viên gửi thủ công. Khi tạo hoặc cập nhật tin, phía nhận webhook phải khóa hàng hội thoại theo UC-10E.
  - Chạy `cargo test --locked --test mysql_messenger_send -- --ignored` với `AUTOMARKETING_MYSQL_TEST_URL` trỏ vào một database thử trống tên bắt đầu bằng `automarketing_test_`. Phép thử đếm lệnh tại dịch vụ nhận, kiểm biên nhận trên đúng tin và giữ tin/run ở `reconcile` khi mất phản hồi. Còn tích hợp Meta, xử lý echo/webhook và nối cơ chế phục hồi MySQL đã kiểm trong harness vào vòng chạy worker.
- [ ] Trước khi bật profile, chốt nơi sinh TOTP và quyền tiếp cận khóa dài hạn. Trước khi bật học từ Messenger, kiểm tin mẫu cùng hội thoại, tác giả và Page của agent, loại thông tin khách riêng tư khỏi ngữ cảnh học và thử rút nguồn trong lúc truy vấn.
- [ ] Dùng tuyến test UC-10J với bộ câu hỏi tiếng Việt cố định và tập giữ lại. Đo tìm đúng nguồn trong top-k, trả lời có căn cứ, bàn giao đúng, p95 và RAM/VRAM. So tìm từ khóa với embedding trước khi chọn kết hợp hoặc rerank. Kiểm 0 kết quả sai Page hoặc dùng nguồn đã rút trong bộ thử.

## 1. Dựng nền tảng trên Windows Server

- [ ] Tạo một Cargo package với ba binary `web`, `scheduler`, `worker`. Build React bằng Vite, cho Axum phục vụ giao diện và `/api/v1` trên cùng origin HTTPS. Kiểm tra DNS và TLS trên domain dự kiến nhận webhook và mở liên kết duyệt.
- [ ] Khởi tạo database trống bằng DDL trên MySQL 8.0.16 trở lên, đặt UTC cho từng kết nối và quản lý thay đổi tiếp theo bằng migration có phiên bản. Kiểm tra Settings ban đầu có một slot chạy và hạn duyệt 30 phút.
- [ ] Tạo vùng dữ liệu ngoài repo cho agent, profile, kết quả và bí mật. Cấu hình tài khoản Windows và ACL để tiến trình chạy mã thành viên tách khỏi dịch vụ giữ token, phiên CLI và kết nối MySQL.

**Nghiệm thu.** Từ máy khách mở được ứng dụng qua HTTPS và tải lại một URL React. Trên server, khởi động lại riêng từng binary, đọc lại được Settings từ MySQL và xác nhận tài khoản chạy mã thành viên bị từ chối khi đọc kho bí mật.

## 2. Mời thành viên và xác thực phiên

Phạm vi UC-01, UC-02. Đầu ra là tài khoản thật có thể đăng nhập để thử các luồng sau.

- [ ] Cho admin gửi và gửi lại lời mời qua Gmail SMTP. Băm mã mời, lưu hạn UTC, thu hồi mã cũ khi gửi lại và kiểm tra hạn trong giao dịch kích hoạt.
- [ ] Hoàn thiện trang kích hoạt, đăng nhập, đăng xuất và trở về URL đang mở. Dùng cookie HttpOnly/Secure, kiểm CSRF khi ghi và kiểm quyền phía API khi đọc tài nguyên.

**Nghiệm thu.** Gửi thư đến hộp thư thử. Hai yêu cầu kích hoạt đồng thời chỉ tạo một tài khoản. Mã hết hạn và mã đã thu hồi đều bị từ chối. Đăng xuất ở tab thứ nhất rồi đọc lại dữ liệu ở tab thứ hai phải nhận `401`.

## 3. Chạy một workflow thủ công từ đầu đến cuối

Phạm vi đầu tiên của UC-04, UC-06, UC-08, UC-11, UC-13 và UC-14. Dùng một thành viên, một agent có adapter CLI đã chạy thử trong phiên Windows của dịch vụ và một Page thử nghiệm thuộc thành viên đó.

- [ ] Test token bằng yêu cầu chỉ đọc, đối chiếu Page ID, lưu tham chiếu bí mật. Tạo revision agent đầu tiên và form chọn agent, Page, prompt. Chọn đăng bài văn bản được phép thực hiện ngay cho lần thử này.
- [ ] Tách thao tác lưu workflow và tạo run. Ghi snapshot cùng khóa chống trùng trong MySQL trước khi trả `201`. Worker nhận slot, gọi CLI lập kế hoạch, kiểm quyền trước khi gửi bài qua API Meta và ghi ID bài làm bằng chứng.
- [ ] Hiển thị các bước và bằng chứng trên trang run. Đọc snapshot cùng `last_seq`, nối SSE từ vị trí đó và ưu tiên `Last-Event-ID` khi nối lại.

**Nghiệm thu.** Gửi lại cùng yêu cầu sau khi mất phản hồi phải nhận đúng run cũ và chỉ có một bài trên Page thử. Đóng tab trong lúc chạy rồi mở lại vẫn thấy ID bài. Nếu worker ghi sự kiện giữa lúc tải snapshot và mở SSE, giao diện vẫn hiển thị đủ sự kiện theo thứ tự.

## 4. Quản lý Page, profile và quyền dùng chung

Phạm vi UC-03 đến UC-05 và phần điều phối tài nguyên của UC-11.

- [ ] Hoàn thiện màn hình thêm và đổi token Page. Gắn kết quả Test với đúng token, chỉ thay token khi Page ID khớp, giữ lịch gắn với Page và đánh giá lại quyền hành động cùng trạng thái webhook khi đổi App.
- [ ] Cho phép tạo profile từ web, lưu tham chiếu credential và thư mục Chrome riêng. Chốt với chủ dự án việc cho phép chuyển khóa TOTP dài hạn đến 2fa.live trước khi bật luồng OTP đó. Khi gặp yêu cầu xác minh bổ sung, dừng lượt và trả lỗi đã lọc.
- [ ] Cấp và thu hồi riêng từng quyền `view`, `run`, `configure`, `approve`, `share` trên từng tài nguyên và `reply`, `rate`, `test` riêng trên Page. Worker kiểm quyền khi nhận việc, trước mỗi bước và khi đang giữ phiên. Ghi giờ mở/đóng và chỉ trả lease profile sau khi xác nhận trình duyệt đã đóng.

**Nghiệm thu.** Hai thành viên chạy cùng profile được xếp hàng. Thu hồi quyền của người đang giữ làm đóng phiên, thu hồi quyền của người đang chờ làm chặn bước. Sau khi reboot, mở lại hai profile và đối chiếu đúng phiên của từng profile. Thử token hết hạn và token khác Page, kiểm tra cấu hình cũ vẫn dùng được nếu đổi token thất bại.

## 5. Hoàn thiện agent, công cụ và kho kiến thức riêng

Phạm vi UC-06, UC-07 và hủy run trong UC-11.

- [ ] Thử từng phiên bản Antigravity, Codex và Claude trong tài khoản dịch vụ. Ghi khả năng chạy tự động, chọn model, phát tiến độ, truyền cấu hình và hủy. Chỉ hiện tùy chọn đã xác minh. Mỗi lần sửa model, mức suy luận, skill, tool hoặc MCP tạo revision mới.
- [ ] Cho phép ghi đè model theo run, lưu cấu hình thực tế và workspace riêng. Với adapter hỗ trợ hủy, trả `202`, dừng cây tiến trình, dọn phiên rồi ghi trạng thái kết thúc.
- [ ] Cho từng agent nhận văn bản, ảnh và thư mục upload. Worker giao Python/RAG-Anything xử lý OCR, mô tả ảnh, embedding, lập chỉ mục và truy vấn trên server. Lưu phiên bản tệp và dẫn nguồn cho kết quả. Khi thiếu model cục bộ, giữ nguồn để xử lý lại.

**Nghiệm thu.** Chạy hai agent chung tài khoản CLI với model khác nhau, đối chiếu lịch sử và quyền truy cập tệp. Chặn Internet của tiến trình RAG, tìm cùng ảnh bằng chữ trên nhãn và mô tả “bao bì màu đỏ”. Cả hai truy vấn phải dẫn về đúng ảnh, còn agent khác không đọc được nguồn này.

## 6. Hoàn thiện bốn hành động trên Fanpage

Phạm vi UC-13. Mở rộng từ bước đăng bài đã chạy được ở giai đoạn 3. Bộ chọn hiển thị khả năng của từng Page và lý do khóa. Worker kiểm lại quyền ứng dụng, quyền Meta và điều kiện gửi ngay trước mỗi tác động.

| Hành động cần triển khai | Bằng chứng để nghiệm thu trên Page thử |
| --- | --- |
| Đăng bài văn bản hoặc liên kết | Đối chiếu ID bài với bài đã đăng, lưu permalink khi lấy được. |
| Đăng reel | Lưu video ID, theo dõi đến trạng thái xuất bản cuối. Thử một reel xử lý thất bại và kiểm tra bước báo lỗi. |
| Trả lời công khai bình luận | Đối chiếu ID phản hồi với đúng ID bình luận gốc. |
| Trả lời Messenger | Lưu message ID khi Meta tiếp nhận. Bổ sung trạng thái giao/đọc khi nhận sự kiện tương ứng ở giai đoạn 7. |

**Nghiệm thu.** Chạy cả bốn hành động và mở bằng chứng từ trang run. Thử Page thiếu quyền, token hết hạn và hội thoại hết cửa sổ gửi. Giao diện hiển thị nguyên nhân, log và bằng chứng đã lọc bí mật.

## 7. Kích hoạt bằng lịch và webhook

Phạm vi UC-09, UC-10. Cả hai nguồn dùng lại cơ chế snapshot, hàng đợi và lịch sử của run thủ công.

- [ ] Cho tạo, sửa, tạm dừng lịch theo múi giờ. Scheduler ghi run với khóa duy nhất theo lịch và thời điểm dự kiến. Chốt chính sách khi server bỏ lỡ nhiều mốc trước khi bật lịch thật. Phương án trong use case là chạy bù lần lượt.
- [ ] Triển khai xác minh callback và kiểm chữ ký trên body gốc tại `/webhooks/meta`. Chỉ xác nhận sau khi lưu bền vững. Bật trigger sau khi nhận sự kiện thử đúng Page, App và chủ đề. Loại bản gửi lại, lưu và phân loại tin đi, đối chiếu echo bot/nhân viên trước khi chặn kích hoạt trả lời, ghép sự kiện giao/đọc vào bằng chứng Messenger.

**Nghiệm thu.** Hai scheduler cùng xử lý một mốc chỉ tạo một run. Tạm dừng lịch rồi kiểm tra mốc tiếp theo. Workflow theo dõi nhận một run cho mỗi sự kiện. Tuyến trả lời gộp các tin trước mốc gửi theo hội thoại. Trạng thái giao/đọc cập nhật bằng chứng của đúng tin nhắn.

- [ ] Triển khai UC-10D–H và K từ cấu hình Page, hộp thư, hàng đợi, gửi thủ công đến dừng, báo web/Zalo và bật lại sau restart. Kiểm thử trên hai Page với bot và nhóm riêng, bao gồm echo chưa rõ tác giả, hai worker, mất phản hồi sau gửi và callback muộn.
- [ ] Triển khai UC-10I/J: điểm và nhận xét, bản sửa, tin nhân viên thực gửi, chủ Page duyệt đáp án mẫu, RAG cách ly từng agent và test không tác động hộp thư thật. Thử thu hồi từng quyền trước khi gửi, đánh giá hoặc chạy test.

## 8. Duyệt qua Zalo và tiếp tục đúng nội dung

Phạm vi UC-12. Áp dụng cho workflow thủ công, theo lịch và theo sự kiện.

- [ ] Cho người tạo workflow chọn người đủ quyền duyệt trên đích. Khi đến bước duyệt, lưu snapshot nội dung, đích, hash tệp, revision, hạn UTC và thông báo trong outbox cùng giao dịch. Đóng phiên, trả slot và gửi liên kết qua Zalo.
- [ ] Cho người được chỉ định đăng nhập, xem và quyết định. Kiểm mã, quyền, hạn và revision ngay khi ghi quyết định. Khi tiếp tục, worker lấy lại tài nguyên và kiểm tra điều kiện gửi. Nội dung thay đổi cần duyệt lại.
- [ ] Xử lý hết hạn, từ chối và gửi lại thông báo. Chốt trạng thái kết thúc của workflow tuyến tính khi nhánh bắt buộc bị từ chối. Use case đề xuất `cancelled`.

**Nghiệm thu.** Zalo xem trước link vẫn để yêu cầu ở trạng thái chờ. Thử sai tài khoản, link hết hạn và nội dung đã đổi. Khởi động lại worker lúc chờ rồi xác nhận hai lần với cùng quyết định chỉ tạo một tác động cho đúng bản đã duyệt.

## 9. Hoàn thiện vận hành và phục hồi

Phạm vi UC-14, UC-15. Đầu ra là lịch sử có thể truy vết và quy trình xử lý run bị gián đoạn.

- [ ] Hoàn thiện lịch sử, chi tiết run và tải bằng chứng qua API có kiểm quyền. Cho admin chỉnh giới hạn chạy đồng thời và hạn chờ duyệt. Áp dụng giới hạn slot mới từ lần nhận việc tiếp theo.
- [ ] Khi worker khởi động lại, đối chiếu lease, generation và tiến trình Windows trước khi thu hồi slot hoặc mở lại profile. Giữ snapshot, hạn duyệt và lịch sử của run cũ.
- [ ] Đưa bước đã gửi ra ngoài nhưng mất phản hồi vào `reconcile`. Đối chiếu ID và bằng chứng với dịch vụ đích. Chỉ thử lại khi xác định chưa tạo tác động hoặc thao tác có thể lặp an toàn.

**Nghiệm thu.** Hạ giới hạn khi nhiều run đang chạy, kiểm tra worker chỉ nhận lượt mới khi có slot. Dừng worker ngay sau khi gửi bài nhưng trước khi ghi phản hồi. Khi khôi phục, đối chiếu được bài đã gửi, không đăng lần hai và không cấp cùng profile cho hai tiến trình.

## 10. Nghiệm thu toàn hệ thống và bàn giao

- [ ] Triển khai đúng bản build, schema, adapter và model đã kiểm chứng lên máy đích. Chạy ví dụ xuyên suốt bằng hai tài nguyên riêng biệt. Worker mở profile A đọc mô tả sản phẩm, đóng phiên, agent soạn bài, người duyệt xác nhận qua Zalo, rồi worker đăng lên Page B. Đối chiếu ID bài, revision, nguồn và lịch sử mở/đóng profile.
- [ ] Chạy lại tiêu chí của 15 nhóm use case trên cấu hình bàn giao. Thử với quy mô mục tiêu khoảng 20 thành viên và 20 profile, ghi giới hạn song song đã thử cùng kết quả xếp hàng. Ghi rõ khả năng thực tế của từng CLI và các quyền Meta đã xác minh.
- [ ] Bàn giao cho admin cách khởi động/dừng ba dịch vụ, chỉnh Settings, đổi token, kiểm tra thông báo chưa gửi và đối soát run. Bàn giao quy trình sao lưu, khôi phục MySQL cùng vùng tệp và bí mật tương ứng, rồi thử khôi phục trên bản sao.

**Điều kiện kết thúc dự án.** Người vận hành tự chạy được workflow mẫu, tìm lại bằng chứng sau khi khởi động lại và xử lý được một run cần đối soát. Biên bản nghiệm thu ghi kết quả trên máy đích, quyết định cuối cho ba vấn đề còn mở ở giai đoạn 4, 7, 8 và người tiếp nhận vận hành.
