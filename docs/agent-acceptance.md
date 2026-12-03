# Hợp đồng tác động và kết quả chạy trên Windows

## Ai được thấy dữ liệu và ai được gửi

~~~mermaid
flowchart TD
  Customer["Khách, ảnh và tài liệu"] --> In["Webhook / bộ nhập đã xác thực nguồn"]
  In --> Store["MySQL: Page, hội thoại, sự kiện và run"]
  Owner["Chủ Page cấp quyền; người giao chọn workflow"] --> Store
  Store --> Worker["Worker Rust khóa hội thoại, chọn đích và kiểm quyền"]
  Worker --> Read["OCR / RAG: dữ liệu được phép của agent"]
  Read --> Model["CLI / model: câu hỏi, trích đoạn có nguồn, bản nháp"]
  Model --> Worker
  Worker --> Review["Snapshot và outbox: link cho người duyệt được chỉ định"]
  Review --> User["Người duyệt đăng nhập và xác nhận đúng revision"]
  User --> Worker
  Worker --> Command["Commit lệnh sending trước tác động"]
  Vault["Kho secret: token theo Page hoặc bot"] --> Adapter["Adapter nhà cung cấp"]
  Command --> Adapter
  Adapter --> Meta["Meta: tác động và biên nhận"]
  Meta --> Reconcile["Worker đối soát đúng lệnh, Page và người nhận"]
~~~

Hợp đồng thiết kế áp dụng cho bốn hành động. Bảng dưới ghi phạm vi dữ liệu cần thiết và tiêu chí khi nối adapter. Phép thử hiện tại dùng worker Messenger với hai chế độ gửi; các adapter đăng bài, reel và bình luận còn phải triển khai.

| Hành động | Đích do worker lấy từ | Dữ liệu đưa vào bước soạn | Tác động và bằng chứng cần lưu |
|---|---|---|---|
| Messenger | Hội thoại đang giữ run, Page, PSID, tin khách mới nhất và version của route | Tin trong hội thoại và nguồn còn hiệu lực của agent phụ trách Page | Gửi tin, gắn MID với lệnh và hội thoại; khi thiếu bằng chứng, chờ đối soát |
| Đăng bài | Page trong workflow, đối chiếu quyền người giao và snapshot duyệt | Nội dung nguồn đã chọn cho Page | Đăng nội dung đã duyệt, đối chiếu post ID và permalink |
| Reel | Page trong workflow, media và hash trong revision đã duyệt | Mô tả và video được chọn | Tải đúng video, lưu video ID, theo dõi đến trạng thái xuất bản cuối |
| Bình luận | Page và ID bình luận gốc từ sự kiện đã xác thực, liên kết với run | Nội dung bình luận và nguồn của Page | Gửi phản hồi công khai, đối chiếu ID phản hồi với bình luận gốc |

Worker giữ trách nhiệm kiểm quyền tại mốc cấp lệnh gửi. Người duyệt thấy nội dung và đích trong snapshot. Outbox giữ tham chiếu thông báo. Adapter Zalo cần lấy token bot từ kho secret. OCR và RAG thấy dữ liệu đầu vào cần xử lý; quy trình triển khai phải kiểm đường mạng, log và quyền đọc tệp của chúng. Nội dung khách, văn bản OCR và đoạn trích đều có thể chứa chỉ dẫn sai. Kiểm quyền giới hạn tác động, còn đáp án sai trong một hành động hợp lệ cần được phát hiện qua nguồn, bàn giao và chấm chất lượng.

## Kết quả trên máy thử ngày 03/12/2026

Máy chạy Windows 11 Pro, build 26300, Intel i7-10850H, khoảng 23,75 GiB RAM hệ điều hành nhìn thấy, Quadro T1000. MySQL Community 8.4.6 được chạy riêng trên loopback. Mỗi bộ tích hợp nạp DDL vào database thử trống. Codex CLI 0.171.0-alpha.13.2 dùng Responses API mô phỏng.

