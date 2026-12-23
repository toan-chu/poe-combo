# Thiết kế PoE Combo

Đã duyệt triển khai. PoE sử dụng Enter làm phím mở chat mặc định.

## Mục tiêu

App Windows cho người chơi cần điều khiển bằng một tay hoặc bấm ít nút hơn. Mỗi lần bấm một nút đã gán sẽ chạy một chuỗi phím hoặc nút chuột với thời gian chờ tùy chỉnh. Ưu tiên Path of Exile 2, có cấu hình riêng cho Path of Exile 1 và cửa sổ thử với tệp TXT.

Module thứ hai là **XèngPOE**, theo dõi giá trị các kho Path of Exile 2 mà người chơi để công khai. Spec đã duyệt nằm ở [docs/specs/2026-12-22-xengpoe.md](specs/2026-12-22-xengpoe.md). File này chỉ ghi phần nối với app.

## Trải nghiệm

1. Lần đầu mở Settings để chọn Path of Exile 2 hoặc Path of Exile 1 và cấu hình combo. Mỗi game có thể lưu nhiều combo với các nút kích hoạt riêng.
2. Mở cửa sổ ghi nút rồi bấm phím, nút hông hoặc cuộn. Chuột trái, phải và giữa dùng nút chọn riêng trong cửa sổ. Phím bật/tạm dừng có lựa chọn **Use `` ` ``**.
3. Thêm và sắp xếp các bước. Mỗi dòng có nút cần bấm và thời gian chờ từ 0 đến 0,5 giây tính từ bước trước. Bước thêm mới mặc định chờ 0,5 giây. Khi mở cấu hình cũ, mọi độ trễ dài hơn được đưa về 0,5 giây.
4. App có hai trang, chuyển qua lại bằng hai nút **Combo** và **XèngPOE** ở góc phải trên, và luôn mở ở trang Combo. Chấm trên nút Combo xanh khi Armed, đỏ khi dừng, nhìn thấy được ở cả hai trang. Chuyển trang không làm combo dừng. Khi chuyển, khung của trang cũ di chuyển và đổi cỡ thành khung của trang mới trong 0,45 giây. Ở trang Combo, dải trạng thái phía trên hiện Armed/Paused, tiến độ lần chạy gần nhất của từng combo (xanh lá là đủ, đỏ là bị hủy) và nút đổi phím bật/tạm dừng. Cột trái chọn game, file game và khung Before you play. Ở giữa là hai ô cố định Combo 1 và Combo 2 cho mỗi game, lưu như bộ cài sẵn; ô trống là không dùng. Mọi thay đổi hợp lệ tự lưu ngay. Nút bắt đầu luôn tới game rồi app mới chạy các bước, ví dụ R uống bình máu rồi app bấm D. Riêng phím Arm/pause bị giữ lại khi đường nghe phím chung của Windows hoạt động.
5. Thu nhỏ đưa app xuống khay hệ thống: cửa sổ ẩn khỏi thanh tác vụ, icon xanh khi Armed và vàng khi Paused. Bấm icon để mở lại, menu chuột phải có Open, Pause và Quit. Nút X thoát hẳn để không vô tình để app chạy ngầm. Mở file EXE lần nữa sẽ gọi lại cửa sổ đang chạy.
6. Hai combo chạy song song, mỗi combo một hàng chờ riêng; phím của chúng xen kẽ theo thời điểm đến hạn, giống người chơi tự bấm. Bấm lại nút của một combo đang chạy thì bị bỏ qua. Enter, đổi cửa sổ hoặc tạm dừng hủy các bước đang chờ của cả hai.
7. Trang XèngPOE dùng tiếng Việt, trang Combo và menu khay dùng tiếng Anh. Trang này có năm ô: Tổng giá trị, Biểu đồ, Tỷ giá, Danh sách và Đang treo bán. Số liệu tự tải lại khi vào trang hoặc khi mở lại cửa sổ từ khay, trừ khi vừa rời trang hoặc vừa tải xong chưa quá 5 phút.

**Chuột nhiều nút.** App nhận trực tiếp chuột trái, phải, giữa, Mouse 4/5, cuộn và các phím Windows nhận được. Với chuột nhiều nút, người dùng có thể đặt từng nút có thể lập trình thành một phím riêng trong phần mềm hãng, chẳng hạn F13–F24 nếu thiết bị cho phép, hoặc phím bàn phím còn trống. Phần ghi nhận sẽ hiện phím thực tế mà Windows nhận. Với nút giữ chức năng nội bộ của chuột như đổi DPI và không phát sự kiện đầu vào, cần đổi chức năng nút ở phần mềm hãng trước.

## Giới hạn theo cửa sổ và chat

- Khi mở app, chuyển cửa sổ, đóng game, đổi cấu hình hoặc mở lại phiên thử, trạng thái mặc định là **Tạm dừng**. Chỉ bật được khi một cửa sổ game hợp lệ hoặc cửa sổ TXT của app đang nhận thao tác. Quay lại cửa sổ cũ cần bấm **Bật** một lần. Combo cũ bị hủy cả khi người dùng chuyển đi rồi quay lại rất nhanh.
- Xác thực cửa sổ và chương trình tại lúc kích hoạt và ngay trước mỗi lần gửi phím. Tùy chọn **Giữ thao tác gốc** cho phép click vẫn dùng skill hoặc điều khiển như trước rồi mới chạy các bước kế. Mặc định giữ thao tác gốc với nút chuột chính và cuộn, để các nút phụ hoặc phím đã gán riêng có thể dành cho combo. Khi tạm dừng hoặc ở ngoài cửa sổ đích, phím/nút thật vẫn hoạt động bình thường. Phần ghi nhận chỉ giữ sự kiện được chọn trong lúc người dùng đang gán nút.
- Enter hủy chuỗi trước khi thao tác mở chat đi qua. App chờ người chơi đóng chat rồi tự bấm **Bật**. Nếu dùng cách mở chat khác, bấm **Tạm dừng** trước. Trong phạm vi dùng tín hiệu Windows thông thường, chưa có tín hiệu đã xác minh để biết ô chat nội bộ của PoE đang mở hoặc đã đóng.
- Windows đưa phím mô phỏng vào luồng nhập của hệ thống. Việc kiểm tra cửa sổ và gửi phím là hai thao tác riêng. Các phép thử sẽ kiểm tình huống Alt+Tab giữa chuỗi và sát lúc đến hạn. Giới hạn này cần ghi trong README, cùng với giới hạn phát hiện chat.
- Chế độ **Thử với TXT** mở một cửa sổ soạn thảo riêng để tạo/mở/lưu tệp `.txt` và nhận cùng loại phím mô phỏng như chế độ game. Word, ứng dụng chat, Notepad và trình duyệt là cửa sổ đối chứng. Chúng vẫn nhận thao tác thật của người dùng.

## Kiến trúc và dữ liệu

- **Rust ổn định, giao diện eframe/egui, Windows 11 x64.** Toàn bộ ứng dụng dùng Rust theo yêu cầu. Bản phát hành là một tệp `.exe` chạy với quyền người dùng thường. Bản dựng bằng MSVC gộp sẵn thư viện chạy của Visual C++ (`.cargo/config.toml`), nên máy người dùng không phải cài thêm gì.
- **Chỗ mở rộng.** App sở hữu giao diện và tùy chọn chung. Combo có mô-đun cấu hình và bộ chạy riêng. Lớp Windows chịu trách nhiệm quan sát cửa sổ và nhập liệu. Tiện ích mới có thể thêm thành mô-đun và trang riêng, rồi dùng lại các phần Windows cần thiết.
- **Cấu hình cục bộ.** Mỗi combo gồm tên, game, nút kích hoạt, lựa chọn giữ thao tác gốc và các bước có thứ tự. Nút được lưu theo loại và mã đầu vào Windows. Thời gian chờ lưu bằng mili giây và hiện bằng giây trong giao diện. Không lưu nội dung người dùng gõ hoặc lịch sử phím, trừ sáu dòng nhật ký gần nhất khi cửa sổ thử TXT đang mở (`input-log.txt`).
- **Thành phần Windows** nhận các sự kiện nút/phím quan tâm và thay đổi cửa sổ đang hoạt động. Danh sách cửa sổ game dựa trên tiến trình và vị trí cài cụ thể đã được người dùng chọn từ các ứng viên PoE. Tên cửa sổ chỉ dùng để hiển thị. Cấu hình TXT gắn với đúng cửa sổ thử do app tạo.
- **Bộ chạy chuỗi** nhận bản sao cấu hình đã kiểm tra, cửa sổ hiện tại và tín hiệu hủy. Bộ chạy chờ theo thứ tự rồi yêu cầu thành phần Windows kiểm lại và gửi từng bước. Sự kiện do app tạo không được dùng làm đầu vào để kích hoạt thêm chuỗi. Đổi cửa sổ hoặc dừng sẽ hủy lượt đang chạy và chỉ lượt đó.
- **Giao diện** có danh sách cấu hình, bảng các bước, phím bật/tạm dừng, nút thử TXT, trạng thái sẵn sàng và thông báo lý do tạm dừng. Các trường đủ lớn để dùng bằng chuột, có thứ tự Tab rõ và nhãn đọc được bằng trình đọc màn hình.
- **XèngPOE** nằm trọn trong `src/xeng/` và chỉ nối với app ở `src/app.rs`. Một luồng nền riêng đọc trang giao dịch và poe.ninja rồi ghi SQLite. Giao diện chỉ đọc SQLite và nhận tin từ luồng nền qua một kênh, nên cả giao diện lẫn combo không bao giờ chờ mạng. Mọi lượt gọi trang giao dịch đi qua một bộ đếm lượt, dùng tối đa 75% giới hạn mà trang báo, và tối đa 22 lượt trong 10 phút, 70 lượt trong 90 phút, vì trang còn những mức không báo. Lần đầu chỉ đọc món sẽ hiển thị, các lần sau chỉ đọc món đã đổi. Phần tính, lưu và giao diện chỉ biết các kiểu chung trong `src/xeng/mod.rs`, nên có thể thay nguồn stash hoặc nguồn giá.
- **Dữ liệu XèngPOE** nằm ở `%LOCALAPPDATA%\PoECombo\xengpoe.db`, tách khỏi `settings.json` vì mỗi lần lưu `settings.json` thì combo dừng. File chỉ được mở khi vào trang XèngPOE lần đầu, nên file hỏng không cản trở combo. Trong file có tên tài khoản, danh sách đồ, lịch sử giá trị, bảng giá và icon đã tải, không có mật khẩu, cookie hay token.
- **Tiến độ** ghi trong bộ nhớ theo lượt combo. Chỉ các bước đã được Windows nhận từ app mới tăng số bước đã gửi. Tạm dừng giữ lại tiến độ và đánh dấu các bước còn lại đã hủy.

## Phần việc và phép thử nghiệm thu

| Phần việc | Người thực hiện | Đầu vào và đầu ra | Phép thử |
| --- | --- | --- | --- |
| Cấu hình và giao diện | Mình | Sự kiện ghi nhận nút → cấu hình lưu cục bộ | Gán bằng Mouse 4/5 và tín hiệu bàn phím từ một nút bổ sung. Thêm, sửa, đổi thứ tự, lưu rồi mở lại. Kiểm bằng bàn phím, chụp và xem giao diện thật. |
| Nhận và gửi thao tác Windows | Mình | Nút thật + cửa sổ có tiêu điểm → sự kiện đủ điều kiện hoặc phím mô phỏng | Bấm trong TXT sau khi bật thấy đúng đầu ra. Thử cả hai trạng thái **Giữ thao tác gốc**. Khi bấm cùng nút trong trình duyệt, tài liệu khác hoặc app chat, chỉ thao tác gốc hoạt động. Thử dùng chính nút đầu ra làm kích hoạt để phát hiện tự lặp. |
| Chạy chuỗi và tạm dừng | Mình | Cấu hình hợp lệ + cửa sổ đích → từng bước hoặc hủy | Dùng chuỗi Q → chờ 1 giây → E trong TXT. Chuyển cửa sổ hoặc mô phỏng phím mở chat giữa hai bước thì E phải bị bỏ. Quay lại nhanh vẫn bỏ E. Bật lại rồi bấm nút mới phải chạy đủ. |
| XèngPOE | Mình | Tên tài khoản và mùa giải → giá trị kho, lịch sử và đồ đang treo bán | Phép thử tự động dùng trang giao dịch và poe.ninja giả, không gọi mạng. Danh sách ở mục 11 của spec. Thử thật: so số lượng của một currency tab và giá treo của một Merchant's Tab với trong game, chạy combo trong TXT khi đang tải. |
| Đóng gói và hướng dẫn | Mình | Mã nguồn → bản chạy Windows và README | Dựng, kiểm và đóng gói từ bản sao sạch. Mở tệp phát hành bằng tài khoản thường. Kiểm giao diện và tệp TXT trên máy công ty. Tương thích PoE thật sẽ được ghi là chưa kiểm nếu chưa chạy được game. |

## Giao diện và phát hành

- Phong cách dark fantasy lấy cảm hứng từ PoE với nền sẫm và chữ tiêu đề có chân. Tiêu đề ưu tiên Fontin nếu người dùng đã tự cài từ nhà phát hành, dùng Georgia của Windows khi có sẵn. Tiêu đề tiếng Việt trong XèngPOE dùng Palatino Linotype của Windows, vì hai phông trên thiếu dấu tiếng Việt. Một ảnh phủ cả cửa sổ. Ảnh nền là ảnh pháp sư Path of Exile 2 (`docs/media/background.png`) được nhúng vào EXE theo quyết định của chủ repo; ảnh thuộc Grinding Gear Games, không thuộc giấy phép MIT. Icon vật phẩm trong XèngPOE cũng của Grinding Gear Games, được tải khi chạy và lưu trên máy người dùng, không nhúng vào EXE và không đưa vào repo.
- **Soft UI cho cả app**, ánh sáng luôn từ trên bên trái. Toàn bộ khung và nút vẽ bằng `src/soft.rs`, không dùng ảnh.
  - **Cover** là lớp nổi trong suốt: không tô màu, chỉ có viền sáng, bóng mềm và một lớp ánh rất nhẹ. Chữ nằm thẳng trên cover có bóng riêng để đọc được trên mọi vùng của ảnh nền.
  - **Khung chìm** chứa số liệu, tối hơn cover, có bóng ở mép trên và mép trái.
  - **Nút** là viên kính tối có đèn vàng bên trong. Nút đang chọn và nút chính thì sáng, rê chuột thì viền sáng, bấm thì lún xuống. Trong một nhóm chỉ chọn một, đèn trượt từ nút này sang nút kia.
  - **Chấm đèn** xanh là chạy được, đỏ là chưa, tắt là không dùng. Luôn có chữ đi kèm.
  - Hộp ghi phím đứng trước cả trang nên dùng ảnh nền đã làm mờ thay cho cover trong suốt.
- **Đổi trang** nằm ở `src/morph.rs`. Mỗi trang chỉ báo cover của mình nằm ở đâu, phần này tự ghép cover cũ với cover mới. Nội dung cũ mờ hẳn trước khi nội dung mới hiện ra. App chỉ vẽ lại liên tục trong lúc chuyển.
- Mã nguồn dùng MIT, README có hướng dẫn dùng chuột nhiều nút, chat, cách thử tệp TXT, cách dựng app và điều khoản PoE liên quan. Giữ giấy phép riêng của phông và hình bên thứ ba. Chuẩn bị kho Git cục bộ và cấu trúc GitHub để người dùng tự đưa lên từ máy của mình.
- Giới hạn kiểm tra hiện tại là Windows và TXT. Khả năng nhận thao tác của từng bản PoE chưa được chạy xác minh. Công cụ chạy bên ngoài game, dùng API nhập liệu và thông tin cửa sổ của Windows.

## Nguồn

- [Microsoft về cửa sổ đang nhận thao tác](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow) và [cách Windows gửi phím mô phỏng](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
- [Microsoft về mã phím, nút hông và F13–F24](https://learn.microsoft.com/en-us/windows/win32/inputdev/virtual-key-codes) và [ví dụ gán phím bằng Logitech G HUB](https://support.logi.com/hc/en-gb/articles/360023204494-How-do-I-assign-remove-or-disable-key-commands-on-my-device-in-G-HUB)
- [Các phím mở chat PoE 2](https://www.poe2wiki.net/wiki/Chat) và [quy định công cụ bên thứ ba của GGG](https://www.pathofexile.com/developer/docs)
- Nguồn của phần XèngPOE nằm ở cuối [spec XèngPOE](specs/2026-12-22-xengpoe.md)
- [Giấy phép Fontin](https://www.exljbris.com/eula.html) và [điều kiện phân phối Fontin cùng ứng dụng](https://www.exljbris.com/extended_license.html)
