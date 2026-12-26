//! Thin safe wrappers over macOS libproc. All `unsafe` of the crate lives here.
//!
//! `socket_fdinfo` is missing from the `libc` crate, so it is read as raw bytes
//! at offsets taken from the macOS SDK (`sys/proc_info.h`, measured with
//! `offsetof`; arm64 and x86_64 are both LP64 and share the layout).

use std::ffi::{OsString, c_int, c_void};
use std::mem::{MaybeUninit, size_of, size_of_val};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

const PROC_PIDFDSOCKETINFO: c_int = 3;
const SOCKET_FDINFO_SIZE: usize = 792;
const OFF_SOI_KIND: usize = 256;
const OFF_INSI_LPORT: usize = 268;
const OFF_INSI_VFLAG: usize = 288;
const OFF_INSI_LADDR: usize = 312;
const OFF_TCPSI_STATE: usize = 344;
const SOCKINFO_TCP: i32 = 2;
const TSI_S_LISTEN: i32 = 1;
const INI_IPV4: u8 = 1;

/// One listening TCP socket owned by a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListenSocket {
    pub port: u16,
    /// Bound to loopback only (127.0.0.1 / ::1), i.e. not reachable from the LAN.
    pub loopback: bool,
}

#[derive(Debug, Clone)]
pub struct BsdInfo {
    pub uid: u32,
    pub name: String,
    /// Process start, seconds since the Unix epoch.
    pub started_at: u64,
    /// Exited but not yet reaped by its parent: effectively dead.
    pub zombie: bool,
}

const SZOMB: u32 = 5;

pub fn list_pids() -> Vec<i32> {
    // SAFETY: a null buffer asks only for the current pid count.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Vec::new();
    }
    // Head-room for processes spawned between the two calls.
    let mut pids = vec![0i32; count as usize + 32];
    let bytes = (pids.len() * size_of::<i32>()) as c_int;
    // SAFETY: buffer is valid for `bytes` bytes.
    let filled = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(filled.max(0) as usize);
    pids.retain(|&pid| pid > 0);
    pids
}

/// Fills a plain-old-data struct through `proc_pidinfo`. None if the process is
/// gone or belongs to another user (EPERM without root).
fn pidinfo<T>(pid: i32, flavor: c_int) -> Option<T> {
    let mut out = MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as c_int;
    // SAFETY: `out` is valid for `size` bytes.
    let n = unsafe { libc::proc_pidinfo(pid, flavor, 0, out.as_mut_ptr().cast(), size) };
    // SAFETY: the kernel wrote the full struct; callers only use C POD types.
    (n == size).then(|| unsafe { out.assume_init() })
}

pub fn bsd_info(pid: i32) -> Option<BsdInfo> {
    let info: libc::proc_bsdinfo = pidinfo(pid, libc::PROC_PIDTBSDINFO)?;
    let name = if info.pbi_name[0] != 0 { &info.pbi_name[..] } else { &info.pbi_comm[..] };
    Some(BsdInfo {
        uid: info.pbi_uid,
        name: String::from_utf8_lossy(&c_chars(name)).into_owned(),
        started_at: info.pbi_start_tvsec,
        zombie: info.pbi_status == SZOMB,
    })
}

pub fn cwd(pid: i32) -> Option<PathBuf> {
    let info: libc::proc_vnodepathinfo = pidinfo(pid, libc::PROC_PIDVNODEPATHINFO)?;
    let bytes = c_chars(info.pvi_cdir.vip_path.as_flattened());
    (!bytes.is_empty()).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

pub fn exe_path(pid: i32) -> Option<PathBuf> {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: buffer is valid for its length.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    Some(PathBuf::from(OsString::from_vec(buf)))
}

/// Physical footprint in bytes: the number Activity Monitor shows as "Memory".
pub fn memory_footprint(pid: i32) -> Option<u64> {
    let mut usage = MaybeUninit::<libc::rusage_info_v4>::zeroed();
    // SAFETY: buffer matches the RUSAGE_INFO_V4 flavor.
    let rc = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    // SAFETY: rc == 0 means the struct was filled.
    (rc == 0).then(|| unsafe { usage.assume_init() }.ri_phys_footprint)
}

/// Listening TCP sockets of one process. Empty when unreadable.
pub fn listen_sockets(pid: i32) -> Vec<ListenSocket> {
    let fd_size = size_of::<libc::proc_fdinfo>();
    // SAFETY: null buffer asks for the needed byte count.
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return Vec::new();
    }
    let mut fds = vec![libc::proc_fdinfo { proc_fd: 0, proc_fdtype: 0 }; needed as usize / fd_size + 8];
    let bytes = (fds.len() * fd_size) as c_int;
    // SAFETY: buffer is valid for `bytes` bytes.
    let filled = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), bytes) };
    fds.truncate(filled.max(0) as usize / fd_size);

    fds.iter()
        .filter(|fd| fd.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32)
        .filter_map(|fd| listen_socket(pid, fd.proc_fd))
        .collect()
}

