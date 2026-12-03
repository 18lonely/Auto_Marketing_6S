# Lộ trình triển khai AutoMarketing

Đối chiếu ngày 03/12/2026 trên mã nguồn `fef00de`. Mốc dùng thử đầu tiên vẫn là một bài đăng thủ công trên Page thử ở cuối giai đoạn 3. Mục tiêu bàn giao là một Windows Server cho khoảng 20 thành viên và 20 profile.

Ô [x] ghi phần đã kiểm trong môi trường nêu kèm. Ô [ ] ghi phần còn phải triển khai hoặc nghiệm thu. Kết quả MySQL, trình duyệt, Codex và model cục bộ dưới đây lấy từ [biên bản kiểm chứng trên Windows 11](agent-acceptance.md). Trong lượt rà soát này, `cargo test --locked` đạt 9 test mặc định và benchmark từ khóa đạt 4/4 câu có nguồn chuẩn trong top-2, 5/7 quyết định đúng, 3/3 ca thiếu căn cứ được bàn giao.

## Đối chiếu cấu trúc và hợp đồng thiết kế

| Phạm vi | Hiện có trong repo | Khoảng trống so với thiết kế |
| --- | --- | --- |
| Giao diện và REST | [Router Axum](../src/web.rs) phục vụ assets, trang duyệt, trang test Messenger, API phiên, duyệt, chọn Page test, chạy test và callback Meta. [React](../frontend/src/main.jsx) dùng các tuyến này. | Các trang quản trị, tạo workflow, lịch, lịch sử, Settings và WebSocket trong [hợp đồng REST](rest-api.md) còn thiếu. Chưa có cấu hình proxy Vite cho môi trường phát triển như cây đề xuất. |
| Tiến trình và module | [Ba binary](../src/bin) đã có. Logic dùng chung nằm ở `src/messenger/`, `src/cli/`, `src/web/`, `src/storage/` và `src/zalo.rs`. | Cây trong [cấu trúc dự án](project-structure.md) là bố cục đích. Session, Zalo và giám sát CLI đã có dưới tên khác. Phần thiếu về chức năng gồm điều phối workflow/slot/profile, quản trị agent, browser, mail và pipeline Python RAG. |
| Dữ liệu | [DDL](schema.mysql.sql) và [ERD](erd.md) bao phủ tài khoản, quyền, revision, run, bước, sự kiện, lease, hộp thư và outbox. Các fixture MySQL tạo được trạng thái trung gian để thử độc lập. | Cần migration phiên bản, vùng tệp có ACL, kho secret, sao lưu và diễn tập khôi phục. Có bảng hoặc dữ liệu fixture chưa đủ để nghiệm thu API tạo và vận hành tài nguyên. |
| Bằng chứng | [Tests](../tests) chứa harness SQLite, bộ MySQL, hồi quy tiếng Việt, thử HTTP/trình duyệt và tiến trình Windows. [Examples](../examples) chứa phép thử sandbox, dynamic tool và quét hạn một lượt. | [README](../README.md) còn mô tả repo ở mức tài liệu và DDL. Sơ đồ run/WebSocket ở đó mô tả luồng đích. Khi xét từng mốc, dùng entry point thực tế và điều kiện nghiệm thu của [kiến trúc](../architectures.md) cùng [15 nhóm use case](use-cases.md). |

## Điều kiện trước mốc 3 và trước khi mở tự động hóa

