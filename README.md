# PoE Combo v0.1.0

![Điện đá dưới trăng với ba phù văn tượng trưng cho các bước của combo](docs/media/banner.png)

![MIT](https://img.shields.io/badge/license-MIT-gold) ![Rust](https://img.shields.io/badge/Rust-2024-d4763d) ![Windows](https://img.shields.io/badge/platform-Windows%2011%20x64-4274af) ![15 phép thử đạt](https://img.shields.io/badge/tests-15%20passed-44745d)

> **Cài combo nút chuột và phím cho lối chơi một tay trong Path of Exile 1 và 2.**
> Bấm nút đã gán → chờ theo từng bước → gửi các thao tác vào cửa sổ game hoặc cửa sổ thử TXT.

## ⚔️ Thử combo đầu tiên

Mở `poe-combo.exe`. App có một trang duy nhất với combo mẫu. Chọn **Test with TXT**, bấm **F9** để bật rồi bấm **Mouse 4**. Ô thử sẽ hiện `q` rồi thêm `e` sau nửa giây. Nếu chuột thiếu nút hông, bấm **Trigger** và gán một phím còn trống.

Khi đã vừa tay, bấm **Save combo**. Dải trạng thái phía trên luôn cho biết app đang **Armed** hay **Paused**, phím bật/tạm dừng và combo vừa chạy đã gửi tới bước nào. Bấm thu nhỏ để app xuống khay hệ thống ở góc phải thanh tác vụ; icon chuyển xanh khi đang bật. Bấm icon để mở lại, chuột phải để **Pause** hoặc **Quit**. Nút X thoát hẳn.

## 🎯 Ai làm gì

| Vai trò | Việc | Cần biết code? |
| --- | --- | --- |
| Người chơi | Gán nút chuột hoặc phím, đặt chuỗi và thời gian chờ | Không |
| Người kiểm thử | Chạy combo trong TXT, kiểm Enter và chuyển cửa sổ | Không |
| Nhà phát triển | Dựng bản Windows và thêm tiện ích | Có |

## 🔄 Luồng chạy

```text
Combo editor -> Test with TXT -> Save combo -> (thu nhỏ xuống khay)
                                             |
                       Cửa sổ đích + F9 -> Bấm nút đã gán
                                             |
                     Enter / Alt+Tab -> Hủy các bước đang chờ
```

## 🚀 Cài đặt

Mở `poe-combo.exe` bằng quyền người dùng thông thường trên Windows 11 x64.

Bấm **Background…** ở góc dưới để chọn một ảnh PNG làm nền, **Default background** để về mặc định. Mặc định app dùng `record.png` trong thư mục `Theme` cạnh file EXE nếu có, nếu không thì dùng banner có sẵn trong app. Tiêu đề dùng Fontin Small Caps nếu máy đã cài. Khi chọn file game, app lấy icon Windows từ file đó. [Fontin](https://www.exljbris.com/fontin.html) · [Album màn hình tải chính thức của PoE 2](https://pathofexile2.com/news/14762)

## 📋 Dùng thế nào

1. Ở cột trái, chọn **Path of Exile 2** hoặc **Path of Exile 1**. Khi chơi, bấm **Select game executable** và chọn file `.exe` của tiến trình game. Có thể tìm tại **Task Manager → Details → Open file location**. Bạn có thể thử TXT trước khi chọn game.
2. Chọn combo mẫu hoặc **New combo**. Bấm **Trigger** rồi bấm nút muốn gán. Thêm phím ở cột **Action** và đặt thời gian chờ mỗi bước từ **0 đến 0,5 giây**. Bước thêm mới mặc định chờ 0,5 giây. Dùng **Up / Down** để đổi thứ tự, **Test with TXT** để thử bản nháp và **Save combo** để lưu.
3. Khi cửa sổ ghi nút mở, bấm phím, nút hông hoặc cuộn để gán. Dùng **Left click**, **Right click** và **Middle click** trong cửa sổ để gán ba nút chuột chính. Mục **Arm or pause** có nút **Use F9** để khôi phục phím mặc định. Với các nút riêng của chuột nhiều nút, có thể gán chúng thành phím F13–F24 trong phần mềm của hãng nếu chuột hỗ trợ.
4. Sang cửa sổ đích, bấm **F9** rồi bấm nút kích hoạt. Có thể đổi F9 ở nút **Arm or pause** trên dải trạng thái. Cửa sổ thử có **Open TXT** và **Save TXT as…** để giữ kết quả.
5. **Enter** tự dừng combo để vào chat. **Alt+Tab** cũng hủy các bước đang chờ. Đóng chat hoặc quay lại game rồi bấm **F9** để bật lại. Nếu mở chat bằng cách khác, bấm nút tạm dừng trước.

> Grinding Gear Games giới hạn mỗi lần gọi macro ở một hành động trong game. Dùng chuỗi tự động trong PoE có thể dẫn đến xử lý tài khoản. PoE Combo là dự án độc lập. [Quy định công cụ bên thứ ba](https://www.pathofexile.com/developer/docs)

## ❓ Hỏng thì làm gì

| Hiện tượng | Kiểm tra |
| --- | --- |
| Game đang mở nhưng F9 chưa bật | Chọn đúng file của tiến trình game, có thể khác launcher. Kiểm tra game và app chạy cùng mức quyền. |
| Nút hông không hiện khi ghi nhận | Gán nút thành phím Windows nhận được trong phần mềm của hãng chuột. |
| Tool PoE khác cũng dùng F9 | Đổi **Arm or pause** sang nút còn trống. Awakened PoE Trade có mục dùng F9 theo cấu hình mặc định. |
| Combo thử không gõ vào Notepad hoặc Word | Dùng cửa sổ mở bằng **Test with TXT** trong PoE Combo. |
| Vừa đổi cửa sổ trong lúc chờ | Combo bị hủy. Windows chuyển tiêu điểm và gửi phím bằng các thao tác riêng. App kiểm lại cửa sổ trước khi gửi và khi Windows chuyển tiếp phím. |

[Phím mặc định của Awakened PoE Trade](https://snosme.github.io/awakened-poe-trade/quick-start) · [Cách Windows gửi phím](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

## 🛠️ Dựng và thêm tiện ích

Cài Rust ổn định và bộ công cụ C++ trong Visual Studio Build Tools cho Windows MSVC. [Cài Rust](https://rust-lang.org/tools/install/)

```powershell
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Bản dựng nằm ở `target/release/poe-combo.exe`. Dùng `cargo run --locked` để chạy bản phát triển.

Trang chính nằm ở `src/app.rs`, bộ chạy ở `src/combo.rs`, lớp cửa sổ Windows ở `src/windows_input.rs` và icon khay ở `src/tray.rs`. Có thể thêm tiện ích bằng mô-đun riêng rồi nối vào trang chính. [Thiết kế](docs/design.md) · [Giấy phép mã nguồn MIT](LICENSE)

Banner điện đá và phù văn là minh họa nguyên bản cho dự án. Tên game, icon và các hình chính thức thuộc Grinding Gear Games.
