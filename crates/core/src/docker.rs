//! Maps published ports to Docker containers through the Engine API socket.
//!
//! Without this every container port shows up as the Docker backend process,
//! and "stop" would mean killing Docker as a whole.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

/// The menu is waiting while we talk to the daemon: give up quickly.
const TIMEOUT: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
}

/// Process names of container runtimes that expose a Docker-compatible socket.
pub fn is_runtime_process(process_name: &str) -> bool {
    let name = process_name.to_lowercase();
    ["docker", "orbstack", "colima", "limactl"].iter().any(|runtime| name.contains(runtime))
}

/// Host TCP port -> running container publishing it. Empty when no daemon answers.
pub fn published_ports(home: Option<&Path>) -> HashMap<u16, Container> {
    sockets(home)
        .iter()
        .find_map(|socket| request(socket, "GET", "/containers/json").ok())
        .map(|body| parse_containers(&body))
        .unwrap_or_default()
}

/// Asks the daemon to stop a container (SIGTERM, then SIGKILL after 5 s).
/// Blocks until the container is down: call it off the main thread.
pub fn stop(home: Option<&Path>, container_id: &str) -> std::io::Result<()> {
    if container_id.is_empty() || !container_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(std::io::Error::other("unexpected container id"));
    }
    let path = format!("/containers/{container_id}/stop?t=5");
    let mut last_error = std::io::Error::other("no Docker socket found");
    for socket in sockets(home) {
        match request_with_timeout(&socket, "POST", &path, Duration::from_secs(15)) {
            Ok(_) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

fn sockets(home: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(home) = home {
        for relative in [".docker/run/docker.sock", ".orbstack/run/docker.sock", ".colima/default/docker.sock"] {
            candidates.push(home.join(relative));
        }
    }
    candidates.push(PathBuf::from("/var/run/docker.sock"));
    candidates.retain(|path| path.exists());
    candidates
}

fn request(socket: &Path, method: &str, path: &str) -> std::io::Result<String> {
    request_with_timeout(socket, method, path, TIMEOUT)
}

/// Minimal HTTP/1.0 over the Unix socket: the daemon answers unchunked and
/// closes the connection, so the body is simply everything after the headers.
fn request_with_timeout(socket: &Path, method: &str, path: &str, timeout: Duration) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    write!(stream, "{method} {path} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n")?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (head, body) = response.split_once("\r\n\r\n").ok_or_else(|| std::io::Error::other("malformed response"))?;
    let status = head.split_whitespace().nth(1).unwrap_or("");
    // 304 on stop = container already stopped.
    if status.starts_with('2') || status == "304" {
        Ok(body.to_owned())
    } else {
        Err(std::io::Error::other(format!("Docker answered {status}")))
    }
}

/// Parses the `/containers/json` body. Unknown shapes yield an empty map.
pub fn parse_containers(body: &str) -> HashMap<u16, Container> {
    let mut by_port = HashMap::new();
    let Ok(Value::Array(containers)) = serde_json::from_str::<Value>(body) else {
        return by_port;
    };
    for entry in &containers {
        let (Some(id), Some(name)) = (entry["Id"].as_str(), entry["Names"][0].as_str()) else {
            continue;
        };
        let container = Container {
            id: id.to_owned(),
            name: name.trim_start_matches('/').to_owned(),
            image: entry["Image"].as_str().unwrap_or_default().to_owned(),
        };
        for port in entry["Ports"].as_array().into_iter().flatten() {
            let public = port["PublicPort"].as_u64().and_then(|p| u16::try_from(p).ok());
            if let (Some(public), Some("tcp")) = (public, port["Type"].as_str()) {
                by_port.insert(public, container.clone());
            }
        }
    }
    by_port
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed copy of a real Engine API v1.47 answer.
    const BODY: &str = r#"[
      {"Id":"8dfafdbc3a40aa11","Names":["/shop-db"],"Image":"postgres:16",
       "Ports":[{"IP":"0.0.0.0","PrivatePort":5432,"PublicPort":5434,"Type":"tcp"},
                {"IP":"::","PrivatePort":5432,"PublicPort":5434,"Type":"tcp"}],"State":"running"},
      {"Id":"1c2d3e4f5a6b7c8d","Names":["/shop-cache"],"Image":"redis:7",
       "Ports":[{"PrivatePort":6379,"Type":"tcp"},
                {"IP":"127.0.0.1","PrivatePort":6379,"PublicPort":6380,"Type":"tcp"},
                {"IP":"0.0.0.0","PrivatePort":53,"PublicPort":5353,"Type":"udp"}],"State":"running"},
      {"Id":"ffff","Names":[],"Ports":[{"PrivatePort":80,"PublicPort":8080,"Type":"tcp"}]}
    ]"#;

    #[test]
    fn maps_published_tcp_ports_to_containers() {
        let ports = parse_containers(BODY);
        assert_eq!(ports.len(), 2);
        assert_eq!(ports[&5434].name, "shop-db");
        assert_eq!(ports[&5434].image, "postgres:16");
        assert_eq!(ports[&6380], Container { id: "1c2d3e4f5a6b7c8d".into(), name: "shop-cache".into(), image: "redis:7".into() });
    }

    #[test]
    fn unpublished_udp_and_nameless_entries_are_ignored() {
        let ports = parse_containers(BODY);
        assert!(!ports.contains_key(&6379), "private port only");
        assert!(!ports.contains_key(&5353), "udp");
        assert!(!ports.contains_key(&8080), "container without a name");
    }

    #[test]
    fn garbage_yields_nothing() {
        assert!(parse_containers("").is_empty());
        assert!(parse_containers("{\"message\":\"page not found\"}").is_empty());
        assert!(parse_containers("[1, null, {\"Id\": 5}]").is_empty());
    }

    #[test]
    fn recognises_container_runtimes() {
        assert!(is_runtime_process("com.docker.backend"));
        assert!(is_runtime_process("OrbStack Helper"));
        assert!(!is_runtime_process("node"));
    }

    #[test]
    fn stop_rejects_ids_that_could_alter_the_request_path() {
        assert!(stop(None, "abc/../../version?x=").is_err());
        assert!(stop(None, "12 34").is_err());
        assert!(stop(None, "").is_err());
    }
}