1. **Hợp đồng quyền và dữ liệu.** [Sơ đồ và bảng bốn hành động](agent-acceptance.md) xác định chủ Page cấp quyền, người giao chọn workflow, worker chọn đích và chế độ duyệt từ cấu hình. Với Messenger, worker lấy Page và PSID từ hội thoại của run. OCR/RAG và model nhận dữ liệu có nguồn để tra cứu, soạn hoặc đề nghị bàn giao. Adapter giữ secret và thực hiện lệnh đã được worker cấp. Harness đã kiểm chỉ dẫn trong tin, OCR và nguồn truy xuất, sai hành động, sai người nhận, bản duyệt cũ và một lần gửi hợp lệ. Ba hành động còn lại phải có cùng phép thử trước tác động. Câu trả lời đúng đích nhưng sai nghiệp vụ được chấm riêng theo dữ kiện, nguồn và quyết định bàn giao.
2. **Lát cắt ưu tiên trên Windows.** Nối callback tin đầu của Page A → tạo run có revision cố định → worker nhận lease, tra nguồn A, soạn hoặc bàn giao → kiểm lại quyền → dịch vụ Messenger giả nhận đúng người. [Worker](../src/bin/worker.rs) đã tạo run từ tin đầu, nhận bước chuẩn bị đầu vào và xếp bước soạn nháp. [Bài thử hai worker](../tests/mysql_messenger_admission.rs) kiểm webhook lặp và thay đổi quyền hoặc tuyến. [Bài thử thực thi](../tests/mysql_messenger_executor.rs) đã chạy qua slot, đánh giá nguồn bằng E5/Qwen cục bộ, bàn giao, duyệt và gửi qua bộ nhận Messenger giả. Phần còn lại của mốc này gồm cô lập workspace CLI và kiểm chứng vận hành trên máy đích. Dùng một CLI, hai agent và hai Page giả. Nghiệm thu qua entry point dịch vụ, không cài sẵn run đang chạy trong fixture. Chạy hai run với workspace riêng, hủy một run, thu hồi quyền khi chờ duyệt, dừng worker sau khi bên nhận ghi lệnh rồi khởi động lại. Đối chiếu revision, checkpoint, số tác động (một cho lệnh hợp lệ, không cho lệnh bị chặn), process con, khóa profile và dữ liệu mỗi agent đọc được.
3. **Chất lượng RAG tiếng Việt.** Đã so từ khóa và embedding trên cùng tập tổng hợp. UC-10J đã dùng E5 và Qwen cục bộ qua HTTP. Sau lần sửa quyết định bàn giao, ba lượt mỗi câu đạt 7/7 và 6/6 trên hai tập hồi quy, 4/4 trên tập giữ riêng, p95 toàn tuyến lần lượt 2,08 / 2,10 / 2,18 giây. Có 0 vi phạm Page, agent hoặc phiên bản nguồn trong 51 lượt. Mỗi Page có tối đa hai nguồn hợp lệ nên top-2 còn ít giá trị phân biệt. Bổ sung nguồn cạnh tranh, ảnh nhãn mờ thật đã khử định danh, ca nhân viên sửa và rút nguồn trong khi truy vấn chỉ mục mới. Giữ tập chưa dùng để chỉnh cấu hình. Báo cùng bảng top-k đúng phiên bản, dữ kiện có căn cứ, lộ dữ liệu khách, bàn giao, p95 và RAM/VRAM theo thiết bị. Chốt ngưỡng với người nghiệp vụ sau số đo trên máy đích, giữ yêu cầu 0 vi phạm Page/nguồn đã rút. [Dữ liệu và kết quả từng cấu hình](agent-acceptance.md)
4. **Hồi quy trước khi bật lịch/webhook tự động.** Dùng đồng hồ điều khiển được và dịch vụ giả cho ba nhóm quyền, chất lượng, phục hồi. Chạy lại qua tuyến sản phẩm với webhook lặp, nhân viên tiếp quản, mất phản hồi và test UC-10J. So đích, nguồn, trạng thái và số lần gửi với kết quả kỳ vọng, gồm 0 tác động ở chế độ test. Chấm tiếng Việt bởi nhân viên, lặp ca phụ thuộc model và lưu chênh lệch từng ca theo CLI/model/skill/chỉ mục. Đã có lần chạy hỗn hợp CLI dùng model giả, OCR và lập chỉ mục trên Windows 11. Cần đo chat, OCR và lập chỉ mục đồng thời trên Windows Server để chọn giới hạn slot.

## 1. Dựng nền tảng trên Windows Server

