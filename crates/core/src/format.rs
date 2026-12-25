//! Compact human formatting shared by every feature.

/// "640 KB", "182 MB", "1.4 GB". Decimal units, like Finder and Activity Monitor.
pub fn bytes(n: u64) -> String {
    const KB: u64 = 1_000;
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    match n {
        n if n >= GB => format!("{:.1} GB", n as f64 / GB as f64),
        n if n >= MB => format!("{} MB", (n + MB / 2) / MB),
        n if n >= KB => format!("{} KB", (n + KB / 2) / KB),
        n => format!("{n} B"),
    }
}

/// "12s", "5m", "2h 14m", "3d 4h". Two units at most.
pub fn duration(secs: u64) -> String {
    let (days, hours, mins) = (secs / 86_400, secs % 86_400 / 3_600, secs % 3_600 / 60);
    match (days, hours, mins) {
        (0, 0, 0) => format!("{secs}s"),
        (0, 0, m) => format!("{m}m"),
        (0, h, 0) => format!("{h}h"),
        (0, h, m) => format!("{h}h {m}m"),
        (d, 0, _) => format!("{d}d"),
        (d, h, _) => format!("{d}d {h}h"),
    }
}

/// Seconds elapsed since `started_at` (Unix seconds); 0 if the clock went backwards.
pub fn seconds_since(started_at: u64) -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs().saturating_sub(started_at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_pick_a_readable_unit() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(640_000), "640 KB");
        assert_eq!(bytes(182_400_000), "182 MB");
        assert_eq!(bytes(182_600_000), "183 MB");
        assert_eq!(bytes(1_440_000_000), "1.4 GB");
    }

    #[test]
    fn duration_keeps_two_units() {
        assert_eq!(duration(0), "0s");
        assert_eq!(duration(59), "59s");
        assert_eq!(duration(60), "1m");
        assert_eq!(duration(3_600), "1h");
        assert_eq!(duration(2 * 3_600 + 14 * 60 + 7), "2h 14m");
        assert_eq!(duration(3 * 86_400), "3d");
        assert_eq!(duration(3 * 86_400 + 4 * 3_600 + 50 * 60), "3d 4h");
    }

    #[test]
    fn seconds_since_never_underflows() {
        assert_eq!(seconds_since(u64::MAX), 0);
        assert!(seconds_since(0) > 1_700_000_000);
    }
}
