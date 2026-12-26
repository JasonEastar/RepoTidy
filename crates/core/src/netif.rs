//! The address other devices on the local network can reach this Mac at.

use std::ffi::CStr;
use std::net::Ipv4Addr;

/// IPv4 of the first active non-loopback interface, preferring `en*`
/// (Wi-Fi / Ethernet) over VPN and virtual interfaces. None when offline.
pub fn lan_ipv4() -> Option<Ipv4Addr> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `list` with a linked list we free below.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut best: Option<(bool, Ipv4Addr)> = None;
    let mut cursor = list;
    while !cursor.is_null() {
        // SAFETY: cursor is a valid node of the list until freeifaddrs.
        let entry = unsafe { &*cursor };
        cursor = entry.ifa_next;
        let wanted = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
        let flags = entry.ifa_flags;
        if entry.ifa_addr.is_null() || flags & wanted != wanted || flags & libc::IFF_LOOPBACK as u32 != 0 {
            continue;
        }
        // SAFETY: ifa_addr is non-null; sa_family is valid for any sockaddr.
        if i32::from(unsafe { (*entry.ifa_addr).sa_family }) != libc::AF_INET {
            continue;
        }
        // SAFETY: AF_INET guarantees the address is a sockaddr_in.
        let raw = unsafe { (*entry.ifa_addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr };
        let address = Ipv4Addr::from(u32::from_be(raw));
        if address.is_link_local() {
            continue;
        }
        // SAFETY: ifa_name is a NUL-terminated interface name.
        let is_en = unsafe { CStr::from_ptr(entry.ifa_name) }.to_bytes().starts_with(b"en");
        if best.is_none_or(|(best_is_en, _)| is_en && !best_is_en) {
            best = Some((is_en, address));
        }
    }
    // SAFETY: list came from getifaddrs and is not used afterwards.
    unsafe { libc::freeifaddrs(list) };
    best.map(|(_, address)| address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_address_is_routable_on_the_local_network() {
        // Offline machines legitimately have none.
        if let Some(address) = lan_ipv4() {
            assert!(!address.is_loopback());
            assert!(!address.is_unspecified());
            assert!(!address.is_link_local());
            // A socket can be bound to it: it really belongs to this machine.
            std::net::TcpListener::bind((address, 0)).expect("own address must be bindable");
        }
    }
}