- [x] Build ba binary Rust và giao diện React/Vite. Trang duyệt đã chạy qua reverse proxy HTTPS cục bộ trong bộ thử trình duyệt.
- [ ] Triển khai ba dịch vụ trên Windows Server. Kiểm tra DNS và TLS trên domain dự kiến nhận webhook và mở liên kết duyệt.
- [x] Nạp DDL trên MySQL 8.4.6 trong bộ thử. DDL khởi tạo một slot và đặt hạn duyệt mặc định 30 phút.
- [ ] Khởi tạo database trên máy đích, đặt UTC cho từng kết nối và quản lý thay đổi tiếp theo bằng migration có phiên bản. Kiểm tra Settings ban đầu có một slot chạy và hạn duyệt 30 phút.
- [ ] Tạo vùng dữ liệu ngoài repo cho agent, profile, kết quả và bí mật. Cấu hình tài khoản Windows và ACL để tiến trình chạy mã thành viên tách khỏi dịch vụ giữ token, phiên CLI và kết nối MySQL.

**Nghiệm thu.** Từ máy khách mở được ứng dụng qua HTTPS và tải lại một URL React. Trên server, khởi động lại riêng từng binary, đọc lại được Settings từ MySQL và xác nhận tài khoản chạy mã thành viên bị từ chối khi đọc kho bí mật.

## 2. Mời thành viên và xác thực phiên

Phạm vi UC-01, UC-02. Đầu ra là tài khoản thật có thể đăng nhập để thử các luồng sau.

- [ ] Cho admin gửi và gửi lại lời mời qua Gmail SMTP. Băm mã mời, lưu hạn UTC, thu hồi mã cũ khi gửi lại và kiểm tra hạn trong giao dịch kích hoạt.
- [x] Đăng nhập tại trang duyệt/test, lấy phiên, dùng cookie HttpOnly/Secure và kiểm CSRF. Bộ thử HTTP xác nhận cookie cũ trả 401 sau đăng xuất.
- [ ] Nối trang kích hoạt và kiểm luồng trở về URL cùng quyền đọc/ghi trên các màn hình mới.

**Nghiệm thu.** Gửi thư đến hộp thư thử. Hai yêu cầu kích hoạt đồng thời chỉ tạo một tài khoản. Mã hết hạn và mã đã thu hồi đều bị từ chối. Đăng xuất ở tab thứ nhất rồi đọc lại dữ liệu ở tab thứ hai phải nhận `401`.

## 3. Chạy một workflow thủ công từ đầu đến cuối

Phạm vi đầu tiên của UC-04, UC-06, UC-08, UC-11, UC-13 và UC-14. Dùng một thành viên, một agent có adapter CLI đã chạy thử trong phiên Windows của dịch vụ và một Page thử nghiệm thuộc thành viên đó.

- [ ] Test token bằng yêu cầu chỉ đọc, đối chiếu Page ID, lưu tham chiếu bí mật. Tạo revision agent đầu tiên và form chọn agent, Page, prompt. Chọn đăng bài văn bản được phép thực hiện ngay cho lần thử này.
- [ ] Tách thao tác lưu workflow và tạo run. Ghi snapshot cùng khóa chống trùng trong MySQL trước khi trả `201`. Worker nhận slot, gọi CLI lập kế hoạch, kiểm quyền trước khi gửi bài qua API Meta và ghi ID bài làm bằng chứng.
- [ ] Bổ sung lưu trữ lệnh theo run và sự kiện theo Page. Nối WebSocket với MySQL và Redis Pub/Sub cho lịch sử task, tin nhắn và bàn giao. Kiểm tra đọc bù khi rớt mạng hoặc mất tín hiệu Redis.
- [ ] Dùng CLI thật để kiểm tra plan và đoạn trả lời xuất hiện trước khi run kết thúc. Gửi chỉ dẫn vào đúng phiên, thử gửi trùng ID, mất lease và CLI thiếu khả năng nhận input.

**Nghiệm thu.** Gửi lại cùng yêu cầu sau khi mất phản hồi phải nhận đúng run cũ và chỉ có một bài trên Page thử. Đóng tab trong lúc chạy rồi mở lại vẫn thấy ID bài. Nếu worker ghi sự kiện giữa lúc tải snapshot và mở WebSocket, giao diện vẫn hiển thị đủ sự kiện theo thứ tự.

## 4. Quản lý Page, profile và quyền dùng chung

Phạm vi UC-03 đến UC-05 và phần điều phối tài nguyên của UC-11.