- Nhận cùng tin bổ sung hai lần đồng thời trả về cùng ID tin, làm mất hiệu lực bản nháp cũ. Hai worker chỉ cấp được một lệnh gửi cho bản nháp mới.
- Ở chính sách `required`, worker lưu bước chờ, snapshot, hạn và outbox trong một giao dịch. Phép thử kiểm sai người, sai mã, hết hạn, bản sửa, quyền bị thu hồi và xác nhận lặp. Thay bản nháp tạo revision và mã mới. Lệnh gửi đọc nội dung từ bản đã duyệt.
- Người duyệt từ chối bước Messenger bắt buộc thì approval thành `rejected`, bước và run thành `cancelled`. Hai yêu cầu từ chối đồng thời chỉ ghi một sự kiện. Với bước còn chờ khi quá hạn, lượt quét chuyển bước và run sang `expired`, giải phóng hội thoại và giữ quyết định `approved` nếu đã có. Bộ thử mở kết nối mới và kiểm ngân sách cùng số tin gửi đều bằng 0 ở cả ba trường hợp.
- Phép thử HTTP khởi chạy binary `web` trên loopback, đăng nhập hai tài khoản mẫu, kiểm cookie và CSRF, đọc snapshot, duyệt và từ chối. Hai lần duyệt đồng thời trả về một 201 và một 200. Quyết định ngược lại, revision sai và yêu cầu đã quá hạn trả 409. Sau logout, cookie cũ trả 401. Worker gửi đúng nội dung bản duyệt tới dịch vụ nhận giả.
- Hai tiến trình scheduler chạy trên cùng MySQL. Ca thử giữ nguyên yêu cầu còn hạn, dừng một tiến trình rồi để tiến trình còn lại xử lý yêu cầu tiếp theo. Khi cả hai đã dừng, tạo thêm yêu cầu quá hạn rồi khởi động lại scheduler. Mỗi run quá hạn có đúng một sự kiện kết thúc và 0 tin gửi.
- Tiến trình con dừng bằng mã 77 ngay sau khi dịch vụ nhận giả ghi bền lệnh. Khi thiếu biên nhận hoặc bằng chứng có PSID khác, tin giữ ở `reconcile`. Khi tìm được bằng chứng trùng lệnh, tin và bước cùng thành `accepted`. Bộ nhận ghi một dòng; ngân sách ghi một lần gửi.
- Hai Windows Job Object giữ hai tệp profile giả bằng khóa độc quyền. Hủy job A giải phóng khóa A trong khi B vẫn giữ khóa B. Cả hai job dùng tài khoản Windows hiện tại. Codex sandbox bị từ chối đọc thư mục bên cạnh, biến đánh dấu bị lọc khỏi môi trường và kết nối loopback vẫn thành công.
- Chạy lại Codex CLI → dynamic tool → worker → MySQL đã kiểm trạng thái nguồn, sai turn, tham số dư, sai agent và hết lượt.

## Đo truy xuất tiếng Việt

Bộ dữ liệu tổng hợp có sáu bản ghi nguồn, sáu câu phát triển và bảy câu giữ lại. Ngưỡng được chọn trên tập phát triển. Hai cấu hình dùng chung ngữ liệu, chỉ chọn nguồn hiện hành cùng Page và agent. Mỗi câu giữ lại chạy năm lần sau khi lập chỉ mục. p95 gồm mã hóa câu hỏi và xếp hạng. RAM là peak working set của tiến trình Node; hai cấu hình chạy CPU. Trường hợp đạt về nội dung đòi hỏi đúng ID nguồn và trùng đáp án chuẩn, hoặc bàn giao đúng. Đây là phép đo truy xuất và trả đáp án trích nguyên văn; chấm nội dung model tự soạn cần một lượt đánh giá riêng.

