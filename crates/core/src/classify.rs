//! Separates real dev servers from the many other things that listen on TCP.
//!
//! A typical dev machine has dozens of listeners: editor helpers, emulators,
//! CLI tools talking to themselves. Only a handful are servers the user
//! started on purpose, and those are what the main menu should show.

use std::path::Path;

use crate::project::Project;

/// Start of the IANA dynamic range. The OS hands these out for `bind(0)`;
/// nobody types them into a browser, so they are IPC, not dev servers.
const FIRST_EPHEMERAL_PORT: u16 = 49152;

pub fn is_ephemeral(port: u16) -> bool {
    port >= FIRST_EPHEMERAL_PORT
}

/// True when a listener looks like a server the user runs for development.
/// The caller additionally requires a project folder and a killable process.
pub fn looks_like_dev_server(port: u16, exe: Option<&Path>, home: Option<&Path>) -> bool {
    let Some(exe) = exe else { return false };
    if is_ephemeral(port) {
        return false;
    }
    if is_gui_app_binary(exe) {
        return false;
    }
    // Android SDK (emulator, adb, netsimd): started from the project folder
    // on ordinary ports, yet not servers. Other ~/Library paths stay eligible:
    // fnm and pnpm install node there.
    if home.is_some_and(|home| exe.starts_with(home.join("Library/Android"))) {
        return false;
    }
    true
}

/// True for executables inside an app bundle: GUI apps and their helpers
/// (browsers, editors, Docker Desktop). Exception: framework builds of Python
/// ship the interpreter itself as `Python.app`, wherever they live (Xcode,
/// Homebrew, python.org).
pub fn is_gui_app_binary(exe: &Path) -> bool {
    let innermost_bundle = exe
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .filter(|name| name.ends_with(".app"))
        .last();
    innermost_bundle.is_some_and(|bundle| bundle != "Python.app")
}

/// True when the folder a process runs in is plausibly a project the user
/// works on: it holds a project marker, or at least lives in the home
/// directory. Rules out daemons sitting in data directories, e.g. Homebrew
/// postgres in `/opt/homebrew/var/postgresql@16`.
pub fn is_user_project(project: &Project, home: Option<&Path>) -> bool {
    project.marked || home.is_some_and(|home| project.root.starts_with(home))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/Users/dev";

    fn verdict(port: u16, exe: &str) -> bool {
        looks_like_dev_server(port, Some(Path::new(exe)), Some(Path::new(HOME)))
    }

    #[test]
    fn runtimes_on_ordinary_ports_are_dev_servers() {
        assert!(verdict(3000, "/opt/homebrew/bin/node"));
        assert!(verdict(8000, "/usr/bin/python3"));
        assert!(verdict(8080, "/Users/dev/code/api/target/debug/api"));
        assert!(verdict(20128, "/Users/dev/.nvm/versions/node/v22.0.0/bin/node"));
        assert!(verdict(49151, "/opt/homebrew/bin/node"));
    }

    #[test]
    fn ephemeral_ports_are_not() {
        assert!(!verdict(49152, "/opt/homebrew/bin/node"));
        assert!(!verdict(61382, "/Users/dev/.local/bin/claude"));
    }

    #[test]
    fn app_bundles_are_not() {
        assert!(!verdict(9222, "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"));
        assert!(!verdict(5432, "/Applications/Docker.app/Contents/MacOS/com.docker.backend"));
        assert!(!verdict(3000, "/Users/dev/Applications/Tool.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper"));
    }

    #[test]
    fn python_framework_interpreter_is_a_runtime_not_an_app() {
        assert!(verdict(8000, "/opt/homebrew/Cellar/python@3.12/3.12.4/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python"));
        assert!(verdict(8000, "/Applications/Xcode.app/Contents/Developer/Library/Frameworks/Python3.framework/Versions/3.9/Resources/Python.app/Contents/MacOS/Python"));
    }

    #[test]
    fn a_folder_merely_containing_app_in_its_name_still_counts() {
        assert!(verdict(3000, "/Users/dev/code/my.app.server/bin/run"));
        assert!(verdict(3000, "/Users/dev/code/webapp/server"));
    }

    #[test]
    fn android_sdk_tools_are_not_but_node_managers_are() {
        assert!(!verdict(5554, "/Users/dev/Library/Android/sdk/emulator/qemu/darwin-aarch64/qemu-system-aarch64"));
        assert!(!verdict(5037, "/Users/dev/Library/Android/sdk/platform-tools/adb"));
        assert!(verdict(3000, "/Users/dev/Library/Application Support/fnm/node-versions/v22.1.0/installation/bin/node"));
        assert!(verdict(3000, "/Users/dev/Library/pnpm/nodejs/22.1.0/bin/node"));
    }

    #[test]
    fn user_projects_need_a_marker_or_a_home_folder() {
        let home = Some(Path::new(HOME));
        let project = |root: &str, marked| Project { name: "x".into(), root: root.into(), marked };
        assert!(is_user_project(&project("/Volumes/work/shop", true), home));
        assert!(is_user_project(&project("/Users/dev/Downloads", false), home));
        assert!(!is_user_project(&project("/opt/homebrew/var/postgresql@16", false), home));
        assert!(!is_user_project(&project("/opt/homebrew/var/postgresql@16", false), None));
    }

    #[test]
    fn unknown_executable_is_not() {
        assert!(!looks_like_dev_server(3000, None, None));
    }
}
