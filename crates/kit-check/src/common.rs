//! Aturan yang dipakai bersama oleh pemeriksa docx dan Markdown.

use regex::Regex;
use std::sync::OnceLock;

/// R4: sisa placeholder. Mengembalikan potongan yang cocok.
pub fn placeholder(text: &str) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = R.get_or_init(|| {
        Regex::new(r"(?i)\b(todo|fixme|xxx)\b|\blorem\b|\bipsum\b|\{\{|\}\}").expect("regex")
    });
    r.find(text).map(|m| m.as_str().to_string())
}

/// Potong teks untuk pesan temuan.
pub fn clip(s: &str, max: usize) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        t
    } else {
        let cut: String = t.chars().take(max.saturating_sub(3)).collect();
        format!("{cut}...")
    }
}

/// Pecah "2.3" menjadi (bab, urut); "5" menjadi (0, 5).
pub fn parse_num(s: &str) -> Option<(u32, u32)> {
    match s.split_once('.') {
        Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
        None => Some((0, s.parse().ok()?)),
    }
}

/// R2: periksa deretan nomor keterangan; mengembalikan (indeks, pesan) untuk yang menyimpang.
pub fn sequence_problems(label: &str, nums: &[String]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut prev: Option<(u32, u32)> = None;
    let mut seen: Vec<&str> = Vec::new();
    for (i, n) in nums.iter().enumerate() {
        let Some(cur) = parse_num(n) else {
            continue;
        };
        if seen.contains(&n.as_str()) {
            out.push((i, format!("{label} {n} appears more than once")));
        } else {
            let ok = match prev {
                None => cur.1 == 1,
                Some((pc, pn)) => (cur.0 == pc && cur.1 == pn + 1) || (cur.0 > pc && cur.1 == 1),
            };
            if !ok {
                let expect = match prev {
                    None => {
                        if cur.0 == 0 {
                            "1".to_string()
                        } else {
                            format!("{}.1", cur.0)
                        }
                    }
                    Some((0, pn)) => (pn + 1).to_string(),
                    Some((pc, pn)) => format!("{pc}.{}", pn + 1),
                };
                out.push((i, format!("{label} {n} found, expected {label} {expect}")));
            }
        }
        seen.push(n);
        prev = Some(cur);
    }
    out
}

/// R6: indeks heading yang meloncat level (mis. 1 lalu 3).
pub fn level_jumps(levels: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    for i in 1..levels.len() {
        if levels[i] > levels[i - 1] + 1 {
            out.push(i);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders() {
        assert_eq!(placeholder("ini TODO nanti").as_deref(), Some("TODO"));
        assert_eq!(placeholder("Lorem ipsum dolor").as_deref(), Some("Lorem"));
        assert_eq!(placeholder("isi {{nama}}").as_deref(), Some("{{"));
        assert!(placeholder("to-do list dan todolist").is_none());
        assert!(placeholder("Selesai tanpa sisa").is_none());
    }

    #[test]
    fn sequence_rules() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(sequence_problems("Tabel", &v(&["1", "2", "3"])).is_empty());
        assert!(sequence_problems("Tabel", &v(&["1.1", "1.2", "2.1", "2.2"])).is_empty());
        let p = sequence_problems("Tabel", &v(&["1", "3"]));
        assert_eq!(p.len(), 1);
        assert!(p[0].1.contains("expected Tabel 2"), "{}", p[0].1);
        let p = sequence_problems("Gambar", &v(&["1", "2", "2"]));
        assert!(p[0].1.contains("more than once"));
        let p = sequence_problems("Tabel", &v(&["2"]));
        assert!(p[0].1.contains("expected Tabel 1"));
        let p = sequence_problems("Tabel", &v(&["1.1", "1.3"]));
        assert!(p[0].1.contains("expected Tabel 1.2"));
    }

    #[test]
    fn jumps() {
        assert_eq!(level_jumps(&[1, 2, 3, 2, 4]), vec![4]);
        assert!(level_jumps(&[1, 2, 1, 2]).is_empty());
        assert_eq!(level_jumps(&[2, 4]), vec![1]);
    }
}