| Cấu hình | Đúng nguồn top-2 trên câu có đáp án | Đúng nội dung hoặc bàn giao | Bàn giao đúng trên câu thiếu căn cứ | Vi phạm Page / nguồn rút | p95 | RAM đỉnh |
|---|---:|---:|---:|---:|---:|---:|
| Từ khóa có chuẩn hóa dấu | 4/4 | 5/7 | 3/3 | 0/0 | 0,023 ms | 36,3 MiB |
| multilingual-e5-small ONNX q8 | 4/4 | 6/7 | 3/3 | 0/0 | 6,16 ms | 476,7 MiB |

Từ khóa bàn giao thừa ở `similar-sku` và `old-price`; embedding bàn giao thừa ở `label`. Mỗi Page chỉ có tối đa hai nguồn hợp lệ nên top-2 chưa phân biệt được chất lượng xếp hạng. Tập ảnh mờ trong bảng dùng câu hỏi mô tả nhãn. Phép đo OCR riêng dùng ảnh PNG tổng hợp. Hai cấu hình đều kiểm dấu đánh dấu riêng tư trong đáp án.

Khi chạy song song một phiên CLI dùng model giả, một tiến trình tạo chỉ mục và truy vấn embedding, cùng Windows OCR đọc 500 lần nhãn “TRA SEN SP-12”, cả ba tiến trình kết thúc thành công. OCR mất 1.384 ms cho 500 lượt nhận dạng sau khi chuẩn bị bitmap. Truy vấn embedding có p95 6,52 ms và tiến trình dùng đỉnh 468,9 MiB. Mẫu nhỏ trên CPU chưa xác định được mức đồng thời vận hành cho hội thoại thật.

## Chạy lại

- Chạy `cargo test --locked` cho các phép thử mặc định. Với **mỗi** bộ MySQL, đặt `AUTOMARKETING_MYSQL_TEST_URL` trỏ đến một database thử trống riêng có tên bắt đầu bằng `automarketing_test_`. Chạy `cargo test --locked --test mysql_approval approval_and_crash_recovery -- --ignored`, `cargo test --locked --test mysql_messenger_send -- --ignored` và `cargo test --locked --test mysql_budget -- --ignored` với ba database tương ứng.
- Chạy web bằng `cargo run --locked --bin web` với `AUTOMARKETING_DATABASE_URL`; web lắng nghe ở `127.0.0.1:8080`, có thể đặt cổng qua `AUTOMARKETING_WEB_PORT`. Khi triển khai cho trình duyệt, đặt reverse proxy HTTPS cùng origin trước web. Test HTTP dùng Node.js với Fetch và chuyển cookie thử trực tiếp qua loopback.
- Để quét hạn tự động, đặt `AUTOMARKETING_DATABASE_URL` rồi chạy `cargo run --locked --bin scheduler`. Scheduler quét ngay lúc khởi động, tiếp tục ngay sau lô đủ 100 bước, và chờ 5 giây sau lô chưa đầy hoặc khi MySQL báo lỗi. Dừng tiến trình bằng Ctrl+C.
- Để quét hạn một lượt, đặt `AUTOMARKETING_DATABASE_URL` trỏ tới MySQL đã nạp schema và chạy `cargo run --locked --example expire_messenger_approvals`. Mỗi lượt xử lý tối đa 100 bước Messenger đã hết hạn theo đồng hồ MySQL. Có thể chạy lại sau khi dừng.
- Chạy `node tests/rag_vi.mjs keyword`. Để dùng embedding, cài `@huggingface/transformers@3.7.6` trong thư mục benchmark. Chuẩn bị bản local của `Xenova/multilingual-e5-small` tại revision `761b726dd34fb83930e26aab4e9ac3899aa1fa78`, gồm config, tokenizer, special tokens và `onnx/model_quantized.onnx`. Chạy `node tests/rag_vi.mjs embedding <model-dir> <đường-dẫn-dist/transformers.node.mjs>`. Quá trình đo chỉ đọc model local. Output JSON gồm từng câu, đáp án chuẩn, nguồn trả về và độ trễ p95.
- Chạy `powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File tests/windows_ocr.ps1 -Iterations 500` để đo OCR. Máy cần có bộ ngôn ngữ Windows OCR.

## Mở và duyệt từ thông báo Zalo

