//! Helper teks kecil yang dipakai bersama: pemangkasan, satu baris, ukuran byte.

/// Pangkas ke `max` karakter; bila terpotong, karakter terakhir diganti `…`.
pub fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// Gabungkan semua spasi/tab/baris baru menjadi satu spasi, lalu pangkas.
pub fn one_line(s: &str, max: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&joined, max)
}

/// Ukuran byte yang mudah dibaca: `812 B`, `34.6 KB`, `1.2 MB`.
pub fn human_bytes(n: u64) -> String {
    const KB: f64 = 1024.0;
    let f = n as f64;
    if n < 1024 {
        format!("{n} B")
    } else if f < KB * KB {
        format!("{:.1} KB", f / KB)
    } else if f < KB * KB * KB {
        format!("{:.1} MB", f / (KB * KB))
    } else {
        format!("{:.1} GB", f / (KB * KB * KB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_keeps_short_and_marks_long() {
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert_eq!(truncate_chars("abcdef", 4), "abc…");
        assert_eq!(truncate_chars("héllo wörld", 6), "héllo…");
    }

    #[test]
    fn one_line_collapses_whitespace() {
        assert_eq!(one_line("a \n\t b   c", 80), "a b c");
        assert_eq!(one_line("  ", 80), "");
    }

    #[test]
    fn human_bytes_scales() {
        assert_eq!(human_bytes(812), "812 B");
        assert_eq!(human_bytes(2048), "2.0 KB");
        assert_eq!(human_bytes(3 * 1024 * 1024), "3.0 MB");
    }
}
