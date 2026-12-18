//! Budget output: default maksimal 40 baris dan 2 KB (DESIGN.md bagian 1 dan 3).
//!
//! Bila melebihi budget dan `full` mati, isi lengkap ditulis ke
//! `.kit-out/<cmd>-<hash8>.txt` dan yang dikembalikan hanya kepala + penunjuk file.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::Path;
use std::{fs, io};

pub const MAX_LINES: usize = 40;
pub const MAX_BYTES: usize = 2048;
const HEAD_LINES: usize = 30;
const MAX_LINE_CHARS: usize = 160;
const NOTICE_RESERVE: usize = 200;

#[derive(Default)]
pub struct Out {
    lines: Vec<String>,
}

impl Out {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn line(&mut self, s: impl Into<String>) {
        self.lines.push(s.into());
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Teks yang boleh dicetak. `dir` adalah folder kerja tempat `.kit-out` dibuat.
    pub fn render(&self, cmd: &str, full: bool, dir: &Path) -> io::Result<String> {
        let text = self.text();
        if full || (self.lines.len() <= MAX_LINES && text.len() <= MAX_BYTES) {
            return Ok(text);
        }

        let digest = Sha256::digest(text.as_bytes());
        let mut hex = String::new();
        for b in digest.iter().take(4) {
            write!(hex, "{b:02x}").expect("write to String");
        }
        let rel = format!(".kit-out/{cmd}-{hex}.txt");
        let path = dir.join(&rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, &text)?;

        let mut head = String::new();
        let mut shown = 0usize;
        for line in self.lines.iter().take(HEAD_LINES) {
            let cut = truncate_chars(line, MAX_LINE_CHARS);
            if head.len() + cut.len() + 1 > MAX_BYTES - NOTICE_RESERVE {
                break;
            }
            head.push_str(&cut);
            head.push('\n');
            shown += 1;
        }
        let rest = self.lines.len() - shown;
        write!(
            head,
            "... {rest} more lines, {} B total -> {rel} (or --full)",
            text.len()
        )
        .expect("write to String");
        Ok(head)
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("kit-core-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn hundred_lines() -> Out {
        let mut o = Out::new();
        for i in 0..100 {
            o.line(format!("line {i}"));
        }
        o
    }

    #[test]
    fn small_output_passes_through() {
        let mut o = Out::new();
        o.line("a");
        o.line("b");
        let dir = tmp("small");
        assert_eq!(o.render("t", false, &dir).unwrap(), "a\nb");
        assert!(!dir.join(".kit-out").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overflow_goes_to_file() {
        let o = hundred_lines();
        let dir = tmp("overflow");
        let s = o.render("t", false, &dir).unwrap();
        assert!(s.lines().count() <= MAX_LINES);
        assert!(s.len() <= MAX_BYTES);
        let last = s.lines().last().unwrap();
        assert!(last.contains(".kit-out/t-"));
        let rel = last.split("-> ").nth(1).unwrap().split(' ').next().unwrap();
        assert_eq!(fs::read_to_string(dir.join(rel)).unwrap(), o.text());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn full_prints_everything() {
        let o = hundred_lines();
        let dir = tmp("full");
        assert_eq!(o.render("t", true, &dir).unwrap(), o.text());
        assert!(!dir.join(".kit-out").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn same_input_same_file_name() {
        let o = hundred_lines();
        let dir = tmp("det");
        let a = o.render("t", false, &dir).unwrap();
        let b = o.render("t", false, &dir).unwrap();
        assert_eq!(a, b);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn long_single_line_is_truncated() {
        let mut o = Out::new();
        o.line("x".repeat(5000));
        let dir = tmp("long");
        let s = o.render("t", false, &dir).unwrap();
        assert!(s.len() <= MAX_BYTES);
        assert!(s.contains("more lines"));
        fs::remove_dir_all(dir).unwrap();
    }
}
