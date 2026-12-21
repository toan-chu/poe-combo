# PoE Combo

> Ứng dụng Rust trên Windows cho người chơi PoE cần thao tác bằng một tay hoặc bấm ít nút hơn.

## Lệnh

- Cài các thành phần kiểm: `rustup component add rustfmt clippy`.
- Dựng và chạy: `cargo run --locked`.
- Phép thử: `cargo test --locked`. Kiểm một phần: `cargo test --locked combo::tests`.
- Định dạng và lint: `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`.
- Phát hành: `cargo build --locked --release`.

## Tài liệu của dự án

- `docs/design.md` ghi phạm vi, kiến trúc, dữ liệu và các phép thử.
- `docs/progress.md` ghi kết quả xác minh và phần còn chờ.
- `docs/tasks/` giữ phiếu việc. Chuyển phiếu đã hoàn thành vào `docs/tasks/done/`.
- `docs/media/background.png` là ảnh nền duy nhất, được nhúng vào EXE theo quyết định của chủ repo. Ảnh thuộc Grinding Gear Games và không nằm trong giấy phép MIT.

## Đọc gì khi bắt đầu

- Đọc file này, `docs/progress.md` và phiếu đang làm. Mở `docs/design.md` khi đổi kiến trúc hoặc giao diện giữa các phần.

## Phần việc

- Mỗi phần việc có đầu vào, đầu ra, phép thử, người thực hiện và kết quả. Một việc một nhánh, commit nhỏ và rõ.
- Khi đổi hành vi nhập liệu hoặc cửa sổ đích, chạy phép thử tự động cho phần bị ảnh hưởng và thử thật với TXT. Nếu chưa kiểm bằng mắt hoặc chưa chạy trong game, ghi rõ trong báo cáo.

## Git và pull request

- GitHub Actions chạy kiểm định dạng, lint, phép thử và bản dựng trên Windows. Chủ repo duyệt việc đẩy nhánh, mở pull request và gộp.
- Giữ thiết lập cá nhân và bí mật ngoài kho Git. Không thêm ảnh khác ngoài ảnh nền ở trên. Mã nguồn theo MIT.

## Quy ước riêng của dự án

- Enter dành riêng cho việc dừng combo và được chuyển tiếp bình thường. Sau chat hoặc Alt+Tab cần chủ động bật lại.
- Các trang tiện ích mới nằm thành mô-đun riêng. Luồng nhập liệu của Windows dùng và kiểm danh tính cửa sổ bằng nơi phù hợp, tránh kéo logic này vào thành phần giao diện.
- Tài liệu và phiếu viết tiếng Việt, tên mã và tên file giữ nguyên.
