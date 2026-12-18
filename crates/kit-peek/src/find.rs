//! `--find`: pencarian tak peka huruf besar, maksimal 5 hasil, cuplikan <= 160 karakter.

use crate::{Report, Visit};
use kit_core::error::KitError;
use regex::{Regex, RegexBuilder};
use serde_json::json;

pub const MAX_HITS: usize = 5;
pub const SNIPPET: usize = 160;

pub struct Finder {
    query: String,
    needle: String,
    re: Option<Regex>,
}

impl Finder {
    pub fn new(q: &str, regex: bool) -> Result<Self, KitError> {
        if q.trim().is_empty() {
            return Err(KitError::usage("empty --find query"));
        }
        let re = if regex {
            let built = RegexBuilder::new(q)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .build()
                .map_err(|e| {
                    let msg = e.to_string();
                    let first = msg
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("invalid pattern");
                    let first = first.trim();
                    let first = first.strip_prefix("error: ").unwrap_or(first);
                    KitError::usage(format!("bad regex: {first}"))
                })?;
            Some(built)
        } else {
            None
        };
        Ok(Self {
            query: q.to_string(),
            needle: q.to_lowercase(),
            re,
        })
    }

    /// Indeks karakter awal kecocokan pertama pada `text`, bila ada.
    pub fn find_in(&self, text: &str) -> Option<usize> {
        match &self.re {
            Some(re) => re.find(text).map(|m| text[..m.start()].chars().count()),
            None => {
                let lower = text.to_lowercase();
                lower.find(&self.needle).map(|b| lower[..b].chars().count())
            }
        }
    }
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Jendela `SNIPPET` karakter di sekitar posisi `at` (indeks karakter).
fn snippet(text: &str, at: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= SNIPPET {
        return text.to_string();
    }
    let w = SNIPPET - 2;
    let start = at.saturating_sub(40).min(chars.len() - w);
    let end = (start + w).min(chars.len());
    let mut s = String::new();
    if start > 0 {
        s.push('…');
    }
    s.extend(&chars[start..end]);
    if end < chars.len() {
        s.push('…');
    }
    s
}

/// Jalankan `scan` dan kumpulkan hingga `MAX_HITS` hasil (plus penanda bila masih ada).
pub fn search<F>(finder: &Finder, scan: F) -> Result<Report, KitError>
where
    F: FnOnce(Visit) -> Result<(), KitError>,
{
    let mut hits: Vec<(String, String)> = Vec::new();
    let mut more = false;
    {
        let mut visit = |loc: &str, text: &str| -> bool {
            let t = collapse(text);
            if let Some(i) = finder.find_in(&t) {
                if hits.len() == MAX_HITS {
                    more = true;
                    return false;
                }
                hits.push((loc.to_string(), snippet(&t, i)));
            }
            true
        };
        scan(&mut visit)?;
    }

    let q = kit_core::text::truncate_chars(&finder.query, 60);
    let json_hits: Vec<_> = hits
        .iter()
        .map(|(l, t)| json!({ "loc": l, "text": t }))
        .collect();
    let mut r = Report::new(json!({
        "find": finder.query,
        "hits": json_hits,
        "more": more,
    }));
    if hits.is_empty() {
        r.line(format!("find \"{q}\": no match"));
    } else if more {
        r.line(format!("find \"{q}\": {MAX_HITS}+ hits (first {MAX_HITS})"));
    } else {
        r.line(format!("find \"{q}\": {} hit(s)", hits.len()));
    }
    for (loc, text) in &hits {
        r.line(format!("  {loc}  {text}"));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_is_case_insensitive() {
        let f = Finder::new("QoS", false).unwrap();
        assert_eq!(f.find_in("Kualitas layanan (qos) turun"), Some(18));
        assert_eq!(f.find_in("tidak ada"), None);
    }

    #[test]
    fn regex_is_case_insensitive_and_validated() {
        let f = Finder::new(r"ping\s+\d+", true).unwrap();
        assert!(f.find_in("hasil PING   42 ms").is_some());
        assert_eq!(Finder::new("(", true).err().unwrap().code, 1);
        assert_eq!(Finder::new("  ", false).err().unwrap().code, 1);
    }

    #[test]
    fn snippet_is_bounded_and_centered() {
        let text = format!("{} NEEDLE {}", "a".repeat(300), "b".repeat(300));
        let f = Finder::new("needle", false).unwrap();
        let at = f.find_in(&text).unwrap();
        let s = snippet(&text, at);
        assert!(s.chars().count() <= SNIPPET);
        assert!(s.contains("NEEDLE"));
        assert!(s.starts_with('…') && s.ends_with('…'));
    }

    #[test]
    fn search_caps_at_five_and_flags_more() {
        let f = Finder::new("x", false).unwrap();
        let r = search(&f, |v| {
            for i in 0..20 {
                if !v(&format!("l{i}"), "an x here") {
                    break;
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(r.lines.len(), 1 + MAX_HITS);
        assert!(r.lines[0].contains("5+ hits"));
        assert_eq!(r.json["more"], true);
    }

    #[test]
    fn search_reports_no_match() {
        let f = Finder::new("zzz", false).unwrap();
        let r = search(&f, |v| {
            v("l1", "abc");
            Ok(())
        })
        .unwrap();
        assert_eq!(r.lines, vec!["find \"zzz\": no match".to_string()]);
    }
}
