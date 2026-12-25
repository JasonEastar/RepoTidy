# RepoTidy

App thanh menu macOS viết bằng Rust: xem các dev server đang chạy, mở trình duyệt hoặc tắt chúng. Giao diện là menu gốc của macOS (AppKit qua `objc2`), không webview, không Electron/Tauri.

## Tính năng (bản 1)

- Liệt kê cổng TCP đang listen: cổng, tên dự án (suy từ thư mục chạy), RAM, thời gian chạy.
- Menu chính chỉ hiện dev server thật; mọi thứ còn lại nằm trong "Cổng khác".
- Chấm xanh = chỉ localhost, chấm cam = mở ra mạng LAN, ổ khoá = tiến trình được bảo vệ.
- Mỗi dòng có submenu: mở trình duyệt (phím 1–9 khi menu đang mở), sao chép URL, hiện thư mục, tắt server.
- Tắt server luôn hỏi xác nhận; giữ ⌥ để buộc tắt. Tiến trình hệ thống bị chặn.
- Chỉ quét khi mở menu. Không timer, không polling.

## Build và chạy

Cần Rust (rustup) và Xcode Command Line Tools. macOS 14.4 trở lên.

```sh
scripts/bundle.sh              # tạo release/RepoTidy.app (ký ad-hoc)
open release/RepoTidy.app
cargo test --workspace         # unit test + test tích hợp với socket và tiến trình thật
scripts/measure.sh 30          # đo dung lượng, RAM, CPU nghỉ, thời gian quét
release/RepoTidy.app/Contents/MacOS/RepoTidy --dump-menu   # in cấu trúc menu ra terminal
```

## Cấu trúc

```
crates/core   repotidy-core: logic không phụ thuộc UI
  sys.rs        bọc libproc, toàn bộ unsafe của crate
  scan.rs       quét cổng listen, gom thông tin tiến trình
  classify.rs   phân biệt dev server với các listener khác
  project.rs    suy tên dự án từ cwd
  guard.rs      luật chặn tắt tiến trình
  kill.rs       tắt tiến trình, kiểm tra lại danh tính trước khi gửi tín hiệu
  format.rs     định dạng dung lượng, thời lượng
crates/app    binary thanh menu
  main.rs             NSStatusItem + vòng lặp chính
  menu_controller.rs  delegate của menu và các action
  menu_builder.rs     dựng NSMenu từ kết quả quét
  menu_text.rs        chữ trên từng dòng (thuần, có test)
  dialogs.rs          hộp thoại xác nhận
  strings.rs          toàn bộ chuỗi giao diện
  menu_dump.rs        cờ --dump-menu
scripts/      bundle.sh, measure.sh
```

Tính năng dọn thư mục phụ thuộc sau này sẽ là module mới trong `crates/core`, dùng lại `project.rs` và `format.rs`.

## Thế nào là "dev server"

Một listener vào menu chính khi đủ cả ba điều kiện:

1. Tiến trình chạy từ một thư mục dự án: có file đánh dấu (`package.json`, `Cargo.toml`, `.git`…) hoặc ít nhất nằm trong thư mục home (không tính chính home và `/`).
2. Cổng dưới 49152 (dải trên là cổng hệ điều hành tự cấp cho IPC).
3. File thực thi không nằm trong bundle `.app` (trừ `Python.app` của Python framework) và không thuộc Android SDK (`~/Library/Android`).

## Luật chặn tắt

Không bao giờ gửi tín hiệu tới: PID ≤ 1, chính RepoTidy, tiến trình của người dùng khác, file thực thi dưới `/System`, `/usr/libexec`, `/usr/sbin`, `/sbin`, `/Library/Apple`, hoặc tiến trình không đọc được đường dẫn. Trước khi tắt, PID được đối chiếu lại với thời điểm khởi động để tránh PID bị tái sử dụng.

## Giới hạn

- Không có quyền root nên chỉ thấy tiến trình của người dùng hiện tại.
- Tên mã file Rust theo snake_case (quy ước của ngôn ngữ), không phải kebab-case.
- Chưa có icon app, chưa notarize, chưa tự khởi động cùng máy.