- [ ] Hoàn thiện màn hình thêm và đổi token Page. Gắn kết quả Test với đúng token, chỉ thay token khi Page ID khớp, giữ lịch gắn với Page và đánh giá lại quyền hành động cùng trạng thái webhook khi đổi App.
- [ ] Cho phép tạo profile từ web, lưu tham chiếu credential và thư mục Chrome riêng. Chốt với chủ dự án việc cho phép chuyển khóa TOTP dài hạn đến 2fa.live trước khi bật luồng OTP đó. Khi gặp yêu cầu xác minh bổ sung, dừng lượt và trả lỗi đã lọc.
- [ ] Cấp và thu hồi riêng từng quyền `view`, `run`, `configure`, `approve`, `share` trên từng tài nguyên và `reply`, `rate`, `test` riêng trên Page. Worker kiểm quyền khi nhận việc, trước mỗi bước và khi đang giữ phiên. Ghi giờ mở/đóng và chỉ trả lease profile sau khi xác nhận trình duyệt đã đóng.

**Nghiệm thu.** Hai thành viên chạy cùng profile được xếp hàng. Thu hồi quyền của người đang giữ làm đóng phiên, thu hồi quyền của người đang chờ làm chặn bước. Sau khi reboot, mở lại hai profile và đối chiếu đúng phiên của từng profile. Thử token hết hạn và token khác Page, kiểm tra cấu hình cũ vẫn dùng được nếu đổi token thất bại.

## 5. Hoàn thiện agent, công cụ và kho kiến thức riêng

Phạm vi UC-06, UC-07 và hủy run trong UC-11.

- [x] Codex CLI thật đã gọi dynamic tool đọc trạng thái nguồn qua worker/MySQL với Responses API giả. Ngân sách tool chịu được restart và tranh lượt cuối. Windows Job Object đã kiểm timeout, hủy cây tiến trình và giải phóng đúng khóa profile giả.
- [ ] Kiểm hai tài khoản Windows riêng, ACL credential, mạng (sandbox hiện kết nối được loopback), log, giới hạn bước và tool tích hợp sẵn. Thử từng phiên bản Antigravity, Codex và Claude trong tài khoản dịch vụ. Ghi khả năng chạy tự động, chọn model, phát tiến độ, truyền cấu hình và hủy. Chỉ hiện tùy chọn đã xác minh. Mỗi lần sửa model, mức suy luận, skill, tool hoặc MCP tạo revision mới.
- [ ] Cho phép ghi đè model theo run, lưu cấu hình thực tế và workspace riêng. Với adapter hỗ trợ hủy, trả `202`, dừng cây tiến trình, dọn phiên rồi ghi trạng thái kết thúc.
- [ ] Cho từng agent nhận văn bản, ảnh và thư mục upload. Worker giao Python/RAG-Anything xử lý OCR, mô tả ảnh, embedding, lập chỉ mục và truy vấn trên server. Lưu phiên bản tệp và dẫn nguồn cho kết quả. Khi thiếu model cục bộ, giữ nguồn để xử lý lại.

**Nghiệm thu.** Chạy hai agent chung tài khoản CLI với model khác nhau, đối chiếu lịch sử và quyền truy cập tệp. Chặn Internet của tiến trình RAG, tìm cùng ảnh bằng chữ trên nhãn và mô tả “bao bì màu đỏ”. Cả hai truy vấn phải dẫn về đúng ảnh, còn agent khác không đọc được nguồn này.

## 6. Hoàn thiện bốn hành động trên Fanpage

Phạm vi UC-13. Mở rộng từ bước đăng bài đã chạy được ở giai đoạn 3. Bộ chọn hiển thị khả năng của từng Page và lý do khóa. Worker kiểm lại quyền ứng dụng, quyền Meta và điều kiện gửi ngay trước mỗi tác động.

| Hành động cần nghiệm thu | Bằng chứng để nghiệm thu trên Page thử |
| --- | --- |
| Đăng bài văn bản hoặc liên kết | Đối chiếu ID bài với bài đã đăng, lưu permalink khi lấy được. |
| Đăng reel | Lưu video ID, theo dõi đến trạng thái xuất bản cuối. Thử một reel xử lý thất bại và kiểm tra bước báo lỗi. |
| Trả lời công khai bình luận | Đối chiếu ID phản hồi với đúng ID bình luận gốc. |
| Trả lời Messenger | Lưu message ID khi Meta tiếp nhận. Bổ sung trạng thái giao/đọc khi nhận sự kiện tương ứng ở giai đoạn 7. |

