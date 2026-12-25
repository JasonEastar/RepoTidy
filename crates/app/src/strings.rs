//! Every user-facing string, in one place.

use repotidy_core::{Blocked, Server};

pub const APP_NAME: &str = "RepoTidy";
pub const SECTION_DEV: &str = "Dev server đang chạy";
pub const EMPTY: &str = "Không có dev server nào đang chạy";
pub const OPEN_BROWSER: &str = "Mở trong trình duyệt";
pub const COPY_URL: &str = "Sao chép URL";
pub const REVEAL_FOLDER: &str = "Hiện thư mục trong Finder";
pub const STOP: &str = "Tắt server…";
pub const FORCE_STOP: &str = "Buộc tắt ngay…";
pub const QUIT: &str = "Thoát RepoTidy";
pub const EXPOSED: &str = "Mở ra mạng LAN";
pub const CANCEL: &str = "Huỷ";
pub const CONFIRM_STOP: &str = "Tắt server";
pub const CONFIRM_FORCE: &str = "Buộc tắt";
pub const LEAVE_RUNNING: &str = "Để yên";
pub const OK: &str = "OK";
pub const STILL_RUNNING_TITLE: &str = "Server chưa chịu tắt";
pub const STILL_RUNNING_BODY: &str =
    "Tiến trình không phản hồi yêu cầu tắt. Buộc tắt sẽ dừng ngay lập tức, dữ liệu chưa lưu có thể mất.";
pub const STOP_FAILED_TITLE: &str = "Không tắt được server";
pub const PROCESS_CHANGED: &str = "Tiến trình đã thay đổi kể từ lúc mở menu. Hãy mở lại menu và thử lại.";

pub fn others(count: usize) -> String {
    format!("Cổng khác ({count})")
}

pub fn confirm_title(server: &Server, force: bool) -> String {
    let verb = if force { "Buộc tắt" } else { "Tắt" };
    format!("{verb} {} trên cổng {}?", server.display_name(), server.port)
}

pub fn confirm_body(server: &Server, force: bool) -> String {
    let mut body = format!("{} · PID {}", server.process_name, server.pid);
    if let Some(cwd) = &server.cwd {
        body.push_str(&format!("\n{}", crate::menu_text::short_path(cwd)));
    }
    if force {
        body.push_str("\n\nTiến trình bị dừng ngay, không kịp dọn dẹp.");
    }
    body
}

pub fn blocked(reason: Blocked) -> &'static str {
    match reason {
        Blocked::System => "Tiến trình hệ thống — không thể tắt",
        Blocked::OtherUser => "Thuộc người dùng khác — không thể tắt",
        Blocked::OwnProcess => "Chính là RepoTidy",
        Blocked::Unknown => "Không xác định được tiến trình — không thể tắt",
    }
}
