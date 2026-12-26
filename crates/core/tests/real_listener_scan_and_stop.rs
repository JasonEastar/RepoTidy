//! End-to-end against the real OS: real sockets, real child processes.

use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use repotidy_core::kill::{is_running, stop, wait_for_exit};
use repotidy_core::{Blocked, KillError, Server, Signal, scan};

fn find(port: u16) -> Option<Server> {
    scan().into_iter().find(|server| server.port == port)
}

#[test]
fn finds_own_loopback_listener_with_process_facts() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = find(port).expect("own listener must be found");
    assert_eq!(server.pid, std::process::id() as i32);
    assert!(!server.exposed, "127.0.0.1 is not exposed");
    assert_eq!(server.cwd.as_deref(), Some(std::env::current_dir().unwrap().canonicalize().unwrap().as_path()));
    assert_eq!(server.project.as_ref().map(|p| p.name.as_str()), Some("core"), "crate dir holds Cargo.toml");
    assert!(server.memory_bytes.unwrap() > 100_000);
    assert!(server.started_at > 1_700_000_000);
    assert_eq!(server.exe, Some(std::env::current_exe().unwrap()));
    assert_eq!(server.blocked, Some(Blocked::OwnProcess));
    assert_eq!(server.url(), format!("http://localhost:{port}"));

    drop(listener);
    assert!(find(port).is_none(), "closed listener must disappear");
}

#[test]
fn wildcard_listeners_are_exposed_on_ipv4_and_ipv6() {
    let v4 = TcpListener::bind("0.0.0.0:0").unwrap();
    assert!(find(v4.local_addr().unwrap().port()).unwrap().exposed);

    let v6 = TcpListener::bind("[::]:0").unwrap();
    assert!(find(v6.local_addr().unwrap().port()).unwrap().exposed);

    let v6_loopback = TcpListener::bind("[::1]:0").unwrap();
    assert!(!find(v6_loopback.local_addr().unwrap().port()).unwrap().exposed);
}

#[test]
fn connected_sockets_are_not_reported_as_listeners() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let client_port = client.local_addr().unwrap().port();
    assert!(find(client_port).is_none());
}

#[test]
fn refuses_to_stop_itself() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = find(listener.local_addr().unwrap().port()).unwrap();
    assert!(matches!(stop(server.process(), Signal::Terminate), Err(KillError::Blocked(Blocked::OwnProcess))));
}

/// A free port below the ephemeral range, like a hand-picked dev port.
/// Tests run in parallel, so each call starts from its own slice of ports.
fn free_low_port() -> u16 {
    static NEXT_SLICE: AtomicU16 = AtomicU16::new(0);
    let slice = NEXT_SLICE.fetch_add(1, Ordering::Relaxed);
    let seed = 20_000 + (std::process::id() % 10_000) as u16 + slice * 100;
    (seed..seed + 100)
        .find(|&port| TcpListener::bind(("127.0.0.1", port)).is_ok())
        .expect("no free port")
}

/// Spawns a real server process (`nc -l`) and waits until the scan sees it.
fn spawn_server() -> (std::process::Child, Server) {
    let port = free_low_port();
    let child = Command::new("/usr/bin/nc")
        .args(["-l", "127.0.0.1", &port.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(server) = find(port) {
            return (child, server);
        }
        assert!(Instant::now() < deadline, "nc never started listening");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn stops_a_real_child_server() {
    let (mut child, server) = spawn_server();
    assert_eq!(server.pid, child.id() as i32);
    assert_eq!(server.process_name, "nc");
    assert_eq!(server.blocked, None);
    assert!(server.is_dev_server(), "nc on a low port from a project folder");
    assert!(is_running(server.process()));

    stop(server.process(), Signal::Terminate).unwrap();
    // The child is a zombie until reaped below: it must already count as exited.
    assert!(wait_for_exit(server.process(), Duration::from_secs(3)));
    assert!(!child.wait().unwrap().success());
    assert!(find(server.port).is_none());

    // Stopping an already-gone process is not an error.
    stop(server.process(), Signal::Kill).unwrap();
}

#[test]
fn stale_scan_result_never_hits_a_reused_pid() {
    let (mut child, mut server) = spawn_server();
    // Same pid, different start time: what pid reuse looks like.
    server.started_at -= 1;
    assert!(matches!(stop(server.process(), Signal::Kill), Err(KillError::ProcessChanged)));
    assert!(!is_running(server.process()));
    assert!(child.try_wait().unwrap().is_none(), "the live process must be untouched");
    child.kill().unwrap();
    child.wait().unwrap();
}
