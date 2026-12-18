//! kit-check: validasi struktur dan konsistensi (DESIGN.md bagian 7).
//!
//! Satu baris per temuan. Berlaku untuk `.docx` (hasil `kit make` atau Word) dan sumber
//! Markdown `.md` (aturan yang sama pada model `kit-make`, sebelum dibangun).

mod common;
mod docx;
mod facts;
mod md;

use kit_core::error::KitError;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub use facts::Facts;

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// R1..R9 (aturan DESIGN.md bagian 7) atau M1/M2 (masalah masukan `kit make`).
    pub rule: &'static str,
    /// Lokasi, mis. `para 14 (sec 1.1)` atau `lap.md:12`.
    pub loc: String,
    pub msg: String,
    /// Urutan dokumen untuk pengurutan stabil.
    pub pos: u32,
}

#[derive(Default, Clone)]
pub struct Options {
    /// Profil pembanding untuk R5 (hanya docx) dan label keterangan.
    pub profile: Option<String>,
    /// Berkas pustaka (hanya md).
    pub sumber: Option<PathBuf>,
    /// Berkas fakta untuk R9.
    pub facts: Option<PathBuf>,
}

pub struct Report {
    pub name: String,
    pub kind: &'static str,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.findings.is_empty() {
            out.push(format!("check  {}  ok  ({})", self.name, self.kind));
            return out;
        }
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for f in &self.findings {
            match counts.iter_mut().find(|(r, _)| *r == f.rule) {
                Some(c) => c.1 += 1,
                None => counts.push((f.rule, 1)),
            }
        }
        counts.sort();
        let summary: Vec<String> = counts.iter().map(|(r, n)| format!("{r}:{n}")).collect();
        out.push(format!(
            "check  {}  {} finding(s)  {}",
            self.name,
            self.findings.len(),
            summary.join(" ")
        ));
        for f in &self.findings {
            out.push(format!("{}  {}  {}", f.rule, f.loc, f.msg));
        }
        out
    }

    pub fn json(&self) -> Value {
        json!({
            "kind": self.kind,
            "name": self.name,
            "ok": self.findings.is_empty(),
            "findings": self.findings.iter().map(|f| json!({
                "rule": f.rule, "loc": f.loc, "msg": f.msg,
            })).collect::<Vec<_>>(),
        })
    }
}

pub fn check(path: &Path, opts: &Options) -> Result<Report, KitError> {
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let facts = match &opts.facts {
        Some(p) => Some(Facts::load(p)?),
        None => None,
    };
    let (kind, mut findings) = match ext.as_str() {
        "docx" => ("docx", docx::check(path, &name, opts, facts.as_ref())?),
        "md" | "markdown" => ("md", md::check(path, &name, opts, facts.as_ref())?),
        _ => {
            return Err(KitError::input(format!(
                "cannot check '{name}': supported types are .docx and .md"
            )))
        }
    };
    findings.sort_by(|a, b| (a.pos, a.rule).cmp(&(b.pos, b.rule)));
    Ok(Report {
        name,
        kind,
        findings,
    })
}