- [x] Messenger đã kiểm gửi ngay và gửi đúng revision đã duyệt trên MySQL với bên nhận giả. Worker khóa hội thoại và kiểm route, tin mới nhất, quyền, cửa sổ gửi cùng chính sách trước khi commit lệnh và lượt tool.
- [ ] Nối adapter gửi Meta và chạy bốn hành động trên Page thử. Đăng bài, reel và trả lời bình luận hiện có hợp đồng đích và bằng chứng trong tài liệu.

**Nghiệm thu.** Chạy cả bốn hành động và mở bằng chứng từ trang run. Thử Page thiếu quyền, token hết hạn và hội thoại hết cửa sổ gửi. Giao diện hiển thị nguyên nhân, log và bằng chứng đã lọc bí mật.

## 7. Kích hoạt bằng lịch và webhook

Phạm vi UC-09, UC-10. Cả hai nguồn dùng lại cơ chế snapshot, hàng đợi và lịch sử của run thủ công.

- [ ] Cho tạo, sửa, tạm dừng lịch theo múi giờ. Scheduler ghi run với khóa duy nhất theo lịch và thời điểm dự kiến. Chốt chính sách khi server bỏ lỡ nhiều mốc trước khi bật lịch thật. Phương án trong use case là chạy bù lần lượt.
- [x] Callback Messenger kiểm chữ ký trên body gốc, lưu tin văn bản, echo và biên nhận giao/đọc. Bộ thử dùng callback ký trên loopback, kiểm phát lại và ghép biên nhận đến muộn. Echo chưa rõ tác giả chặn gửi tự động ở đúng hội thoại.
- [ ] Xác minh subscription thật theo Page/App/chủ đề, bổ sung bình luận, phân loại echo nhân viên và tạo run cho sự kiện chờ. Kiểm delivery/read trên Page thử.

**Nghiệm thu.** Hai scheduler cùng xử lý một mốc chỉ tạo một run. Tạm dừng lịch rồi kiểm tra mốc tiếp theo. Workflow theo dõi nhận một run cho mỗi sự kiện. Tuyến trả lời gộp các tin trước mốc gửi theo hội thoại. Trạng thái giao/đọc cập nhật bằng chứng của đúng tin nhắn.

- [ ] Triển khai UC-10D–H và K từ cấu hình Page, hộp thư, hàng đợi, gửi thủ công đến dừng, báo web/Zalo và bật lại sau restart. Kiểm thử trên hai Page với bot và nhóm riêng, bao gồm echo chưa rõ tác giả, hai worker, mất phản hồi sau gửi và callback muộn.
- [x] UC-10J có trang test và API kiểm quyền theo Page, dùng chung logic đánh giá với bản nháp worker, đối chiếu lại quyền và nguồn sau suy luận. Bộ thử kiểm 0 run, tin và thông báo mới.
- [ ] Hoàn thiện UC-10I và nối vào UC-10J, gồm điểm và nhận xét, bản sửa, tin nhân viên thực gửi, chủ Page duyệt đáp án mẫu, RAG cách ly từng agent và test không tác động hộp thư thật. Thử thu hồi từng quyền trước khi gửi, đánh giá hoặc chạy test.

## 8. Duyệt qua Zalo và tiếp tục đúng nội dung

Phạm vi UC-12. Áp dụng cho workflow thủ công, theo lịch và theo sự kiện.

- [x] Nhánh Messenger lưu snapshot, revision, hạn và outbox trong một giao dịch. Worker gửi link bằng adapter Zalo. Bộ thử Edge qua HTTPS local kiểm thử lại thông báo cùng link, duyệt đúng nội dung và từ chối với 0 tin gửi. Scheduler quét hết hạn kể cả sau restart.
- [ ] Cho người tạo workflow chọn người đủ quyền duyệt trên đích. Mở rộng snapshot cho media/hash tệp, đóng phiên và trả slot. Nghiệm thu thông báo bằng bot Zalo thật.
- [x] API duyệt Messenger kiểm người, quyền, mã, hạn và revision. Thay bản nháp cần mã mới, gửi lại cùng quyết định cho cùng kết quả.
- [ ] Nối việc nhận lại slot và tiếp tục đúng bước đã duyệt vào vòng nhận run chung.
- [ ] Mở rộng xử lý hết hạn, từ chối và gửi lại thông báo sang các hành động còn lại. Nhánh Messenger đã dùng `cancelled` khi từ chối. Chốt trạng thái kết thúc của workflow tuyến tính khi nhánh bắt buộc bị từ chối. Use case đề xuất `cancelled`.

