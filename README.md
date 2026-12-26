# RepoTidy

App thanh menu macOS viết bằng Rust để dọn máy dev theo từng dự án: cái gì đang chạy mà bạn quên, cái gì đang ngốn RAM, cái gì chiếm ổ đĩa mà xoá được an toàn. Giao diện là menu gốc của macOS (AppKit qua `objc2`), không webview, không Electron/Tauri.

## Tính năng

**Dev server**
- Liệt kê cổng TCP đang listen: cổng, tên dự án (suy từ thư mục chạy), RAM, thời gian chạy.
- Menu chính chỉ hiện dev server thật; mọi thứ còn lại nằm trong "Cổng khác".
- Icon trạng thái: chấm xanh = chỉ localhost, chấm cam = mở ra mạng LAN, đồng hồ vàng = chạy quá 3 ngày, hộp xanh dương = container Docker, ổ khoá = tiến trình được bảo vệ.
- Submenu mỗi dòng: mở trình duyệt (phím 1–9 khi menu đang mở), sao chép URL, hiện thư mục, tắt server. Giữ ⌥ để buộc tắt.
- Dự án có nhiều server: "Tắt cả N server của dự án".
- Server mở ra LAN: sao chép URL theo IP mạng nội bộ, hiện mã QR để mở trên điện thoại.
- Cổng do Docker publish hiện theo tên container và image; "Dừng container" chỉ dừng container đó, không đụng tới Docker.

**Ngốn RAM**
- Các tiến trình nền từ 300 MB trở lên (giả lập, build daemon, phiên CLI, server), lớn nhất trước. App có cửa sổ (trình duyệt, editor) không được liệt kê vì bạn tự thoát được.

**Dọn dẹp** (cửa sổ riêng, mở từ "Dọn node_modules, cache…")
- Ba tab: node_modules, Build & khác, Cache công cụ. Tick nhiều mục rồi chuyển vào Thùng rác một lần.
- Thư mục dự án tạo lại được: `node_modules`, `.next`, `.nuxt`, `.turbo`, `target` (Rust), `.venv`/`venv`, `Pods`. Chỉ tính khi có file đánh dấu dự án nằm cạnh (`package.json`, `Cargo.toml`, …).
- Cache công cụ: Xcode DerivedData, cache simulator, Gradle, npm, Yarn, pnpm, Homebrew, pip, CocoaPods, Cargo registry.
- Xếp theo dung lượng, kèm thời gian dự án không được đụng tới: tính theo file sửa gần nhất trong cả dự án (hoặc cả repo git chứa nó), không kể thư mục phụ thuộc và thư mục ẩn.
- "Chọn dự án cũ hơn 30 ngày" tick sẵn những dự án lâu không sửa trong tab đang xem.
- Xoá là chuyển vào Thùng rác, luôn hỏi xác nhận. Dự án đang có server chạy thì bị khoá.
- Tự quét mọi thư mục trong home của người đang dùng máy và mọi ổ đĩa ngoài đang cắm, không cần cấu hình. Bỏ qua thư mục ẩn, Library, Applications, Movies, Music, Pictures, Public, bundle ứng dụng, ổ mạng, ổ chỉ đọc và ổ Time Machine. Kết quả giữ 10 phút.
- Lần đầu macOS sẽ hỏi quyền đọc Documents, Desktop, Downloads. Từ chối thì cửa sổ báo thư mục nào bị chặn.

**Khác**
- "Mở cùng máy" bật/tắt ngay trong menu.
- Cổng và RAM chỉ quét khi mở menu. Không polling; timer duy nhất chỉ sống trong lúc đang quét ổ đĩa.

## Build và chạy

Cần Rust (rustup) và Xcode Command Line Tools. macOS 14.4 trở lên.

```sh
scripts/bundle.sh              # tạo release/RepoTidy.app (ký ad-hoc)
scripts/bundle.sh --universal  # bản cho cả Apple Silicon lẫn Intel, kèm release/RepoTidy.zip
open release/RepoTidy.app
cargo test --workspace         # unit test + test tích hợp với socket, tiến trình, thư mục thật
scripts/measure.sh 30          # đo dung lượng, RAM, CPU nghỉ, thời gian quét
swift scripts/make-icon.swift  # vẽ lại assets/AppIcon.icns

# Chẩn đoán, chỉ đọc (BIN=release/RepoTidy.app/Contents/MacOS/RepoTidy)
$BIN --open-cleanup                         # chạy app và mở sẵn cửa sổ dọn dẹp
$BIN --dump-menu                            # in menu chính
$BIN --dump-cleanup [thư-mục…]              # quét và liệt kê những gì dọn được
$BIN --snapshot-cleanup <tiền-tố> [thư-mục…] # chụp cửa sổ dọn dẹp ra PNG
```

## Dùng trên máy Mac khác

