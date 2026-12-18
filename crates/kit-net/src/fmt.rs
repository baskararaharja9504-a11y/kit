//! Format angka dan waktu tanpa dependensi.

/// 1234567 -> "1,234,567".
pub fn int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Ukuran desimal (MB = 10^6 B) seperti Wireshark: "4.54 GB", "67.3 MB", "512 B".
pub fn size(n: u64) -> String {
    let f = n as f64;
    if n >= 1_000_000_000 {
        format!("{:.2} GB", f / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1} MB", f / 1e6)
    } else if n >= 1_000 {
        format!("{:.1} kB", f / 1e3)
    } else {
        format!("{n} B")
    }
}

/// Hari sejak epoch -> (tahun, bulan, hari); algoritma kalender sipil Hinnant.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Epoch nanodetik -> "2026-11-20 16:58:07.123" pada zona `tz_min` menit dari UTC.
pub fn stamp(ns: u64, tz_min: i32) -> String {
    let secs = (ns / 1_000_000_000) as i64 + i64::from(tz_min) * 60;
    let ms = (ns % 1_000_000_000) / 1_000_000;
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{ms:03}",
        t / 3600,
        (t % 3600) / 60,
        t % 60
    )
}

/// "+7" -> "+07:00", "0" -> "UTC".
pub fn tz_label(tz_min: i32) -> String {
    if tz_min == 0 {
        return "UTC".into();
    }
    let sign = if tz_min < 0 { '-' } else { '+' };
    let a = tz_min.abs();
    format!("{sign}{:02}:{:02}", a / 60, a % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands() {
        assert_eq!(int(0), "0");
        assert_eq!(int(999), "999");
        assert_eq!(int(1000), "1,000");
        assert_eq!(int(2_819_338), "2,819,338");
        assert_eq!(int(4_540_141_368), "4,540,141,368");
    }

    #[test]
    fn sizes() {
        assert_eq!(size(512), "512 B");
        assert_eq!(size(4_540_141_368), "4.54 GB");
        assert_eq!(size(67_000_000), "67.0 MB");
    }

    #[test]
    fn epoch_dates() {
        assert_eq!(stamp(0, 0), "1970-01-01 00:00:00.000");
        // 2026-11-20 09:58:07.250 UTC = 16:58:07 WIB
        let ns = 1_795_168_687u64 * 1_000_000_000 + 250_000_000;
        assert_eq!(stamp(ns, 0), "2026-11-20 09:58:07.250");
        assert_eq!(stamp(ns, 420), "2026-11-20 16:58:07.250");
        // 2024-02-29 (kabisat)
        assert_eq!(
            stamp(1_709_164_800_000_000_000, 0),
            "2024-02-29 00:00:00.000"
        );
    }

    #[test]
    fn tz() {
        assert_eq!(tz_label(0), "UTC");
        assert_eq!(tz_label(420), "+07:00");
        assert_eq!(tz_label(-90), "-01:30");
    }
}