**Nghiệm thu.** Zalo xem trước link vẫn để yêu cầu ở trạng thái chờ. Thử sai tài khoản, link hết hạn và nội dung đã đổi. Khởi động lại worker lúc chờ rồi xác nhận hai lần với cùng quyết định chỉ tạo một tác động cho đúng bản đã duyệt.

## 9. Hoàn thiện vận hành và phục hồi

Phạm vi UC-14, UC-15. Đầu ra là lịch sử có thể truy vết và quy trình xử lý run bị gián đoạn.

- [ ] Hoàn thiện lịch sử, chi tiết run và tải bằng chứng qua API có kiểm quyền. Cho admin chỉnh giới hạn chạy đồng thời và hạn chờ duyệt. Áp dụng giới hạn slot mới từ lần nhận việc tiếp theo.
- [ ] Khi worker khởi động lại, đối chiếu lease, generation và tiến trình Windows trước khi thu hồi slot hoặc mở lại profile. Giữ snapshot, hạn duyệt và lịch sử của run cũ.
- [x] Vòng phục hồi Messenger trong worker chuyển lệnh gửi gián đoạn đủ điều kiện sang `reconcile`, đối chiếu biên nhận và giữ chờ khi thiếu bằng chứng. Bộ thử dừng sau khi bên nhận ghi lệnh và xác nhận đúng một tác động.
- [ ] Mở rộng sang các hành động Page còn lại. Đưa bước đã gửi ra ngoài nhưng mất phản hồi vào `reconcile`. Đối chiếu ID và bằng chứng với dịch vụ đích. Chỉ thử lại khi xác định chưa tạo tác động hoặc thao tác có thể lặp an toàn.

**Nghiệm thu.** Hạ giới hạn khi nhiều run đang chạy, kiểm tra worker chỉ nhận lượt mới khi có slot. Dừng worker ngay sau khi gửi bài nhưng trước khi ghi phản hồi. Khi khôi phục, đối chiếu được bài đã gửi, không đăng lần hai và không cấp cùng profile cho hai tiến trình.

## 10. Nghiệm thu toàn hệ thống và bàn giao

- [ ] Triển khai đúng bản build, schema, adapter và model đã kiểm chứng lên máy đích. Chạy ví dụ xuyên suốt bằng hai tài nguyên riêng biệt. Worker mở profile A đọc mô tả sản phẩm, đóng phiên, agent soạn bài, người duyệt xác nhận qua Zalo, rồi worker đăng lên Page B. Đối chiếu ID bài, revision, nguồn và lịch sử mở/đóng profile.
- [ ] Chạy lại tiêu chí của 15 nhóm use case trên cấu hình bàn giao. Thử với quy mô mục tiêu khoảng 20 thành viên và 20 profile, ghi giới hạn song song đã thử cùng kết quả xếp hàng. Ghi rõ khả năng thực tế của từng CLI và các quyền Meta đã xác minh.
- [ ] Bàn giao cho admin cách khởi động/dừng ba dịch vụ, chỉnh Settings, đổi token, kiểm tra thông báo chưa gửi và đối soát run. Bàn giao quy trình sao lưu, khôi phục MySQL cùng vùng tệp và bí mật tương ứng, rồi thử khôi phục trên bản sao.

**Điều kiện kết thúc dự án.** Người vận hành tự chạy được workflow mẫu, tìm lại bằng chứng sau khi khởi động lại và xử lý được một run cần đối soát. Biên bản nghiệm thu ghi kết quả trên máy đích, quyết định cuối về khóa TOTP (UC-03C), chạy bù lịch (UC-09B), mở trường sửa câu sai (UC-10I) và trạng thái khi từ chối nhánh bắt buộc (UC-12B) và người tiếp nhận vận hành.
