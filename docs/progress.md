# Tiến độ

- Bản Rust v0.1.0 có Settings và Landing riêng. Lần đầu mở Settings, Save combo về Landing và lần sau mở Landing. Bản nháp có thể thử trong TXT trước khi lưu.
- Settings dùng nền riêng và các nút viền đồng. Tên hai game đồng nhất, đổi thứ tự bằng Up và Down. Add step, Test with TXT và Save combo ở đáy trình chỉnh sửa.
- Sửa lỗi click chuột chính tự điền nút trong lúc ghi. Test tái hiện lỗi trước khi sửa, sau đó xác nhận có thể gán F9, T và Mouse 4. Test ngoài màn hình xác nhận dùng chuột trái chọn **Right click** sẽ gán chuột phải.
- Ảnh pháp sư đổi thành `record.png` cho Landing. Ảnh quái vật đổi thành `setting.png` và hiện qua nền bán trong suốt của Settings.
- Đã xem bằng mắt bản Settings trước các sửa đổi trên. Bản mới chưa được bấm trên desktop vì người dùng cần dùng máy. Không có Windows Sandbox hoặc Windows ảo sẵn.
- Mỗi bước có độ trễ 0–0,5 giây. Khi mở cấu hình cũ, các bước dài hơn được đưa về 0,5 giây và các giá trị ngắn hơn được giữ lại.
- Sửa lỗi banner dự phòng 2172 × 724 vượt giới hạn 2048 px của GitHub Actions. App kiểm giới hạn ở khung hình đầu tiên và thu ảnh quá lớn theo đúng tỷ lệ trước khi nạp. Bài test với giới hạn 2048 px đã tái hiện lỗi trước khi sửa.
- `cargo fmt --all -- --check` đạt, `cargo clippy --locked --all-targets -- -D warnings` đạt, `cargo test --locked` đạt 12/12 và `cargo build --locked --release` thành công. Máy này dùng Rust 1.100.1 và Windows GNU LLVM.
- Test ngoài màn hình vẽ Settings và Landing ở 800 × 585. Test mô phỏng cửa sổ TXT kiểm nút kích hoạt ngoài đích, thứ tự, độ trễ, Enter, đổi cửa sổ và lượt combo bị hủy. Bản phát hành cuối chưa thử gửi phím thật vào TXT hoặc PoE trên desktop.
- Review 21/12/2026: sửa lỗi đổi sang game khác trong Settings rồi bấm Back to Landing làm Landing hiện game cũ trong khi phím bật chỉ nhận game mới. Hộp ghi phím bật/tạm dừng không còn cho chọn chuột trái, vì chuột trái làm phím bật sẽ nuốt mọi cú click trong game và TXT. Mỗi lỗi có test tái hiện trước khi sửa. `cargo test --locked` đạt 14/14.
- Bản release chạy trong thư mục sạch với cấu hình riêng: lần đầu vào Settings, đổi thứ tự bước, báo lỗi khi chờ 0,7 s, nhận 0,25 s, Save combo về Landing, mở lại vào thẳng Landing với cấu hình còn nguyên. Có Theme thì Settings hiện ảnh quái vật và Landing hiện ảnh pháp sư. Thiếu Theme thì cả hai dùng banner dự phòng. Cửa sổ TXT mở được. Chưa thử gửi phím thật vào TXT hoặc PoE 2: công cụ điều khiển máy bấm được nút khung cửa sổ của Windows nhưng không bấm được phần giao diện egui, trong khi chuột thật của người dùng vẫn bấm được.
- Hàng bước thu gọn: số thứ tự, nút hành động rộng 170 px, ô chờ 72 px và Up/Down/Remove nằm liền nhau. Banner hai trang có dòng “© 2026 Toan Chu · MIT License”; LICENSE ghi cùng chủ sở hữu.
- Gộp Settings và Landing thành một trang có dải trạng thái. Bỏ ảnh quái vật; nền mặc định là ảnh pháp sư trong Theme, thiếu Theme dùng banner đóng gói, có nút chọn ảnh PNG và trở về mặc định. Thu nhỏ đưa app xuống khay, X thoát hẳn, mở EXE lần hai gọi lại cửa sổ cũ. `cargo test --locked` đạt 15/15. Đã xem bằng mắt bản release: có Theme, ảnh tự chọn, thiếu Theme; thu nhỏ rồi mở lại hai lần; X tắt hẳn tiến trình. Chưa bấm icon khay và menu chuột phải bằng tay vì công cụ điều khiển không với tới khay hệ thống.
- Bỏ nút chọn ảnh nền theo yêu cầu, giữ một ảnh. Cấu hình cũ lưu Left click làm phím bật/tạm dừng được đưa về F9 khi mở app, có test tái hiện trước khi sửa.
- Ô **Arm/pause** chuyển vào góc phải trình chỉnh sửa; nút bắt đầu combo nằm ở đầu bảng bước với chuỗi xem trước, ví dụ “Mouse 4 → E → Q”. Lựa chọn giữ thao tác gốc đổi tên thành “Also send the start button to the game”.
- Sửa lỗi gán phím chữ khi UniKey bật: bộ gõ gửi chữ dưới dạng VK_PACKET, app đổi lại thành đúng phím (q → Q). Test tái hiện trước khi sửa.
- Ảnh pháp sư nhúng vào EXE (`docs/media/background.png`), bỏ banner cũ, ảnh quái vật, thư mục Theme và bản ảnh trùng. Khung “Before you play” bên phải bảng bước có danh sách kiểm, dòng thời gian và cách bấm trong game; ẩn khi cửa sổ hẹp. `cargo test --locked` đạt 17/17. Đã xem bằng mắt bản release chạy một mình trong thư mục sạch.
- Hộp ghi nút đọc thêm phím và chữ mà cửa sổ app nhận trực tiếp, để vẫn gán được chữ khi UniKey đưa chữ thẳng vào cửa sổ. Bảng bước và khung “Before you play” chia khoảng 64/36, khung tự cuộn và chỉ hiện khi đủ chỗ; cửa sổ mặc định 1040 × 700. Test kiểm Save combo, Add step, Remove, Remove combo và F9 nằm trọn trong cửa sổ 800 × 585, 1040 × 700 và 1500 × 950. `cargo test --locked` đạt 19/19. Chưa thử gán chữ bằng bàn phím thật có UniKey.
- Hai ô Combo 1 và Combo 2 cố định cho mỗi game, chạy song song với hàng chờ riêng; bỏ danh sách combo đã lưu và lựa chọn giữ thao tác gốc, nút bắt đầu luôn bị giữ lại. Cấu hình cũ giữ hai combo đầu của mỗi game. Mọi thay đổi hợp lệ tự lưu. Thanh tiến độ xanh lá khi đủ, đỏ khi bị hủy; trạng thái Armed xanh, các trạng thái dừng đỏ. Cửa sổ tối thiểu 920 × 600. `cargo test --locked` đạt 22/22. Công cụ điều khiển máy vẫn không gửi được phím vào app nên chưa tự thử Space trong TXT; người dùng đã thử tay Q → E → T trong TXT và ra đúng `qet`.
- Cửa sổ TXT đang mở luôn dùng combo hiện trên hai thẻ, sửa lỗi nút bắt đầu ghi sau khi mở TXT (ví dụ R của Combo 2) không chạy. Người dùng đã thử tay Space trong TXT và chạy đúng. `cargo test --locked` đạt 23/23.
- Lỗi chỉ chuột chạy còn bàn phím thì không (F9, R): luồng nghe phím tách riêng khỏi luồng gửi phím và khay, và tự cài lại mỗi giây để luôn đứng trước bộ gõ như UniKey. Công cụ điều khiển máy của Claude không đi qua đường nghe bàn phím của bất kỳ chương trình nào (một chương trình nghe thử độc lập cũng nhận 0 phím), nên phần bàn phím phải thử tay. Cửa sổ TXT có nhật ký phím app nhận được, ghi kèm ra `input-log.txt` cạnh `settings.json`. Combo 2 dùng một mình giờ lưu đúng ô của nó, không lưu lặp. Dải trạng thái có chấm xanh/đỏ cho từng combo. `cargo test --locked` đạt 24/24.
- Trên máy người dùng, đường nghe bàn phím chung của Windows không nhận phím nào, còn chuột vẫn nhận. App thêm đường nghe Raw Input đọc thẳng từ bàn phím làm dự phòng, bỏ qua phím vừa do app gửi để không tự kích hoạt lại. Theo yêu cầu, nút bắt đầu (chuột hay phím) luôn tới game rồi app mới chạy các bước. Chưa thử tay sau thay đổi này.
- Phím Arm/pause mặc định đổi từ F9 sang ` (dưới Esc) theo thói quen AutoHotkey của người dùng; cấu hình đang lưu F9 hoặc Left click được chuyển sang `. `cargo test --locked` đạt 24/24.
- Người dùng thử tay bản có Raw Input trong TXT: phím ` bật được, Mouse 4 chạy Combo 1, R chạy Combo 2, ô chữ ra `qerd` (R tới TXT rồi app bấm D). Chưa chạy trong Path of Exile 2.

## XèngPOE, 22/12/2026

Làm theo [spec](specs/2026-12-22-xengpoe.md) và [plan](plan/2026-12-22-xengpoe.md) trên nhánh `xengpoe`, mỗi task một commit. `cargo test --locked` đạt 125/125, gồm 24 phép thử cũ. Định dạng và lint đạt.

**Đã kiểm**

- Phép thử chạy trên bản dựng Windows (`x86_64-pc-windows-gnu`, Rust 1.97) qua Wine, không phải trên Windows thật.
- Đã xem bằng mắt qua Wine ở 920 × 600, 1040 × 700 và 1500 × 950: thiết lập lần đầu, đủ năm ô, hai đơn vị, tìm, sắp xếp, thu gọn kho, kho biến mất, cuộn hết danh sách rồi cuộn tiếp trang, mất mạng, file dữ liệu hỏng. Dùng phông thay thế, không phải Segoe UI và Palatino Linotype thật.
- Phần gọi mạng thật đã chạy với một máy chủ HTTPS cục bộ trên Linux: User-Agent, JSON, ETag và 304, nén gzip, 429 kèm header, 403, không đi theo chuyển hướng, dừng ở 10 MB và 20 giây, từ chối chứng chỉ sai.
- Dữ liệu thật của poe.ninja đúng cấu trúc mà app đọc. Unique khớp theo tên và base: Duality có hai mức giá khác nhau 45 lần, tùy base là Warding Quarterstaff hay Runemastered Warding Quarterstaff.
- Danh sách 2.000 dòng làm mỗi khung hình lâu thêm khoảng 1 ms ở bản release.
- Đóng app lúc đang chờ trang giao dịch nhanh như bản trước khi có XèngPOE (đo qua Wine).
- File EXE bản release tăng từ 23,1 MB lên 28,8 MB với bộ công cụ GNU, vì có thêm SQLite, phần gọi mạng và biểu đồ.

**Chưa kiểm**

- App chưa chạy trên Windows thật và chưa gọi trang giao dịch thật. Script thử trước đó đã gọi thật và chạy tốt.
- Stash trên 100 món mới chỉ chạy với trang giao dịch giả.
- Chưa dựng bằng Rust 1.100.1 và trình biên dịch C trên máy phát triển, chưa chạy GitHub Actions.
- Màu tên theo độ hiếm chưa so bằng mắt với Path of Exile 2.

**Khác với plan**

- Stash lớn được chia tiếp theo loại con của trang giao dịch khi một loại có hơn 200 món hoặc hơn 100 món chưa đặt giá.
- poe.ninja từ chối app thì chỉ hỏi một lượt mỗi lần tải, không hỏi hết 15 nhóm.
- Mùa giải mới chưa có giá Chaos Orb thì coi như chưa có giá: vẫn hiện danh sách nhưng không lưu mốc.
- Trang trả lời mà không đọc được món nào thì báo trang đã thay đổi, không lưu mốc trống.
- Lùi đồng hồ máy khi đang bị giới hạn thì chỉ chờ lại đúng thời gian trang yêu cầu, không chờ thêm số giờ đã lùi.
- Bấm Dừng thì báo ngay, không đợi lượt gọi đang dở.
- Biểu đồ có vạch chia tròn số, và chỉ còn đường nối khi có hơn 60 lần tải. Tổng quá dài thì chữ nhỏ lại, không cắt số.

## XèngPOE, sửa sau lần chạy thật, 23/12/2026

Người dùng chạy bản release trên Windows. Lúc 00:19, app tải được 49 món trong Merchant's Tab, nên phần gọi trang giao dịch và poe.ninja thật chạy đúng. Sau khi người dùng để thêm các tab khác ở chế độ Public, app bị trang giao dịch chặn 600 giây lúc 01:11 và 08:13, không lần nào tải xong.

**Nguyên nhân.** Trang giao dịch có những mức giới hạn không báo trong header, tính cả lượt tìm lẫn lượt đọc. Bản cũ cần khoảng 35 lượt gọi cho kho đó. Bị chặn xong, app đọc lại từ đầu rồi lại bị chặn.

**Đã sửa** trên nhánh `xengpoe-sua-tai-kho`, chỉ trong `src/xeng/`. Cách đọc mới nằm ở mục 2, 6 và 13 của [spec](specs/2026-12-22-xengpoe.md).

**Đã kiểm**

- Chạy mã đọc kho của bản sửa với kho thật, từ dòng lệnh trên mạng của người dùng, gửi HTTP bằng curl: 232 món, 16 lượt gọi, 18 giây, không thiếu, không bị chặn. Tải lại ngay sau đó: 2 lượt gọi, khoảng 1,2 giây, kết quả giống hệt.
- `cargo test --locked` đạt 157/157, gồm 24 phép thử cũ của Combo. Định dạng và lint đạt. Vẫn chạy qua Wine.
- 400 kho ngẫu nhiên, trang giả có đủ các mức ẩn đã thấy: không lần nào bị chặn. 393 kho đủ món và đúng số lượng. 7 kho báo "Thiếu N món", đều vì có hơn 160 gem cùng loại, là thứ không có số lượng hay item level để chia trang.
- 150 lượt thay đổi kho ngẫu nhiên: lần nào chỉ đọc món đã đổi cũng ra kết quả giống đọc lại từ đầu.
- Chạy app qua Wine với trang giả có thành phần như kho thật, theo giờ thật: lần đầu xong trong 20 giây, bấm Tải lại hai lần, mỗi lần khoảng 1 giây.
- Người dùng tự dựng bản release rồi chạy trên Windows lúc 11:26: 16 lượt gọi trong 13,6 giây, không thiếu món, không bị chặn, tải đủ 39 icon.

**Chưa kiểm**

- Các mức ẩn chỉ đoán được từ ba lần bị chặn và những lần không bị. Lần thứ ba, lúc 09:53, là do chạy thử quá nhiều.
- Kho có hơn 100 món cùng nhóm phải hiển thị mới chỉ chạy với trang giả.

## XèngPOE, giao diện mới, 23/12/2026

Bảy thay đổi người dùng yêu cầu sau khi chạy bản trên, làm trên nhánh `xengpoe-giao-dien`. Danh sách và các điểm tự chọn nằm ở mục 14 của [spec](specs/2026-12-22-xengpoe.md). Phần Combo không đổi.

**Đã kiểm**

- `cargo test --locked` đạt 164/164, gồm 24 phép thử cũ của Combo. Định dạng và lint đạt. Vẫn chạy qua Wine.
- Đã xem bằng mắt qua Wine ở 920 × 600, 1040 × 700 và 1500 × 950, với icon thật lấy từ file dữ liệu của người dùng: lúc rảnh, lúc đang tải, đang tìm, đổi đơn vị, cuộn tới ô Đang treo bán, món `N/A`, và khi chưa có icon.

**Chưa kiểm**

- File EXE có giao diện mới chưa chạy trên Windows. Phông khi xem thử rộng hơn Segoe UI, nên chữ trên máy thật sẽ hẹp hơn một chút.

## Soft UI cho cả app, 23/12/2026

Người dùng yêu cầu thiết kế lại toàn bộ giao diện theo hai hình mẫu. Làm trên nhánh `soft-ui`, tách từ `xengpoe-giao-dien`. Kiểu dáng nằm ở [thiết kế](design.md), danh sách yêu cầu và các điểm tự chọn nằm ở mục 15 của [spec XèngPOE](specs/2026-12-22-xengpoe.md).

**Không đổi:** `src/combo.rs`, `src/windows_input.rs`, `src/settings.rs`, `src/tray.rs`, `src/icon.rs`, phần đọc kho, giá và SQLite. `src/txt.rs` chỉ đổi phần vẽ. Ảnh nền, vị trí các ô và mọi thao tác giữ nguyên, trừ chữ "Game" phía trên hai nút chọn game đã bỏ để cửa sổ nhỏ nhất đủ chỗ.

**Đã kiểm**

- `cargo test --locked` đạt 178/178, gồm mọi phép thử cũ của Combo. Định dạng và lint đạt. Vẫn chạy qua Wine.
- Đã xem bằng mắt qua Wine ở 920 × 600, 1040 × 700 và 1500 × 950: hai trang, thiết lập, hộp ghi phím, cửa sổ TXT, lúc đang tải, dòng lỗi, món treo bán, và morph theo cả hai chiều.
- Chạy combo trong TXT qua Wine cho kết quả giống hệt bản trước: Mouse 4 chạy Combo 1, đủ 2/2 bước.
- Một khung hình mất khoảng 4 đến 5 ms ở bản release trên máy thử. Đứng yên thì app không vẽ lại.

**Chưa kiểm**

- File EXE có giao diện này chưa chạy trên Windows.
- Phông khi xem thử rộng hơn Segoe UI, nên chữ trên máy thật sẽ hẹp hơn một chút.


## v0.2.0, 23/12/2026

Bản phát hành đầu tiên có XèngPOE và Soft UI. Gồm mọi thay đổi của các nhánh `xengpoe`, `xengpoe-sua-tai-kho`, `xengpoe-giao-dien` và `soft-ui`.

**Nghiệm thu.** Người dùng tự dựng bản release từ `soft-ui` bằng Rust 1.99.1 (MSVC) và chạy trên Windows lúc 14:21: giao diện đúng thiết kế, tải được dữ liệu kho.

**Đổi cho bản phát hành**

- Số phiên bản là 0.2.0, cũng là số mà User-Agent của XèngPOE ghi.
- File EXE dựng trên máy người dùng cần `VCRUNTIME140.dll`, nên không mở được trên Windows chưa cài Visual C++ Redistributable. `.cargo/config.toml` gộp thư viện đó vào EXE khi dựng bằng MSVC. Thư viện C duy nhất trong app là SQLite, và nó tự theo cấu hình này.
- README viết lại phần XèngPOE, thêm khuyến cáo, kiến trúc, công nghệ và cách phát hành. Bỏ câu về banner cũ, vì ảnh đó không còn trong repo.

**Đã kiểm**

- `cargo test --locked` đạt 178/178. Định dạng và lint đạt. Vẫn chạy qua Wine với bộ công cụ GNU.
- Người dùng dựng bản release bằng MSVC lúc 15:09 với cấu hình mới: EXE ghi 0.2.0, không còn cần `VCRUNTIME140.dll` và chỉ dùng DLL có sẵn của Windows.

**Lần chạy GitHub Actions đầu tiên** đạt định dạng và lint, nhưng hỏng 1 trên 178 phép thử: `changing_the_account_stops_the_old_refresh_and_keeps_its_history` hết 5 giây mà trang chưa tải xong.

- Nguyên nhân: phép thử giới hạn thời gian quá sát. Một lần tải có bảng giá mới ghi xuống đĩa khoảng 55 lần liền nhau, nên trên đĩa chậm mất hơn 5 giây. Làm chậm mỗi lần ghi thêm 100 ms thì hỏng đúng phép thử đó, cùng dòng và cùng thông báo, và một phép thử khác chờ cùng kiểu.
- Đã sửa: các phép thử chờ tối đa 60 giây. Trang hiện ra lúc nào thì đi tiếp lúc đó, nên lần chạy bình thường không lâu hơn. Khi hỏng thì báo luôn trang đang hiện gì.
- Với đĩa chậm như trên, và cả khi máy bận gấp bốn, đều đạt 178/178. Chỉ sửa phép thử, app không đổi.

**Chưa kiểm**

- Combo trong Path of Exile 2 với bản này.
