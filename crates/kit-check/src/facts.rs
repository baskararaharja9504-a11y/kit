//! R9: angka yang sama tertulis berbeda. Berkas `facts.toml`:
//!
//! ```toml
//! schema = 1
//! [[fakta]]
//! nama = "modal awal"        # untuk pesan
//! nilai = "Rp6.217.500"      # tulisan baku
//! dekat = "modal awal"       # regex (tanpa huruf besar/kecil); bawaan = nama
//! ```
//!
//! Untuk tiap kemunculan `dekat`, angka sejenis (Rp, persen, atau polos mengikuti `nilai`)
//! dalam 80 karakter sesudahnya harus sama dengan `nilai`.

use kit_core::error::KitError;
use regex::Regex;
use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    schema: Option<u32>,
    #[serde(default)]
    fakta: Vec<RawFact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFact {
    nama: String,
    nilai: String,
    dekat: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Money,
    Percent,
    Plain,
}

struct Fact {
    name: String,
    value: String,
    norm: String,
    near: Regex,
    shape: Shape,
    token: Regex,
}

pub struct Facts(Vec<Fact>);

fn norm(s: &str) -> String {
    s.to_lowercase()
        .replace("rp.", "rp")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .trim_end_matches(['.', ','])
        .to_string()
}

impl Facts {
    pub fn load(path: &Path) -> Result<Facts, KitError> {
        let meta = fs::metadata(path)
            .map_err(|_| KitError::input(format!("facts file not found: {}", path.display())))?;
        if !meta.is_file() || meta.len() > (1 << 20) {
            return Err(KitError::input(
                "facts file must be a regular file under 1 MB",
            ));
        }
        let text = fs::read_to_string(path)
            .map_err(|e| KitError::input(format!("cannot read {}: {e}", path.display())))?;
        let raw: RawFile = toml::from_str(&text)
            .map_err(|e| KitError::input(format!("facts {}: {}", path.display(), e.message())))?;
        if raw.schema.is_some_and(|s| s != 1) {
            return Err(KitError::input(
                "facts: unsupported schema (this kit reads schema 1)",
            ));
        }
        let mut v = Vec::new();
        for f in raw.fakta {
            let near = Regex::new(&format!(
                "(?i){}",
                f.dekat.as_deref().unwrap_or(&regex::escape(&f.nama))
            ))
            .map_err(|e| KitError::input(format!("facts '{}': bad dekat regex: {e}", f.nama)))?;
            let value = f.nilai.trim().to_string();
            let lower = value.to_lowercase();
            let shape = if lower.starts_with("rp") {
                Shape::Money
            } else if lower.ends_with('%') {
                Shape::Percent
            } else {
                Shape::Plain
            };
            let token = match shape {
                Shape::Money => r"(?i)Rp\.?\s?\d[\d.,]*",
                Shape::Percent => r"\d[\d.,]*\s?%",
                Shape::Plain => r"\d[\d.,]*\d|\d",
            };
            v.push(Fact {
                name: f.nama,
                norm: norm(&value),
                value,
                near,
                shape,
                token: Regex::new(token).expect("regex"),
            });
        }
        Ok(Facts(v))
    }

    /// Temuan untuk satu potong teks: pesan per angka yang menyimpang.
    pub fn check(&self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for f in &self.0 {
            for m in f.near.find_iter(text) {
                let rest = &text[m.end()..];
                let window: String = rest.chars().take(80).collect();
                let toks: Vec<String> = f
                    .token
                    .find_iter(&window)
                    .map(|t| norm(t.as_str()))
                    .collect();
                if toks.is_empty() || toks.contains(&f.norm) {
                    continue;
                }
                let first = f
                    .token
                    .find(&window)
                    .map_or("", |t| t.as_str())
                    .trim_end_matches(['.', ',']);
                let _ = f.shape;
                out.push(format!(
                    "fact '{}': written {first}, expected {}",
                    f.name, f.value
                ));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(toml: &str) -> Facts {
        let p = std::env::temp_dir().join(format!(
            "kit-facts-{}-{}.toml",
            std::process::id(),
            toml.len()
        ));
        fs::write(&p, toml).unwrap();
        let f = Facts::load(&p).unwrap();
        let _ = fs::remove_file(&p);
        f
    }

    #[test]
    fn money_and_percent_mismatch() {
        let f = facts("[[fakta]]\nnama=\"modal awal\"\nnilai=\"Rp6.217.500\"\n[[fakta]]\nnama=\"margin\"\nnilai=\"16,8%\"\ndekat=\"margin laba\"\n");
        assert!(f.check("Modal awal sebesar Rp6.217.500.").is_empty());
        assert!(f
            .check("modal awal tahun 2026 adalah Rp 6.217.500 rupiah")
            .is_empty());
        let v = f.check("Modal awal sebesar Rp6.271.500 untuk usaha.");
        assert_eq!(v.len(), 1, "{v:?}");
        assert!(v[0].contains("Rp6.271.500") && v[0].contains("Rp6.217.500"));
        assert!(f.check("margin laba 16,8%").is_empty());
        assert_eq!(f.check("margin laba sekitar 18,6 %").len(), 1);
        assert!(f.check("tidak ada angka terkait").is_empty());
    }

    #[test]
    fn bad_files_are_input_errors() {
        let p = std::env::temp_dir().join(format!("kit-facts-bad-{}.toml", std::process::id()));
        fs::write(&p, "[[fakta]]\nnama=\"a\"\nnilai=\"1\"\ndekat=\"(\"\n").unwrap();
        assert_eq!(Facts::load(&p).err().unwrap().code, 2);
        fs::write(&p, "[[fakta]]\nnama=\"a\"\n").unwrap();
        assert_eq!(Facts::load(&p).err().unwrap().code, 2);
        let _ = fs::remove_file(&p);
    }
}
