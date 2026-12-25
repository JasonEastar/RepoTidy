//! Decides which processes must never be killed from the menu.

use std::path::Path;

/// Why a process is off limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// launchd / kernel, or an Apple system binary.
    System,
    /// Owned by another user (root daemons included).
    OtherUser,
    /// RepoTidy itself.
    OwnProcess,
    /// Executable path unreadable: identity unknown, so hands off.
    Unknown,
}

/// Apple-owned locations. `/usr/bin` and `/usr/local` stay killable on
/// purpose: `python3 -m http.server`, `ruby`, `nc` live there.
const SYSTEM_PREFIXES: &[&str] = &["/System/", "/usr/libexec/", "/usr/sbin/", "/sbin/", "/Library/Apple/"];

pub struct Subject<'a> {
    pub pid: i32,
    pub uid: u32,
    pub exe: Option<&'a Path>,
}

pub struct Viewer {
    pub pid: i32,
    pub uid: u32,
}

pub fn check(subject: &Subject, viewer: &Viewer) -> Option<Blocked> {
    if subject.pid <= 1 {
        return Some(Blocked::System);
    }
    if subject.pid == viewer.pid {
        return Some(Blocked::OwnProcess);
    }
    if subject.uid != viewer.uid {
        return Some(Blocked::OtherUser);
    }
    let Some(exe) = subject.exe else {
        return Some(Blocked::Unknown);
    };
    let exe = exe.to_string_lossy();
    if SYSTEM_PREFIXES.iter().any(|prefix| exe.starts_with(prefix)) {
        return Some(Blocked::System);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: Viewer = Viewer { pid: 4242, uid: 501 };

    fn verdict(pid: i32, uid: u32, exe: Option<&str>) -> Option<Blocked> {
        check(&Subject { pid, uid, exe: exe.map(Path::new) }, &ME)
    }

    #[test]
    fn dev_servers_are_killable() {
        for exe in [
            "/opt/homebrew/bin/node",
            "/usr/bin/python3",
            "/usr/local/bin/ruby",
            "/Users/dev/app/target/debug/api",
            "/Applications/Docker.app/Contents/MacOS/com.docker.backend",
        ] {
            assert_eq!(verdict(900, 501, Some(exe)), None, "{exe}");
        }
    }

    #[test]
    fn system_binaries_are_blocked() {
        for exe in [
            "/System/Library/CoreServices/ControlCenter.app/Contents/MacOS/ControlCenter",
            "/usr/libexec/rapportd",
            "/usr/sbin/cupsd",
            "/sbin/launchd",
            "/Library/Apple/System/Library/CoreServices/XProtect.app/Contents/MacOS/XProtect",
        ] {
            assert_eq!(verdict(900, 501, Some(exe)), Some(Blocked::System), "{exe}");
        }
    }

    #[test]
    fn prefix_must_match_a_whole_directory() {
        assert_eq!(verdict(900, 501, Some("/SystemTools/bin/server")), None);
        assert_eq!(verdict(900, 501, Some("/usr/sbin-extra/server")), None);
    }

    #[test]
    fn launchd_and_kernel_are_blocked_whatever_the_path() {
        assert_eq!(verdict(1, 501, Some("/opt/homebrew/bin/node")), Some(Blocked::System));
        assert_eq!(verdict(0, 501, None), Some(Blocked::System));
    }

    #[test]
    fn other_users_and_self_are_blocked() {
        assert_eq!(verdict(900, 0, Some("/opt/homebrew/bin/nginx")), Some(Blocked::OtherUser));
        assert_eq!(verdict(4242, 501, Some("/Applications/RepoTidy.app/Contents/MacOS/repotidy")), Some(Blocked::OwnProcess));
    }

    #[test]
    fn unknown_executable_is_blocked() {
        assert_eq!(verdict(900, 501, None), Some(Blocked::Unknown));
    }
}
