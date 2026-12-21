# PoE Combo

![Pháp sư Path of Exile 2, ảnh nền của app](docs/media/background.png)

![MIT](https://img.shields.io/badge/license-MIT-gold) ![Rust](https://img.shields.io/badge/Rust-2024-d4763d) ![Windows](https://img.shields.io/badge/platform-Windows%2011%20x64-4274af) ![24 phép thử đạt](https://img.shields.io/badge/tests-24%20passed-44745d)

**[⬇️ Tải poe-combo.exe (bản mới nhất)](https://github.com/toan-chu/poe-combo/releases/latest/download/poe-combo.exe)** · [Mọi bản phát hành](https://github.com/toan-chu/poe-combo/releases) — Windows 11 x64, tải về chạy luôn, không cần cài.

> **Cài combo nút chuột và phím cho lối chơi một tay trong Path of Exile 1 và 2.**
> Bấm nút đã gán → chờ theo từng bước → gửi các thao tác vào cửa sổ game hoặc cửa sổ thử TXT.

## ⚔️ Thử combo đầu tiên

Mở `poe-combo.exe`. Trang có hai ô **Combo 1** và **Combo 2**; Combo 1 mẫu chạy Q rồi E khi bấm **Mouse 4**. Chọn **Test with TXT**, bấm phím **`` ` ``** (dưới Esc) để bật rồi bấm **Mouse 4**. Ô thử sẽ hiện `q` rồi thêm `e` sau nửa giây. Nếu chuột thiếu nút hông, bấm nút ở mục **Start with** và gán một phím còn trống.

Mọi thay đổi tự lưu ngay, tắt app mở lại vẫn còn. Hai combo có thể chạy chồng lên nhau, ví dụ Combo 1 là chiêu (Mouse 4 → Q E T) và Combo 2 là bình (R → D). Nút bắt đầu vẫn làm việc của nó trong game: bấm R thì game uống bình máu, rồi app bấm D cho bình mana; bấm Mouse 4 thì skill gán ở Mouse 4 vẫn ra, rồi tới Q E T. Dải trạng thái phía trên cho biết app đang **Armed** hay **Paused** và từng combo đã gửi tới bước nào: xanh lá là đủ, đỏ là bị hủy. Bấm thu nhỏ để app xuống khay hệ thống ở góc phải thanh tác vụ; icon chuyển xanh khi đang bật. Bấm icon để mở lại, chuột phải để **Pause** hoặc **Quit**. Nút X thoát hẳn.

## 🎯 Ai làm gì

| Vai trò | Việc | Cần biết code? |
| --- | --- | --- |
| Người chơi | Gán nút chuột hoặc phím, đặt chuỗi và thời gian chờ | Không |
| Người kiểm thử | Chạy combo trong TXT, kiểm Enter và chuyển cửa sổ | Không |
| Nhà phát triển | Dựng bản Windows và thêm tiện ích | Có |

## 🔄 Luồng chạy

```text
Combo 1 / Combo 2 (tự lưu) -> Test with TXT -> (thu nhỏ xuống khay)
                                             |
                       Cửa sổ đích + ` -> Bấm nút đã gán
                                             |
                     Enter / Alt+Tab -> Hủy các bước đang chờ
```

## 🚀 Cài đặt

Mở `poe-combo.exe` bằng quyền người dùng thông thường trên Windows 11 x64.

Ảnh nền pháp sư Path of Exile 2 đã nằm sẵn trong file EXE, không cần thư mục ảnh đi kèm. Ảnh thuộc Grinding Gear Games, lấy từ album hình nền chính thức; mã nguồn theo MIT, còn ảnh không thuộc giấy phép MIT. Tiêu đề dùng Fontin Small Caps nếu máy đã cài. Khi chọn file game, app lấy icon Windows từ file đó. [Fontin](https://www.exljbris.com/fontin.html) · [Album màn hình tải chính thức của PoE 2](https://pathofexile2.com/news/14762)

## 📋 Dùng thế nào

1. Ở cột trái, chọn **Path of Exile 2** hoặc **Path of Exile 1**. Khi chơi, bấm **Select game executable** và chọn file `.exe` của tiến trình game. Có thể tìm tại **Task Manager → Details → Open file location**. Bạn có thể thử TXT trước khi chọn game.
2. Trong **Combo 1** hoặc **Combo 2**, bấm nút ở mục **Start with** rồi bấm nút muốn gán. Thêm phím ở cột **Action** và đặt thời gian chờ mỗi bước từ **0 đến 0,5 giây**. Bước thêm mới mặc định chờ 0,5 giây. Dùng **▲ / ▼** để đổi thứ tự, **×** để xoá bước, **Clear** để bỏ trống cả ô. Khung **Before you play** ở cột trái báo từng combo đã sẵn sàng (xanh) hay còn thiếu (đỏ).
3. Khi cửa sổ ghi nút mở, bấm phím, nút hông hoặc cuộn để gán. Dùng **Left click**, **Right click** và **Middle click** trong cửa sổ để gán ba nút chuột chính. Ô **Arm/pause** có nút **Use `` ` ``** để khôi phục phím mặc định. Với các nút riêng của chuột nhiều nút, có thể gán chúng thành phím F13–F24 trong phần mềm của hãng nếu chuột hỗ trợ.
4. Sang cửa sổ đích, bấm **`` ` ``** rồi bấm nút kích hoạt. Có thể đổi `` ` `` ở ô **Arm/pause** trên dải trạng thái. Cửa sổ thử có **Open TXT** và **Save TXT as…** để giữ kết quả.
5. **Enter** tự dừng combo để vào chat. **Alt+Tab** cũng hủy các bước đang chờ. Đóng chat hoặc quay lại game rồi bấm phím **`` ` ``** (dưới Esc) để bật lại. Nếu mở chat bằng cách khác, bấm nút tạm dừng trước.

> Grinding Gear Games giới hạn mỗi lần gọi macro ở một hành động trong game. Dùng chuỗi tự động trong PoE có thể dẫn đến xử lý tài khoản. PoE Combo là dự án độc lập. [Quy định công cụ bên thứ ba](https://www.pathofexile.com/developer/docs)

## ❓ Hỏng thì làm gì

| Hiện tượng | Kiểm tra |
| --- | --- |
| Game đang mở nhưng bấm phím Arm/pause không bật | Chọn đúng file của tiến trình game, có thể khác launcher. Kiểm tra game và app chạy cùng mức quyền. |
| Nút hông không hiện khi ghi nhận | Gán nút thành phím Windows nhận được trong phần mềm của hãng chuột. |
| Tool khác cũng dùng phím Arm/pause | Đổi ô **Arm/pause** sang một phím còn trống. |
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
