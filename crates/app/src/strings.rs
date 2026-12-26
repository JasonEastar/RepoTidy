//! Every user-facing string, in one place.

use repotidy_core::Blocked;

pub const APP_NAME: &str = "RepoTidy";
pub const OK: &str = "OK";
pub const CANCEL: &str = "Huỷ";
pub const QUIT: &str = "Thoát RepoTidy";
pub const LAUNCH_AT_LOGIN: &str = "Mở cùng máy";
pub const LOGIN_FAILED_TITLE: &str = "Không đổi được cài đặt mở cùng máy";

// Servers
pub const SECTION_DEV: &str = "Dev server đang chạy";
pub const EMPTY: &str = "Không có dev server nào đang chạy";
pub const OPEN_BROWSER: &str = "Mở trong trình duyệt";
pub const COPY_URL: &str = "Sao chép URL";
pub const COPY_LAN_URL: &str = "Sao chép URL mạng LAN";
pub const SHOW_QR: &str = "Hiện mã QR cho điện thoại…";
pub const QR_BODY: &str = "Quét bằng điện thoại cùng mạng Wi-Fi.";
pub const REVEAL_FOLDER: &str = "Hiện thư mục trong Finder";
pub const STOP: &str = "Tắt server…";
pub const FORCE_STOP: &str = "Buộc tắt ngay…";
pub const STOP_CONTAINER: &str = "Dừng container…";
pub const EXPOSED: &str = "Mở ra mạng LAN";

// Stop dialogs
pub const CONFIRM_STOP: &str = "Tắt";
pub const CONFIRM_FORCE: &str = "Buộc tắt";
pub const LEAVE_RUNNING: &str = "Để yên";
pub const FORCE_NOTE: &str = "Tiến trình bị dừng ngay, không kịp dọn dẹp.";
pub const STILL_RUNNING_TITLE: &str = "Tiến trình chưa chịu tắt";
pub const STILL_RUNNING_BODY: &str =
    "Tiến trình không phản hồi yêu cầu tắt. Buộc tắt sẽ dừng ngay lập tức, dữ liệu chưa lưu có thể mất.";
pub const STOP_FAILED_TITLE: &str = "Không tắt được";
pub const PROCESS_CHANGED: &str = "Tiến trình đã thay đổi kể từ lúc mở menu. Hãy mở lại menu và thử lại.";
pub const CONTAINER_BODY: &str = "Docker sẽ dừng container này. Dữ liệu trong volume được giữ nguyên.";

// Memory
pub const KILL_PROCESS: &str = "Tắt tiến trình…";

// Cleanup
pub const CLEANUP: &str = "Dọn node_modules, cache…";
pub const CLOSE_WINDOW: &str = "Đóng cửa sổ";
pub const CLEANUP_WINDOW: &str = "Dọn dẹp";
/// Tab names, in the order of `Category::ALL`.
pub const TABS: [&str; 3] = ["node_modules", "Build & khác", "Cache công cụ"];
pub const SCANNING: &str = "Đang quét các dự án…";
pub const NOTHING_TO_CLEAN: &str = "Không có gì để dọn ở đây";
pub const NOT_ALL_READABLE: &str = "Chưa đọc được hết dự án. Hãy cấp quyền rồi bấm Quét lại.";
pub const SELECT_ALL: &str = "Chọn tất cả";
pub const GRANT_ACCESS: &str = "Cấp quyền…";
pub const LOCKED: &str = "Đang chạy server";
pub const RESCAN: &str = "Quét lại";
pub const CONFIRM_TRASH: &str = "Chuyển vào Thùng rác";
pub const TRASH_NOTE_ARTIFACT: &str =
    "Thư mục này tạo lại được bằng lệnh cài đặt hoặc build của dự án. Đừng xoá khi dự án đang build. Dung lượng được trả lại khi bạn đổ Thùng rác.";
pub const TRASH_NOTE_CACHE: &str =
    "Công cụ sẽ tự tải hoặc build lại khi cần, lần chạy kế tiếp sẽ chậm hơn và cần mạng. Đừng xoá khi đang build. Dung lượng được trả lại khi bạn đổ Thùng rác.";
pub const TRASH_FAILED_TITLE: &str = "Không chuyển được vào Thùng rác";
pub const NO_LONGER_DELETABLE: &str = "Thư mục đã thay đổi từ lúc quét, hãy quét lại";
pub const LOCKED_BY_SERVER: &str = "Dự án đang có server chạy — tắt server trước";

pub fn others(count: usize) -> String {
    format!("Cổng khác ({count})")
}

pub fn heavy(count: usize, total: &str) -> String {
    format!("Ngốn RAM ({count}) · {total}")
}

pub fn stop_project(name: &str, count: usize) -> String {
    format!("Tắt cả {count} server của {name}…")
}

pub fn stop_project_title(name: &str, count: usize) -> String {
    format!("Tắt cả {count} server của {name}?")
}

pub fn still_running(count: usize) -> String {
    format!("{count} tiến trình chưa chịu tắt. Mở lại menu và dùng “Buộc tắt ngay” (giữ ⌥) cho từng cái.")
}

pub fn stop_title(what: &str, force: bool) -> String {
    format!("{} {what}?", if force { "Buộc tắt" } else { "Tắt" })
}

pub fn container_title(name: &str) -> String {
    format!("Dừng container {name}?")
}

pub fn trash_title(count: usize, total: &str) -> String {
    format!("Chuyển {count} mục ({total}) vào Thùng rác?")
}

pub fn and_more(count: usize) -> String {
    format!("… và {count} mục nữa")
}

/// "node_modules · 8.1 GB"; just the name while nothing was found.
pub fn tab(index: usize, bytes: u64) -> String {
    match bytes {
        0 => TABS[index].to_owned(),
        bytes => format!("{} · {}", TABS[index], repotidy_core::format::bytes(bytes)),
    }
}

pub fn select_stale(days: u64) -> String {
    format!("Chọn dự án cũ hơn {days} ngày")
}

pub fn found(count: usize) -> String {
    format!("{count} mục")
}

pub fn selected(count: usize, total: &str) -> String {
    format!("Đã chọn {count} mục · {total}")
}

pub fn denied(folders: &str) -> String {
    format!("macOS chưa cho đọc: {folders}")
}

pub fn blocked(reason: Blocked) -> &'static str {
    match reason {
        Blocked::System => "Tiến trình hệ thống — không thể tắt",
        Blocked::OtherUser => "Thuộc người dùng khác — không thể tắt",
        Blocked::OwnProcess => "Chính là RepoTidy",
        Blocked::Unknown => "Không xác định được tiến trình — không thể tắt",
    }
}
