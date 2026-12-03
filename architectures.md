# Kiến trúc AutoMarketing

Thiết kế ngày 03/12/2026 cho một Windows Server. Tài liệu ghi nhận phạm vi đã thống nhất và phương án triển khai đề xuất. Các điều kiện nghiệm thu ở cuối tài liệu dùng để kiểm chứng trên máy đích.

## Yêu cầu đã chốt

- Webapp Rust, MySQL, một Windows Server phục vụ khoảng 20 thành viên và quản lý khoảng 20 profile. Người dùng chỉ tạo profile mới từ webapp. Phần mềm stealth-browser cài trên server quản lý vòng đời trình duyệt. Quản trị viên chỉnh giới hạn task chạy đồng thời trong Settings.
- Profile và fanpage là hai tài nguyên có chủ sở hữu và quyền chia sẻ riêng. Mỗi thành viên tạo được nhiều agent. Mỗi agent có thư mục, CLI, model, skill, tool, MCP và kho kiến thức riêng.
- Người dùng chọn agent, tài nguyên và prompt. Agent tự lập kế hoạch. Webapp hiển thị tiến độ theo thời gian thực, lỗi và bằng chứng kết quả. Task chạy thủ công, theo lịch hoặc theo sự kiện bình luận/tin nhắn.
- Mỗi task có thể cho phép thực hiện ngay hoặc dừng ở nhánh cần duyệt. Zalo bot thông báo cho người duyệt. Thời gian chờ mặc định 30 phút và có thể cấu hình.

## Danh mục hành động cho màn hình tạo task

Đối chiếu bốn yêu cầu với tài liệu Meta Developers. Cả bốn có API chính thức cho Facebook Page. Cả bốn hành động dùng Page access token qua API chính thức. Profile trình duyệt chỉ xuất hiện trong bộ chọn khi workflow có bước cần trình duyệt. Quyền trên webapp và quyền Meta của Page đều phải còn hiệu lực khi gửi.