1. Chạy `scripts/bundle.sh --universal`, chép `release/RepoTidy.zip` sang máy kia, giải nén rồi kéo app vào Applications.
2. App chưa notarize nên lần đầu macOS sẽ chặn. Vào System Settings → Privacy & Security → Open Anyway.
3. Bấm Cho phép khi macOS hỏi quyền đọc thư mục.

Máy kia cần macOS 14.4 trở lên, không cần cài Rust, git hay Xcode.

## Cấu trúc

```
crates/core   repotidy-core: logic không phụ thuộc UI
  sys.rs        bọc libproc
  scan.rs       quét cổng listen, gom thông tin tiến trình
  classify.rs   phân biệt dev server với các listener khác
  project.rs    suy tên dự án từ cwd
  guard.rs      luật chặn tắt tiến trình
  kill.rs       tắt tiến trình, kiểm tra lại danh tính trước khi gửi tín hiệu
  process.rs    danh tính tiến trình, danh sách ngốn RAM
  docker.rs     ánh xạ cổng sang container qua socket Docker
  netif.rs      IP mạng nội bộ
  cleanup.rs    tìm thư mục tạo lại được trong dự án
  git_index.rs  thư mục có được commit vào git không (đọc thẳng index)
  disk.rs       dung lượng thư mục, danh sách cache công cụ
  format.rs     định dạng dung lượng, thời lượng
crates/app    binary thanh menu
  main.rs             NSStatusItem + vòng lặp chính
  menu_controller.rs  delegate của menu, đích của action
  actions.rs          xử lý khi chọn một mục
  menu_builder.rs     menu chính (server, cổng khác, ngốn RAM)
  cleanup_window.rs   điều khiển cửa sổ Dọn dẹp, timer quét
  cleanup_view.rs     bố cục cửa sổ
  cleanup_row.rs      một dòng trong danh sách
  cleanup_trash.rs    xác nhận rồi chuyển vào Thùng rác
  cleanup_state.rs    kết quả quét, mục đang chọn, luồng quét nền
  menu_kit.rs         mảnh ghép dùng chung: item, tiêu đề, icon
  menu_text.rs        chữ trên từng dòng (thuần, có test)
  stop_flow.rs        xác nhận rồi tắt tiến trình / container
  system.rs           Thùng rác, clipboard, mở cùng máy
  qr.rs               mã QR
  dialogs.rs          hộp thoại
  strings.rs          toàn bộ chuỗi giao diện
  diagnostics.rs      các cờ --dump-*, --snapshot-cleanup
scripts/      bundle.sh, measure.sh, make-icon.swift
assets/       AppIcon.icns
```

## Thế nào là "dev server"

Một listener vào menu chính khi là cổng do container publish, hoặc đủ cả ba điều kiện:

1. Tiến trình chạy từ một thư mục dự án: có file đánh dấu (`package.json`, `Cargo.toml`, `.git`…) hoặc ít nhất nằm trong thư mục home (không tính chính home, `~/Library` và `/`).
2. Cổng dưới 49152 (dải trên là cổng hệ điều hành tự cấp cho IPC).
3. File thực thi không nằm trong bundle `.app` (trừ `Python.app` của Python framework) và không thuộc Android SDK (`~/Library/Android`).

## Luật an toàn

- **Tắt tiến trình:** không bao giờ gửi tín hiệu tới PID ≤ 1, chính RepoTidy, tiến trình của người dùng khác, file thực thi dưới `/System`, `/usr/libexec`, `/usr/sbin`, `/sbin`, `/Library/Apple`, hoặc tiến trình không đọc được đường dẫn. Trước khi tắt, PID được đối chiếu lại với thời điểm khởi động để tránh PID bị tái sử dụng.
- **Xoá thư mục:** chỉ những thư mục khớp tên trong danh sách, có file đánh dấu dự án nằm cạnh và không được commit vào git (kiểm tra lại ngay trước khi xoá), hoặc cache công cụ trong danh sách cố định. Không đi theo symlink, không vào thư mục ẩn. Luôn chuyển vào Thùng rác, không xoá vĩnh viễn.

## Giới hạn

- Không có quyền root nên chỉ thấy tiến trình của người dùng hiện tại.
- Hai tiến trình khác nhau cùng một cổng (một IPv4, một IPv6) thì chỉ hiện cái cũ hơn.
- Khoá xoá chỉ nhận biết server đang listen; build đang chạy mà không mở cổng thì app không biết, hộp thoại có nhắc.
- Dung lượng trả về sau khi đổ Thùng rác, không phải ngay lúc bấm.
- App ký ad-hoc nên mỗi lần build lại macOS có thể hỏi lại quyền đọc thư mục.
- Tên file Rust theo snake_case (quy ước của ngôn ngữ).
- Chưa notarize: máy khác tải về sẽ bị Gatekeeper chặn.

## Giấy phép

[MIT](LICENSE)