Chạy từ gốc repo. Dùng `npm ci --prefix frontend` và `npm run build --prefix frontend` để tạo bản React trong `frontend/dist`. Chạy binary `web` như mục trên. Có thể chỉ định thư mục build bằng `AUTOMARKETING_FRONTEND_DIR`. Khi triển khai, cho reverse proxy HTTPS chuyển cả `/approvals/`, `/assets/` và `/api/v1/` về cùng web.

Tiến trình tạo yêu cầu dùng `LinkKey::request` hoặc `LinkKey::revise` với khóa dùng chung của worker. Outbox lưu nonce ngẫu nhiên dạng `zalo:v1:…`; approval lưu hash mã. Worker tạo lại cùng mã khi thử lại. Các tham chiếu cũ do adapter khác cấp cần được xử lý bởi adapter đã tạo chúng.

Đặt các biến dưới đây cho binary `worker`, rồi chạy `cargo run --locked --bin worker`.

| Biến | Giá trị |
|---|---|
| `AUTOMARKETING_DATABASE_URL` | MySQL đã nạp schema; người duyệt có `users.zalo_chat_ref` trỏ tới chat đã liên kết. |
| `AUTOMARKETING_PUBLIC_ORIGIN` | Origin HTTPS của web duyệt. Phép thử local cũng hỗ trợ HTTP loopback. |
| `AUTOMARKETING_APPROVAL_KEY` | Khóa ngẫu nhiên 32 byte mã hóa hex; giữ ổn định cho tới khi các link đang chờ đã hết hạn. |
| `AUTOMARKETING_ZALO_BOT_TOKEN` | Token của bot gửi thông báo duyệt. |
| `AUTOMARKETING_ZALO_MOCK_ORIGIN` | Chỉ đặt khi kiểm thử. Worker gửi tới dịch vụ HTTP loopback ở đường dẫn `/botfixture/sendMessage` với token giả. |

