# PoE Combo

![Pháp sư Path of Exile 2, ảnh nền của app](docs/media/background.png)

![MIT](https://img.shields.io/badge/license-MIT-gold) ![Rust](https://img.shields.io/badge/Rust-2024-d4763d) ![Windows](https://img.shields.io/badge/platform-Windows%2011%20x64-4274af) ![178 phép thử đạt](https://img.shields.io/badge/tests-178%20passed-44745d)

**[⬇️ Tải poe-combo.exe (bản mới nhất)](https://github.com/toan-chu/poe-combo/releases/latest/download/poe-combo.exe)** · [Mọi bản phát hành](https://github.com/toan-chu/poe-combo/releases) — Windows 11 x64, tải về chạy luôn, không cần cài.

> **Cài combo nút chuột và phím cho lối chơi một tay trong Path of Exile 1 và 2.**
> Bấm nút đã gán → chờ theo từng bước → gửi các thao tác vào cửa sổ game hoặc cửa sổ thử TXT.
>
> Kèm **XèngPOE**: kho đồ Path of Exile 2 của bạn đang đáng giá bao nhiêu, tăng hay giảm so với lần trước.

> [!WARNING]
> Sau một lần bấm, combo gửi nhiều thao tác vào game, trong khi Grinding Gear Games chỉ cho mỗi lần gọi macro làm một hành động. Dùng trong game có thể bị khóa tài khoản vĩnh viễn. Đọc [Khuyến cáo](#-khuyến-cáo) trước khi dùng.

## ⚔️ Thử combo đầu tiên

Mở `poe-combo.exe`. Trang có hai ô **Combo 1** và **Combo 2**; Combo 1 mẫu chạy Q rồi E khi bấm **Mouse 4**. Chọn **Test with TXT**, bấm phím **`` ` ``** (dưới Esc) để bật rồi bấm **Mouse 4**. Ô thử sẽ hiện `q` rồi thêm `e` sau nửa giây. Nếu chuột thiếu nút hông, bấm nút ở mục **Start with** và gán một phím còn trống.

Mọi thay đổi tự lưu ngay, tắt app mở lại vẫn còn. Hai combo có thể chạy chồng lên nhau, ví dụ Combo 1 là chiêu (Mouse 4 → Q E T) và Combo 2 là bình (R → D). Nút bắt đầu vẫn làm việc của nó trong game: bấm R thì game uống bình máu, rồi app bấm D cho bình mana; bấm Mouse 4 thì skill gán ở Mouse 4 vẫn ra, rồi tới Q E T. Dải trạng thái phía trên cho biết app đang **Armed** hay **Paused** và từng combo đã gửi tới bước nào: xanh lá là đủ, đỏ là bị hủy. Bấm thu nhỏ để app xuống khay hệ thống ở góc phải thanh tác vụ; icon chuyển xanh khi đang bật. Bấm icon để mở lại, chuột phải để **Pause** hoặc **Quit**. Nút X thoát hẳn.

## 🎯 Ai làm gì

| Vai trò | Việc | Cần biết code? |
| --- | --- | --- |
| Người chơi | Gán nút chuột hoặc phím, đặt chuỗi và thời gian chờ. Theo dõi giá trị kho đồ bằng XèngPOE | Không |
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

## 💰 XèngPOE: kho đồ đáng giá bao nhiêu

Bấm **XèngPOE** ở góc phải trên. App đọc các kho Path of Exile 2 mà bạn đã để công khai, lấy giá từ [poe.ninja](https://poe.ninja/poe2/economy) rồi cho biết cả kho đáng giá bao nhiêu Divine Orb hoặc Chaos Orb. Combo vẫn chạy như thường khi XèngPOE đang tải.

**Bắt đầu**

1. Trong game, bấm chuột phải vào tên kho rồi chọn **Public**. Kho cơ bản không có lựa chọn này, cần Premium Stash Tab hoặc kho chuyên dụng như Currency Stash Tab. [Hướng dẫn kèm hình](https://maxroll.gg/poe2/resources/stash-tab-guide)
2. Trong app, nhập tên tài khoản đủ cả phần số, ví dụ `TenTaiKhoan#1234`, chọn mùa giải, đọc phần cảnh báo rồi bấm **Lưu và tải kho**. Không cần đăng nhập.
3. Đợi lần tải đầu, khoảng 5 đến 20 giây. Các lần sau app chỉ đọc món vừa đổi, thường xong trong vài giây.

**Trên trang có gì**

| Ô | Cho biết |
| --- | --- |
| **Tổng giá trị** | Cả kho đáng giá bao nhiêu, tăng hay giảm so với lần tải trước |
| **Biểu đồ** | Tổng giá trị sau mỗi lần tải. Mỗi tài khoản và mùa giải có lịch sử riêng |
| **Tỷ giá** | Một Divine Orb đổi được bao nhiêu Chaos Orb. Bấm icon để đổi đơn vị cho cả trang |
| **Danh sách** | Currency, đồ xếp chồng và unique, chia theo từng kho, có số lượng, đơn giá và tổng giá |
| **Đang treo bán** | Đồ rare, magic, normal trong Merchant's Tab, theo giá bạn đặt |

Ô tìm ở giữa thanh trên cùng lọc cả hai danh sách theo tên vật phẩm hoặc tên kho. Bấm tên kho để thu gọn, bấm tiêu đề cột để sắp xếp.

**Số liệu được tính thế nào**

- Tổng giá trị chỉ cộng các món trong **Danh sách**. Đồ đang treo bán không cộng vào, vì đó là giá bạn mong muốn, không phải giá thị trường.
- Món poe.ninja chưa có giá hiện **N/A** và tính bằng 0.
- Đồ rare, magic, normal không có giá trên poe.ninja nên chỉ hiện khi đang treo trong Merchant's Tab. Waystone, Precursor Tablet, Djinn Barya và Inscribed Ultimatum cũng vậy.

**Khi nào tải lại**

- Mỗi lần mở trang XèngPOE, trừ khi bạn vừa rời trang hoặc vừa tải xong chưa quá 5 phút. Muốn tải ngay thì bấm nút tròn ở góc phải. Đang tải thì bấm nút đó để dừng.
- Bảng giá tải nhiều nhất mỗi giờ một lần.
- Kho có hơn 170 món phải hiển thị thì lần đầu lâu hơn nhiều, ví dụ 250 món mất hơn 10 phút, 400 món khoảng 20 phút, vì app phải nghỉ giữa chừng để trang giao dịch không chặn mạng của bạn. Mỗi chồng currency tính là một món.

**Dữ liệu** nằm trên máy bạn ở `%LOCALAPPDATA%\PoECombo\xengpoe.db`, gồm tên tài khoản, danh sách đồ, lịch sử giá trị, bảng giá và icon. Muốn xóa, tắt app rồi xóa file đó. Combo không bị ảnh hưởng.

## 🚨 Khuyến cáo

PoE Combo là dự án cá nhân, miễn phí và không có bảo hành. Bạn tự quyết định có dùng hay không và tự chịu rủi ro.

**Tài khoản game**

- **Combo vượt quy định về macro.** Grinding Gear Games yêu cầu mỗi lần gọi macro chỉ làm một hành động trong game, và ghi rõ vi phạm có thể khiến tài khoản bị khóa vĩnh viễn. Muốn thử mà không đụng tới game thì dùng **Test with TXT**.
- **XèngPOE đọc trang giao dịch bằng cách không có trong tài liệu của Grinding Gear Games.** Họ coi việc dò ngược các địa chỉ ngoài tài liệu là vi phạm mục 7i của Điều khoản sử dụng. XèngPOE có thể bị chặn hoặc ngừng chạy bất cứ lúc nào.
- Nguồn: [Developer Docs của Grinding Gear Games](https://www.pathofexile.com/developer/docs), đọc ngày 22/12/2026. Quy định có thể thay đổi, hãy xem lại trước khi dùng.

**Đồ trong kho**

- Kho để **Public** thì ai cũng xem được trên trang giao dịch, kèm tên tài khoản của bạn. Người khác có thể nhắn hỏi mua cả món bạn không định bán.
- Đừng dùng Merchant's Tab để theo dõi đồ muốn giữ. Món trong đó có giá và có thể bị mua thẳng, kể cả khi bạn không ở trong game.
- Muốn dừng thì bỏ chọn **Public** trong game. Tắt hay xóa app không làm kho hết công khai.

**Giới hạn của trang giao dịch**

- Trang đếm chung lượt gọi của cả mạng, gồm app, trình duyệt và các tool khác. Gọi quá nhiều thì cả mạng bị chặn, thường là 10 phút.
- App chỉ dùng tối đa 75% giới hạn mà trang báo và tự nghỉ khi cần. Đừng sửa code để gọi nhanh hơn.

**Phím bạn gõ**

- App nghe bàn phím và chuột của cả máy để nhận nút bắt đầu, nhưng không lưu lại những gì bạn gõ.
- Ngoại lệ: khi cửa sổ thử TXT đang mở, sáu phím gần nhất được ghi vào `input-log.txt` trên máy bạn để dò lỗi, kể cả phím bấm ở cửa sổ khác. Đóng cửa sổ thử trước khi gõ mật khẩu.

**Số liệu và file tải về**

- Giá chỉ là ước tính theo poe.ninja, không phải giá chắc chắn bán được.
- Chỉ tải app từ [trang phát hành](https://github.com/toan-chu/poe-combo/releases). File chưa có chữ ký số nên Windows có thể cảnh báo ở lần mở đầu.
- App không bao giờ hỏi mật khẩu, cookie hay POESESSID. Bản nào hỏi những thứ đó thì không phải của dự án này.

> This product isn't affiliated with or endorsed by Grinding Gear Games in any way.

## ❓ Hỏng thì làm gì

| Hiện tượng | Kiểm tra |
| --- | --- |
| Windows hiện **Windows protected your PC** khi mở app | File chưa có chữ ký số. Nếu đúng là file tải từ trang phát hành thì bấm **More info → Run anyway**. |
| Game đang mở nhưng bấm phím Arm/pause không bật | Chọn đúng file của tiến trình game, có thể khác launcher. Kiểm tra game và app chạy cùng mức quyền. |
| Nút hông không hiện khi ghi nhận | Gán nút thành phím Windows nhận được trong phần mềm của hãng chuột. |
| Tool khác cũng dùng phím Arm/pause | Đổi ô **Arm/pause** sang một phím còn trống. |
| Combo thử không gõ vào Notepad hoặc Word | Dùng cửa sổ mở bằng **Test with TXT** trong PoE Combo. |
| XèngPOE báo **Không thấy món nào** | Tên tài khoản đủ cả phần số, đúng mùa giải, kho đã để **Public** và có đồ. Đồ vừa bỏ vào kho cần vài phút mới lên trang giao dịch. |
| XèngPOE báo **Trang giao dịch tạm chặn** | Trang chặn mọi lượt gọi từ mạng của bạn, thường là 10 phút, vì có quá nhiều lượt gọi từ app, trình duyệt hoặc tool khác. Cứ để đó, app tự đọc tiếp khi hết giờ. |
| XèngPOE đếm ngược vài phút, ví dụ **Đọc tiếp sau 4:10** | App đang nghỉ để trang giao dịch không chặn mạng của bạn. Thường gặp khi kho có nhiều món hoặc khi vừa mở lại app nhiều lần. Cứ để đó, app tự đọc tiếp chỗ dở. |
| XèngPOE báo **Trang giao dịch đang giới hạn** | Trang đếm chung lượt của app, trình duyệt và các tool giao dịch khác trên cùng mạng. Đợi tới giờ ghi trong thông báo rồi bấm nút tải lại. |
| Một món hiện **N/A** ở cột giá | poe.ninja chưa có giá cho món đó, hoặc đó là unique chưa giám định. Món này được tính bằng 0. |
| Vừa đổi cửa sổ trong lúc chờ | Combo bị hủy. Windows chuyển tiêu điểm và gửi phím bằng các thao tác riêng. App kiểm lại cửa sổ trước khi gửi và khi Windows chuyển tiếp phím. |

[Phím mặc định của Awakened PoE Trade](https://snosme.github.io/awakened-poe-trade/quick-start) · [Cách Windows gửi phím](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

## 🏗️ Kiến trúc

Một file EXE, bốn luồng chính. Combo và XèngPOE chạy tách nhau, nên mạng chậm hay trang giao dịch chặn không làm combo trễ.

```mermaid
flowchart TB
    KEYS(["Bàn phím, chuột"])

    subgraph EXE["poe-combo.exe"]
        HOOKS["Luồng poe-hooks<br/>nghe nút, theo dõi cửa sổ"]
        UI["Luồng giao diện<br/>trang Combo và XèngPOE"]
        RUNNER["Luồng poe-runner<br/>kiểm cửa sổ, gửi từng bước"]
        WORKER["Luồng xeng-worker<br/>đọc kho, lấy giá, tính tổng"]
        LIMIT["Bộ đếm lượt gọi"]
    end

    GAME(["Cửa sổ game hoặc TXT"])
    TRADE(["Trang giao dịch PoE 2"])
    NINJA(["poe.ninja"])
    DATA[("Dữ liệu trên máy<br/>settings.json, xengpoe.db")]

    KEYS --> HOOKS
    HOOKS -->|bước đang chờ| RUNNER
    RUNNER --> GAME
    UI -->|cấu hình combo| HOOKS
    UI -->|tải lại, dừng| WORKER
    UI <--> DATA
    WORKER --> LIMIT
    LIMIT --> TRADE
    WORKER --> NINJA
    WORKER --> DATA
```

| Nơi | Việc |
| --- | --- |
| `src/app.rs`, `src/settings.rs`, `src/txt.rs` | Cửa sổ chính, trang Combo, tự lưu cấu hình, cửa sổ thử TXT |
| `src/soft.rs`, `src/morph.rs`, `src/appearance.rs` | Khung trong suốt, khung chìm, nút có đèn và chuyển động khi đổi module |
| `src/combo.rs` | Hàng chờ của từng combo: bước nào tới giờ, khi nào hủy |
| `src/windows_input.rs`, `src/tray.rs` | Nghe phím và chuột, kiểm cửa sổ đích, gửi phím, icon khay |
| `src/xeng/trade.rs`, `limiter.rs` | Đọc kho công khai và giữ số lượt gọi trong giới hạn |
| `src/xeng/prices.rs`, `icons.rs` | Lấy giá từ poe.ninja, tải icon theo link mà poe.ninja trả về |
| `src/xeng/value.rs`, `store.rs` | Tính giá trị, lưu vào SQLite |
| `src/xeng/worker.rs`, `view.rs` | Luồng nền và giao diện của XèngPOE |

- **Không gửi nhầm cửa sổ.** Mỗi bước chỉ được gửi khi cửa sổ đích vẫn đang nhận thao tác. Đổi cửa sổ, bấm Enter hoặc tạm dừng sẽ hủy các bước đang chờ.
- **Một cửa ra trang giao dịch.** Mọi lượt gọi đi qua cùng một bộ đếm, tối đa 22 lượt trong 10 phút và 70 lượt trong 90 phút, kể cả khi trang cho phép nhiều hơn. Mỗi lượt đều ghi rõ tên app, phiên bản và link kho mã này. App không dùng cookie, không giả làm trình duyệt và dừng hẳn khi trang từ chối.
- **Đổi được nguồn dữ liệu.** Phần tính, lưu và giao diện chỉ biết các kiểu chung trong `src/xeng/mod.rs`. Thêm nguồn kho hay nguồn giá khác là viết thêm một `StashSource` hoặc `PriceSource`.
- **Dữ liệu ở lại trên máy.** Cấu hình và số liệu kho nằm trong `%LOCALAPPDATA%\PoECombo`. App không có máy chủ riêng và không gửi thống kê đi đâu.

Chi tiết hơn: [Thiết kế](docs/design.md) · [Spec XèngPOE](docs/specs/2026-12-22-xengpoe.md)

## 🧰 Công nghệ

| Phần | Dùng |
| --- | --- |
| Ngôn ngữ | [Rust](https://rust-lang.org), edition 2024 |
| Giao diện | [egui và eframe](https://github.com/emilk/egui) 0.38 vẽ bằng OpenGL, egui_plot 0.39 cho biểu đồ |
| Nghe và gửi phím | API của Windows qua windows-sys: hook bàn phím và chuột, Raw Input, SendInput |
| Lưu trữ | SQLite nhúng sẵn qua [rusqlite](https://github.com/rusqlite/rusqlite) 0.44, JSON qua serde |
| Mạng | [ureq](https://github.com/algesten/ureq) 3.6, mã hóa bằng TLS có sẵn của Windows |
| Icon vật phẩm | image 0.25, đọc PNG và WebP |
| Kiểm tra | 178 phép thử tự động với trang giao dịch và poe.ninja giả. GitHub Actions kiểm định dạng, lint, phép thử và bản dựng sau mỗi lần push |

## 🛠️ Dựng và phát hành

Cài Rust ổn định và bộ công cụ C++ trong Visual Studio Build Tools cho Windows MSVC. [Cài Rust](https://rust-lang.org/tools/install/)

```powershell
rustup component add rustfmt clippy
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Bản dựng nằm ở `target/release/poe-combo.exe`. Dùng `cargo run --locked` để chạy bản phát triển. SQLite được dựng từ mã C nên cần trình biên dịch C. Bộ công cụ C++ ở trên đã có sẵn; nếu dùng Rust bản GNU thì `gcc` hoặc `clang` phải nằm trong `PATH`.

`.cargo/config.toml` gộp thư viện chạy của Visual C++ vào EXE khi dựng bằng MSVC. Nhờ vậy file phát hành mở được trên máy chưa cài Visual C++ Redistributable.

**Phát hành một bản mới**

1. Đổi `version` trong `Cargo.toml`, chạy `cargo build` một lần để `Cargo.lock` đổi theo.
2. Chạy các lệnh ở trên, rồi mở thử `target/release/poe-combo.exe`.
3. Gộp vào `main`, push và đợi GitHub Actions đạt.
4. Trên GitHub, tạo release mới với tag `vX.Y.Z` từ `main` và đính kèm `poe-combo.exe`. Giữ đúng tên file này, vì link tải ở đầu trang trỏ tới nó.

Muốn thêm tiện ích thì viết thành mô-đun riêng rồi nối vào trang chính ở `src/app.rs`.

Mã nguồn theo [giấy phép MIT](LICENSE). Tên game, ảnh nền và icon vật phẩm thuộc Grinding Gear Games, không thuộc giấy phép MIT. Icon vật phẩm được tải về khi app chạy, không nằm trong EXE hay kho mã này.