fn listen_socket(pid: i32, fd: i32) -> Option<ListenSocket> {
    // u64 backing keeps the buffer 8-byte aligned like the C struct.
    let mut raw = [0u64; SOCKET_FDINFO_SIZE / 8];
    let ptr: *mut c_void = raw.as_mut_ptr().cast();
    // SAFETY: buffer is exactly sizeof(struct socket_fdinfo).
    let n = unsafe { libc::proc_pidfdinfo(pid, fd, PROC_PIDFDSOCKETINFO, ptr, SOCKET_FDINFO_SIZE as c_int) };
    if n != SOCKET_FDINFO_SIZE as c_int {
        return None;
    }
    // SAFETY: any u64 array is valid as bytes of the same total size.
    let bytes: &[u8] = unsafe { std::slice::from_raw_parts(raw.as_ptr().cast(), size_of_val(&raw)) };
    let i32_at = |off: usize| i32::from_ne_bytes(bytes[off..off + 4].try_into().unwrap());
    if i32_at(OFF_SOI_KIND) != SOCKINFO_TCP || i32_at(OFF_TCPSI_STATE) != TSI_S_LISTEN {
        return None;
    }
    // insi_lport is an int whose first 2 bytes hold the port in network order.
    let port = u16::from_be_bytes([bytes[OFF_INSI_LPORT], bytes[OFF_INSI_LPORT + 1]]);
    let addr = &bytes[OFF_INSI_LADDR..OFF_INSI_LADDR + 16];
    let loopback = if bytes[OFF_INSI_VFLAG] & INI_IPV4 != 0 {
        addr[12] == 127 // IPv4 sits in the last 4 bytes of the 16-byte union
    } else if addr[..10].iter().all(|&b| b == 0) && addr[10..12] == [0xff, 0xff] {
        addr[12] == 127 // IPv4-mapped (::ffff:127.x.x.x)
    } else {
        addr[..15].iter().all(|&b| b == 0) && addr[15] == 1
    };
    (port != 0).then_some(ListenSocket { port, loopback })
}

fn c_chars(chars: &[libc::c_char]) -> Vec<u8> {
    chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect()
}

pub fn current_uid() -> u32 {
    // SAFETY: getuid never fails.
    unsafe { libc::getuid() }
}

pub fn current_pid() -> i32 {
    std::process::id() as i32
}

/// Sends a signal. Ok(()) also when the process is already gone.
pub fn send_signal(pid: i32, signal: c_int) -> std::io::Result<()> {
    // SAFETY: plain syscall.
    if unsafe { libc::kill(pid, signal) } == 0 {
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::ESRCH) { Ok(()) } else { Err(err) }
}

/// Mount points of writable local disks shown in Finder, apart from the
/// system disk: external drives, but no network shares, disk images opened
/// read-only, or simulator runtimes. Uses cached data, so it never waits for
/// an unresponsive disk.
pub fn browsable_volumes() -> Vec<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: a null buffer asks for the number of mounted file systems.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    // Room for a few disks mounted between the two calls.
    let capacity = usize::try_from(count).unwrap_or(0) + 4;
    let mut mounts: Vec<libc::statfs> = Vec::with_capacity(capacity);
    let bytes = (capacity * size_of::<libc::statfs>()) as libc::c_int;
    // SAFETY: the buffer is `bytes` long.
    let filled = unsafe { libc::getfsstat(mounts.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    // SAFETY: the kernel initialised `filled` entries, never more than fit.
    unsafe { mounts.set_len(usize::try_from(filled).unwrap_or(0).min(capacity)) };

    let flags = |mount: &libc::statfs| mount.f_flags as i64;
    mounts
        .iter()
        .filter(|mount| flags(mount) & i64::from(libc::MNT_LOCAL) != 0)
        .filter(|mount| flags(mount) & i64::from(libc::MNT_RDONLY | libc::MNT_DONTBROWSE) == 0)
        .map(|mount| {
            // SAFETY: the kernel NUL-terminates f_mntonname.
            let name = unsafe { std::ffi::CStr::from_ptr(mount.f_mntonname.as_ptr()) };
            std::path::PathBuf::from(std::ffi::OsStr::from_bytes(name.to_bytes()))
        })
        .filter(|path| path.starts_with("/Volumes"))
        .collect()
}