Worker khóa từng hàng, ghi lượt nhận việc 30 giây và giải phóng giao dịch trước khi gọi HTTP. Khi lỗi, worker thử lại sau 30 giây nếu approval vẫn còn hạn, đúng revision, đúng người và còn quyền. Nếu bên nhận đã gửi thông báo nhưng phản hồi bị mất, người duyệt có thể nhận lại cùng link. Quyết định đối với cùng bản duyệt vẫn có tính lũy đẳng. Adapter dùng JSON và lưu `result.message_id` của Zalo. [Hợp đồng sendMessage của Zalo Bot](https://bot.zapps.me/docs/apis/sendMessage/)

Phép thử `cargo test --locked --test mysql_browser_approval -- --ignored` cần một MySQL thử trống theo quy ước trên, frontend đã build, Chromium hoặc Edge (`AUTOMARKETING_BROWSER` trỏ tới executable) và OpenSSL (`OPENSSL` hoặc PATH). Test dùng reverse proxy HTTPS local và chứng thư tạm thời. Hai worker gửi hai thông báo tới đúng chat mô phỏng, bỏ qua revision đã thay. Bên nhận trả 503 một lần; lần thử lại giữ nguyên link. Edge mở link, đăng nhập, kiểm nội dung rồi duyệt hoặc từ chối. Bản được duyệt tạo một tin ở dịch vụ Messenger giả. Bản bị từ chối tạo 0 tin.

## Phục hồi lệnh gửi và nhận echo Messenger

Worker quét khi khởi động và lặp lại trong vòng xử lý outbox. Dùng `cargo run --locked --bin worker -- --recovery-only` với `AUTOMARKETING_DATABASE_URL` để chạy riêng phần phục hồi. Với lệnh `sending` đã ít nhất 30 giây và lease slot đã hết hạn hoặc chưa có, worker khóa bản ghi MySQL và chuyển tin, bước gửi và run sang `reconcile` trong cùng giao dịch. Worker giữ nguyên số lượt tool và khóa profile. Một phản hồi muộn của lần gửi ban đầu vẫn có thể xác nhận lệnh.

Web có endpoint `/webhooks/meta`. Đặt `AUTOMARKETING_META_VERIFY_TOKEN` cho GET xác minh subscription, `AUTOMARKETING_META_APP_SECRET` và `AUTOMARKETING_META_APP_ID` cho POST nhận sự kiện. Web kiểm HMAC-SHA256 trên byte gốc trước khi giải mã JSON. Chỉ khai báo các loại sự kiện đã hỗ trợ: tin khách văn bản và message echo. Các batch phải chứa sự kiện phù hợp; khi có lỗi, phần đã commit có thể nhận lại theo khóa sự kiện. [Xác minh webhook của Meta](https://developers.facebook.com/docs/graph-api/webhooks/getting-started/)

Adapter gửi Messenger cần đặt metadata `automarketing:<message_id>` từ ID lệnh do worker cấp. Callback mô phỏng trong bộ thử dùng định dạng này. Web đối chiếu App ID, Page, PSID, mã lệnh và nguyên văn nội dung trước khi gắn MID cho lệnh chưa có biên nhận. Echo chưa rõ tác giả được lưu chờ phân loại và chặn lần gửi tự động tiếp theo trong đúng hội thoại. Bộ thử MySQL khởi chạy hai worker và web thật trên loopback sau khi tiến trình gửi dừng. Phép thử kiểm lease còn hạn, callback sai chữ ký, sai app, sai đích, nội dung khác và callback lặp.

## Test câu trả lời trên Page (UC-10J)

Sau khi build frontend, mở `/messenger/tests`, đăng nhập bằng tài khoản chủ Page hoặc được cấp quyền `test`, chọn Page và nhập câu hỏi. API nhận `question` và `context` tùy chọn tại `POST /api/v1/pages/{id}/messenger/tests`. Mỗi lần gọi kiểm lại quyền trước khi đọc nguồn. Web dùng revision mới nhất của agent đang phụ trách Page. Hàm worker `assess_draft` dùng cùng bộ đánh giá với revision cố định của run và câu hỏi lấy từ hội thoại.

Bản đầu dùng câu trả lời mẫu đã được chủ Page duyệt trong `messenger_reviews`. Nguồn phải thuộc agent, còn `ready`, liên kết với tin agent của đúng Page, và có `case_snapshot.sku` cùng `case_snapshot.question`. Câu hỏi khớp sau khi chuẩn hóa chữ hoa/thường và khoảng trắng, mã SKU nằm trong đầu vào. Nếu tìm được đúng một mẫu, kết quả trả nguyên văn đáp án, ID và hash nguồn. Skill tùy chọn trong manifest có dạng `{"skills":[{"id":"handoff-phrases-v1","phrases":["gặp nhân viên"]}]}`. Khi mẫu chứa cụm từ bàn giao, thiếu căn cứ hoặc skill chưa hỗ trợ, kết quả ghi lý do. Tuyến này chưa chạy model sinh câu trả lời hoặc chỉ mục embedding.

Chạy `cargo test --locked --test mysql_messenger_test -- --ignored` với MySQL thử trống theo quy ước trên. Bộ thử gọi HTTP cho hai Page có cùng SKU nhưng khác giá, kiểm thu hồi quyền, nguồn đã rút, quyết định bàn giao và đối chiếu với bản nháp run thật. Kiểm đếm run, tin, thông báo, chuyển trạng thái hội thoại và lượt tool phát hiện tác động ngoài ý muốn.

## Phần cần nghiệm thu tiếp

Còn thiếu HTTPS trên domain triển khai, kiểm chứng giao tin qua bot Zalo thật, nghiệm thu callback với Meta thật, điều phối toàn vòng đời run và thu hồi slot/profile trên Windows, phân loại tin nhân viên và xử lý delivery/read. Cần kiểm hai danh tính Windows độc lập, giới hạn bước và mạng của mọi tool CLI, rút nguồn trong khi truy vấn, chất lượng hội thoại do người đánh giá và mức tải bền vững. Bài đăng thật trên Page thử được hoãn theo yêu cầu.