| Hành động | API và điều kiện cần kiểm tra | Bằng chứng hiển thị |
| --- | --- | --- |
| Đăng bài văn bản hoặc liên kết | Gọi `POST /{page-id}/feed` với quyền đăng bài trên Page, gồm `pages_manage_posts`. Bài ảnh và video dùng luồng media tương ứng. [Pages API – Posts](https://developers.facebook.com/docs/pages-api/posts/) | ID bài đã đăng, liên kết khi lấy được |
| Đăng reel | Mở phiên qua `/{page-id}/video_reels`, tải tệp lên, yêu cầu xuất bản rồi kiểm tra trạng thái. Meta liệt kê `CREATE_CONTENT`, `pages_show_list`, `pages_read_engagement` và `pages_manage_posts`. [Reels Publishing API](https://developers.facebook.com/docs/video-api/guides/reels-publishing/) | Video ID cùng trạng thái xuất bản cuối |
| Trả lời công khai một bình luận | Gọi `POST /{comment-id}/comments`. Kiểm tra `can_comment`, tác vụ Page `MODERATE` và quyền `pages_manage_engagement`. [Object Comments](https://developers.facebook.com/docs/graph-api/reference/object/comments/) | ID bình luận gốc và ID phản hồi |
| Trả lời tin nhắn Messenger | Gọi `POST /{page-id}/messages` với PSID người nhận, Page token, `pages_messaging` và điều kiện gửi tại thời điểm thực hiện. Cửa sổ tiêu chuẩn thường là 24 giờ, có trường hợp riêng theo điểm bắt đầu hội thoại. [Messenger Send Messages](https://developers.facebook.com/docs/messenger-platform/send-messages/) | Message ID xác nhận Meta tiếp nhận. Trạng thái giao/đọc cần sự kiện tương ứng |

Bộ chọn hiển thị hành động khả dụng theo Page và lý do khóa, chẳng hạn thiếu quyền hoặc hết cửa sổ trả lời. Khi Meta từ chối, lưu lỗi đã lọc bí mật và hướng xử lý. Việc hỗ trợ trong tài liệu chưa xác nhận App thực tế đã được cấp quyền. Màn hình thêm Page có hai ô Tên Fanpage và Page token, cùng nút **Test**. Đề xuất Test thực hiện yêu cầu chỉ đọc, xác định Page ID và tên chính thức từ Meta, hiển thị tên để đối chiếu và ghi thời điểm kiểm tra. Phân biệt token hợp lệ, quyền của từng hành động và trạng thái đăng ký webhook. Hiển thị “chưa xác minh” nếu thiếu dữ liệu. Nhận Page token được cấp qua Meta App của dự án hoặc token thành viên đã có. Ghi nhận App nguồn khi xác minh được. Chỉ kích hoạt trigger bình luận và Messenger sau khi kiểm tra Page thực sự nhận sự kiện qua App đã cấu hình. [Meta Developers](https://developers.facebook.com/docs/)

Khi đổi token, kiểm tra lại ID trước khi gắn vào Page đang có lịch chạy.

## Luồng REST API đề xuất

![Kiến trúc triển khai mục tiêu](docs/deployment.svg)

React đọc snapshot và gửi các thao tác quản trị qua REST cùng origin. Để theo dõi run hoặc hộp thư một Page, React mở WebSocket bảo mật đến Axum và đăng ký từ con trỏ cuối. Scheduler tiếp tục tạo run đến hạn trong MySQL. Worker giữ lease và phiên CLI ngay cả khi người dùng đóng tab.

- **Từ CLI đến lịch sử.** Adapter đọc kế hoạch công khai, phần trả lời và kết quả công cụ được phép hiển thị trong khi tiến trình chạy. Worker lọc bí mật, gom các đoạn văn bản ngắn và ghi `run_events` theo `seq` cùng trạng thái liên quan trong một giao dịch. Sau commit, worker báo Redis để Axum đọc phần mới từ MySQL và đẩy qua WebSocket.
- **Từ người dùng đến CLI.** Axum kiểm quyền điều khiển run, lưu lệnh theo `(run_id, command_id)`, rồi báo Redis. Worker giữ lease đọc lệnh và chuyển đến đúng phiên. Lịch sử phân biệt lệnh đã lưu, CLI đã xác nhận, bị từ chối hoặc chưa rõ kết quả. Với CLI chỉ nhận prompt đầu vào khi khởi chạy, giao diện hiển thị khả năng này và khóa thao tác gửi giữa lượt. Nếu worker dừng sau khi chuyển lệnh nhưng trước khi ghi xác nhận, worker phục hồi đối soát trạng thái phiên trước khi thử lại.
- **Tin nhắn và thông báo.** Khi xử lý webhook, ghi tin, biên nhận hoặc bàn giao cùng sự kiện có số thứ tự riêng theo Page trong một giao dịch. Sau commit, báo Redis để Axum phát đến người đang có quyền xem Page. Worker gửi thông báo Zalo từ outbox riêng.
- **Khôi phục.** Redis chỉ mang tín hiệu có thay đổi. Khi nối lại, khi Redis phục hồi và theo chu kỳ kể cả lúc không có tín hiệu, Axum đọc tiếp MySQL từ con trỏ đã phát. Worker cũng quét lệnh còn chờ. Nhờ vậy, kể cả khi tiến trình dừng ngay sau commit, dữ liệu vẫn đến được người nhận. Đặt Redis trên dịch vụ mạng riêng mà các tiến trình Windows truy cập được.



Scheduler và worker dùng chung module nghiệp vụ và MySQL. Meta gửi callback tới `/webhooks/meta`. Dịch vụ tích hợp gọi Meta Graph API khi thực hiện hành động trên Page. [Hợp đồng REST API](docs/rest-api.md)

## Thành phần triển khai đề xuất

| Thành phần | Trách nhiệm |
| --- | --- |
| Giao diện ReactJS | Hiển thị Profiles, Fanpages, Agents, Workflows, Lịch, Lịch sử, duyệt và Settings. Gửi form qua Fetch và đọc lịch sử và gửi chỉ dẫn qua WebSocket. |
| Web Rust | Phục vụ bản build React, xác thực phiên, kiểm tra CSRF và quyền theo tài nguyên. API gửi sự kiện tiến độ qua WebSocket, hỗ trợ nối lại từ số thứ tự cuối. |
| Scheduler và worker Rust | Dùng chung mã nguồn với web, chạy tiến trình riêng để khởi động lại độc lập. Scheduler tạo lượt chạy trong MySQL. Worker nhận việc, áp giới hạn đồng thời và khởi chạy CLI thích hợp. |
| Tích hợp Meta | Giữ token phía server. Nhận webhook HTTPS qua domain hiện có của dự án, kiểm tra chữ ký, lưu sự kiện và loại bản gửi lại trước khi tạo task. Lưu cả tin đi, đối chiếu echo với lệnh gửi rồi phân loại nhân viên, bot hoặc chưa rõ. Chỉ tin đến của khách được kích hoạt tuyến trả lời. |
| Tích hợp trình duyệt | Webapp cấp ID riêng khi tạo profile. Worker giữ khóa độc quyền và chỉ mở profile trên server theo yêu cầu của bước agent đã được cấp quyền. README của dự án công bố hỗ trợ Windows và mô tả cơ chế dọn profile tạm. Biến STEALTH_BROWSER_MCP_DATA_DIR dành cho dữ liệu đầu ra của MCP. Cần kiểm tra bản cài có thể gắn lại đúng thư mục dữ liệu Chrome bền vững sau khi đóng và khởi động lại. [stealth-browser-mcp](https://github.com/vibheksoni/stealth-browser-mcp) |
| Tích hợp Zalo | Gửi thông báo kèm mã lượt chạy, nội dung chờ duyệt và hạn xử lý. Dùng sendMessage của Zalo Bot Platform để gửi tới chat đã liên kết với người duyệt. Tin nhắn chứa liên kết tạm thời đến đúng yêu cầu duyệt trên webapp. [Zalo Bot Platform](https://bot.zaloplatforms.com/docs/apis/sendMessage/) |

### Tài khoản, chia sẻ và phiên đăng nhập

Dịch vụ gửi thư dùng Gmail SMTP với mật khẩu ứng dụng có sẵn. Dịch vụ đọc mật khẩu từ cấu hình bí mật phía server. Admin nhập email để gửi thư mời điền form có hạn khoảng 30 phút. Đề xuất lưu lời mời kèm bản băm mã dùng một lần và hạn UTC. Khi gửi form hợp lệ, kiểm tra hạn và kích hoạt tài khoản trong một giao dịch. Khi hết hạn, hủy đăng ký đang chờ. Gửi lại tạo lời mời mới và vô hiệu hóa mã cũ. Kiểm tra hết hạn ngay khi nhận form, kể cả khi tác vụ dọn dẹp chưa chạy.

Mỗi profile/Page có quyền xem, chạy, sửa cấu hình, duyệt và chia sẻ tiếp. Quyền chạy cho phép thành viên chọn profile trong lệnh gửi agent. Webapp chỉ cung cấp thao tác quản lý và theo dõi. Bước skill/workflow yêu cầu worker mở phiên trên server, sử dụng rồi đóng phiên và trả khóa, kể cả khi task lỗi. Đề xuất quyền chia sẻ tiếp và quyền sửa cấu hình vẫn được cấp riêng. Ghi người giao task, agent, lượt chạy và giờ mở/đóng. Khi thu hồi quyền, chặn các bước tiếp theo và đóng phiên đang giữ.

Profile cá nhân dùng UID, mật khẩu và khóa TOTP dài hạn. Khi đăng nhập lỗi hoặc Facebook yêu cầu xác minh bổ sung, kết thúc lượt chạy và hiển thị lỗi đã lọc bí mật. Chủ dự án chỉ định 2fa.live là nguồn OTP. Phương án này đưa khóa dài hạn ra dịch vụ bên ngoài, nơi bên nhận có thể tạo cả các mã sau này. Giữ ranh giới này rõ trong quyết định triển khai. Agent chỉ nhận trạng thái kết quả đăng nhập. Bằng chứng, log CLI và sự kiện realtime phải che mật khẩu, khóa TOTP, mã dùng một lần và token.

### Agent và quyền thực thi

Lưu thư mục theo ID nội bộ của thành viên và agent, ví dụ `agents/<user-id>/<agent-id>/` chứa cấu hình, skill, khai báo tool/MCP và dữ liệu RAG. Mỗi lượt chạy có thư mục làm việc riêng, ghi phiên bản cấu hình và tài liệu đã dùng. Khi truy xuất RAG, giới hạn phạm vi theo agent. Nguồn gồm tệp thành viên upload và ca Messenger được chủ Page duyệt theo UC-10I. Ca học giữ ngữ cảnh và đáp án đã duyệt, có liên kết về toàn bộ ca gốc. Worker Rust ghi nguồn vào vùng riêng của agent, chuyển việc lập chỉ mục cho tiến trình Python chạy RAG-Anything và lưu trạng thái từng tệp trong MySQL. Đề xuất cấp thư mục chỉ mục riêng cho từng agent. Với ảnh, trích chữ và tạo mô tả nội dung thị giác để tìm được cả mã sản phẩm in trên nhãn và đặc điểm như bao bì màu đỏ. Kết quả trả về kèm tệp nguồn. Cần kiểm thử với model thị giác và embedding được chọn. [RAG-Anything](https://github.com/HKUDS/RAG-Anything)

Toàn bộ quá trình xử lý RAG diễn ra trên Windows Server, gồm trích xuất, OCR, mô tả ảnh, tạo embedding, lập chỉ mục và truy vấn. Có thể tái sử dụng CLI đã cài khi cấu hình suy luận của CLI xử lý dữ liệu ngay trên máy. Worker chỉ chuyển tệp, truy vấn và đoạn trích RAG cho tiến trình đáp ứng điều kiện này. Nếu thiếu model cục bộ phù hợp, hiển thị bước chưa khả dụng và giữ nguyên dữ liệu để xử lý lại sau.

Các thành viên dùng chung tài khoản đã đăng nhập của từng CLI trên server. Mỗi agent lưu model và mức suy luận mặc định. Người chạy được ghi đè model cho riêng lượt chạy. Ghi model và mức suy luận thực tế vào lịch sử. Mỗi bộ tích hợp Antigravity CLI, Codex CLI hoặc Claude CLI khai báo các khả năng đã kiểm tra trên máy đích, gồm chạy tự động, chọn model, nhận tiến độ, hủy và truyền cấu hình. Giao diện chỉ hiển thị tùy chọn bản CLI đó hỗ trợ. Khi CLI chỉ có đầu ra văn bản, worker vẫn phát các mốc bắt đầu, hoạt động công cụ, lỗi và kết thúc. Kiểm tra phiên bản và chạy thử trước khi bật từng CLI.

Agent gửi yêu cầu hành động cho worker. Worker kiểm tra quyền của người khởi tạo trên đúng tài nguyên và quyết định duyệt ngay trước tác động ra ngoài. Dùng quyền Windows và môi trường tiến trình giới hạn theo người dùng/agent để ngăn tool hoặc MCP đọc thư mục agent khác. Bí mật do dịch vụ tích hợp quản lý, chỉ lưu tham chiếu trong cấu hình. Thành viên được tự cài và chạy skill, tool, MCP và chương trình trong vùng thực thi được cấp. Chạy mã thành viên bằng quyền Windows thông thường trong vùng được cấp. Tách tiến trình chạy mã thành viên khỏi dịch vụ giữ token Page, thông tin đăng nhập CLI và kết nối MySQL. Kiểm chứng khả năng tách tiến trình công cụ với từng CLI dùng chung tài khoản trước khi bật cho nhiều người.

### Hộp thư Messenger theo Page

Chủ Page gắn một workflow trả lời và một agent riêng cho Page. Agent từng phục vụ Page giữ liên kết với Page gốc suốt vòng đời dữ liệu học. Chủ Page chọn bot Zalo và nhóm riêng, thử gửi để đối chiếu đích và đặt khoảng chờ bật lại. Thành viên được cấp riêng quyền trả lời, đánh giá và test. Đổi tuyến, bật/tắt thủ công và duyệt ca học kiểm trực tiếp chủ sở hữu.

Webhook lưu bền vững rồi worker xử lý theo khóa (Page ID, PSID). MySQL lưu hội thoại, tin và tác giả, run đang giữ quyền gửi, phiên bản trạng thái và mốc bật lại. Trong giao dịch xử lý sự kiện, các workflow theo dõi có thể nhận run riêng. Tuyến trả lời gom tin trước mốc gửi vào một run và kiểm lại đầu vào ngay trước khi gửi. Khi chưa xác định tác giả tin đi hoặc kết quả gửi, giữ việc gửi để đối soát.

Nhân viên trả lời qua hộp thư hoặc Meta Business Suite thì bàn giao im lặng, ghi lịch sử, thông báo trên web và yêu cầu bot Zalo của Page báo nhu cầu, vấn đề vào nhóm riêng. Ghi bàn giao và outbox trong cùng giao dịch. Đây là đợt tiếp quản hội thoại; luồng duyệt hành động tiếp tục dùng chat của người duyệt. Scheduler phục hồi các hạn theo UC-10H. Tin mới từ khách hoặc nhân viên đặt lại giờ cho đợt có hẹn. Dừng thủ công chỉ kết thúc khi chủ Page bật lại. Mỗi lần bật chỉ nhận tin khách mới.

Trong hộp thư, người có quyền đánh giá chấm 1–10 điểm, nhận xét và lưu toàn bộ ca. Chủ Page chọn đáp án mẫu trước khi đưa phiên bản ca vào RAG của đúng agent. Màn hình test dùng ngữ cảnh mẫu và cùng revision, RAG, skill như tuyến thật. Worker test dùng bộ công cụ chỉ đọc, không giữ credential gửi tin, không ghi vào hộp thư hoặc hàng đợi bàn giao.

### Lịch, phê duyệt và khôi phục

1. Ghi prompt, agent/model, tài nguyên, cách kích hoạt, múi giờ và chính sách duyệt của task. Khóa duy nhất theo lịch và thời điểm dự kiến, hoặc theo sự kiện nguồn, tránh tạo hai lượt cho cùng một lần kích hoạt.
2. Worker nhận lượt bằng giao dịch MySQL, giữ chỗ trong giới hạn đồng thời và lấy khóa profile khi cần. Hạ giới hạn áp dụng cho lượt nhận tiếp theo. Ghi sự kiện có số thứ tự trước khi đẩy lên web.
3. Người tạo task chọn người duyệt có quyền trên Page hoặc profile. Khi cần duyệt, lưu bước đang chờ, bản nội dung, đích gửi, tệp đính kèm và hạn duyệt. Giải phóng chỗ chạy và profile. Gửi liên kết duyệt tạm thời qua Zalo bằng hàng đợi thông báo bền vững. Liên kết hết hạn cùng bước duyệt. Đề xuất khi mở liên kết, người duyệt đăng nhập và xem nội dung. Chỉ thao tác xác nhận mới ghi quyết định và tiêu thụ mã một lần, kể cả khi Zalo đã tải trước liên kết để tạo bản xem trước. Kiểm tra người duyệt, hạn và phiên bản nội dung trong cùng giao dịch khi nhận quyết định. Nội dung thay đổi phải duyệt lại.
4. Hết hạn thì kết thúc nhánh ở trạng thái `expired`. Khi được duyệt, worker lấy lại tài nguyên, kiểm tra lại quyền, đích gửi và điều kiện Meta. Ghi ID đối tượng và trạng thái trả về làm bằng chứng. Webapp chỉ báo hoàn thành khi đạt tiêu chí của từng bước.
5. Sau sự cố, thu hồi chỗ chạy khi đã đối chiếu tiến trình CLI/trình duyệt. Nếu đã gửi yêu cầu ra ngoài nhưng chưa ghi nhận phản hồi, đánh dấu cần đối soát. Chỉ thử lại khi xác định được lần trước chưa tạo tác động hoặc thao tác có thể lặp an toàn.

### Dữ liệu MySQL

| Nhóm bảng đề xuất | Dữ liệu chính |
| --- | --- |
| invitations, users, profiles, pages, resource_grants | Chủ sở hữu, người được chia sẻ, tài nguyên, quyền cụ thể, trạng thái kết nối và tham chiếu bí mật |
| agents, agent_revisions, knowledge_sources | Chủ agent, CLI/model, thư mục, phiên bản cấu hình và nguồn kiến thức |
| workflows, schedules, runs, run_steps | Prompt, trigger, lịch/múi giờ, cấu hình tại lúc chạy, người chạy, bước đang thực hiện, khóa chống trùng |
| run_events, evidence, approvals | Tiến độ theo thứ tự, kết quả bên ngoài hoặc đường dẫn nội bộ được kiểm soát quyền, người duyệt, nội dung duyệt, hạn và quyết định |
| settings, worker_leases, webhook_events, notification_outbox | Giới hạn đồng thời, quyền giữ tài nguyên có thời hạn, sự kiện đến và thông báo chờ gửi |
| messenger_routes, messenger_conversations, messenger_messages, messenger_transitions, messenger_reviews | Tuyến trả lời, hàng đợi theo hội thoại, lịch sử bàn giao, hạn bật lại và ca học liên kết với nguồn RAG |

## Ví dụ workflow có sử dụng profile

Người dùng yêu cầu agent dùng profile A đọc bản mô tả sản phẩm trên trang nội bộ rồi soạn bài cho fanpage B. Bước đọc trong skill tham chiếu profile A. Worker kiểm tra quyền chạy, mở phiên trên server, lấy nội dung và trả khóa profile. Agent soạn bài. Nếu task yêu cầu duyệt, Zalo gửi liên kết đến bản nội dung dành cho Page B. Khi đủ điều kiện xuất bản, worker dùng token của Page B gọi Meta API và lưu ID bài làm bằng chứng. Ví dụ này minh họa cách chỉ định profile cho một bước trong skill.

## Thứ tự triển khai giao diện

1. Dựng React và Axum cùng origin. Kiểm tra đăng nhập, tải lại trang và trở về đúng URL sau khi xác thực.
2. Với một agent và Page thử nghiệm, lưu workflow thủ công, tạo run, xem tiến độ và mở bằng chứng. Thử gửi lại sau khi mất phản hồi, đóng tab rồi mở lại, và cho worker ghi sự kiện ngay giữa lúc tải trạng thái và mở WebSocket. Mỗi yêu cầu chạy chỉ tạo một run và giao diện nhận đủ sự kiện theo thứ tự.
3. Hoàn thiện quản lý tài nguyên và chia sẻ, cấu hình agent và nguồn kiến thức, lịch và trigger, phê duyệt qua Zalo, lịch sử và Settings. Đối chiếu từng luồng với các điều kiện nghiệm thu dưới đây.

## Điều kiện nghiệm thu khi triển khai

- Hai người cùng chạy trên một profile đã share phải được xếp hàng. Thu hồi quyền trong lúc chờ phải chặn bước tiếp theo trên tài nguyên đó.
- Khởi động lại worker giữa lúc duyệt hoặc giữa lúc gửi bài phải giữ được hạn, bản nội dung và lịch sử. Gửi lại webhook hoặc bấm duyệt hai lần chỉ tạo một tác động.
- Kiểm tra bốn hành động với Page thử nghiệm, gồm token hết hạn, thiếu quyền, reel xử lý thất bại và Messenger hết cửa sổ gửi. Đối chiếu bằng chứng với phản hồi thực của Meta.
- Kiểm tra từng CLI trong phiên Windows sẽ dùng ở production, gồm cô lập hai agent, ngắt tiến trình, phát tiến độ, nối lại giao diện và đọc đúng kho kiến thức.
- Hết hạn lời mời hoặc gửi form hai lần chỉ có thể kích hoạt tối đa một tài khoản hợp lệ. Thử Test Page với token đúng, hết hạn và token của Page khác.
- Mở lại hai profile sau khi khởi động lại Windows, xác nhận đúng phiên của từng profile và xác nhận chỉ một lượt agent giữ phiên tại mỗi thời điểm. Thử đăng nhập lỗi để kiểm tra trạng thái dừng và log đã che bí mật.
- Chạy hai agent dùng chung tài khoản CLI với model khác nhau, xác nhận tùy chọn mặc định của agent được giữ nguyên và chương trình thành viên chỉ đọc được nguồn RAG đã cấp.
- Tải ảnh mẫu có chữ và bao bì màu đỏ, tìm bằng hai truy vấn độc lập và đối chiếu tệp nguồn. Lặp lại truy vấn bằng agent khác để kiểm tra cách ly dữ liệu.
- Trên domain hiện có, kiểm tra DNS, TLS, xác thực callback và nhận sự kiện Meta thử cho đúng Page. Gửi thư mời thử qua Gmail SMTP. Kiểm tra liên kết duyệt qua Zalo khi xem trước, khi mở sai tài khoản, khi hết hạn và khi xác nhận lần hai.
- Chạy luồng RAG với kết nối ra Internet bị chặn cho các tiến trình xử lý RAG. Kiểm tra cả lập chỉ mục và truy vấn bằng chữ hoặc nội dung ảnh với model đã có sẵn trên máy.
- Nghiệm thu UC-10D–K trên hai Page: hai worker nhận tin trùng, nhân viên chen vào khi bot đang soạn, lỗi gửi chưa rõ, bàn giao đúng bot/nhóm, restart giữa thời gian dừng, RAG chỉ trả ca đã duyệt của Page và test không phát sinh tác động thật.

**Quyết định nghiệp vụ còn mở.** Đối chiếu UC-03C về việc chuyển khóa TOTP, UC-09B về chạy bù nhiều mốc, UC-12B về trạng thái cuối khi từ chối nhánh bắt buộc và UC-10I về cách mở trường sửa câu sai. Các phương án đề xuất tại những mục này cần được chủ dự án chốt.
