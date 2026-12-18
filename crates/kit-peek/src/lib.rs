//! kit-peek: ringkasan otomatis per tipe berkas (DESIGN.md bagian 4).
//!
//! Tiap tipe punya tiga operasi: `summary` (default), `scan` (menyuplai baris teks untuk
//! `--find`), dan pemotong kecil (`--page` untuk pdf/pptx, `--section` untuk yang lain).
//! Semua operasi membaca berkas tak tepercaya, jadi ada batas ukuran, jumlah entri, dan
//! parser dibungkus `catch_unwind` agar panic di pustaka pihak ketiga menjadi galat biasa.

pub mod archive;
pub mod docx;
pub mod find;
pub mod ipynb;
pub mod ooxml;
pub mod pdf;
pub mod pptx;
pub mod sheet;
pub mod xml;

use kit_core::error::KitError;
use serde_json::{json, Value};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

/// Batas berkas masukan.
pub const MAX_FILE: u64 = 256 << 20;
/// Batas satu bagian terdekompresi (mis. `word/document.xml`).
pub const MAX_PART: u64 = 64 << 20;
/// Batas jumlah entri dalam zip atau folder.
pub const MAX_ENTRIES: usize = 100_000;

/// Penerima baris teks untuk `--find`: `(lokasi, teks) -> lanjut?`
pub type Visit<'a> = &'a mut dyn FnMut(&str, &str) -> bool;

/// Hasil satu perintah: baris teks untuk dicetak dan padanan JSON-nya.
pub struct Report {
    pub lines: Vec<String>,
    pub json: Value,
}

impl Report {
    pub fn new(json: Value) -> Self {
        Self {
            lines: Vec::new(),
            json,
        }
    }

    pub fn line(&mut self, s: impl Into<String>) {
        self.lines.push(s.into());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Docx,
    Xlsx,
    Csv,
    Pptx,
    Ipynb,
    Zip,
    Dir,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf",
            Kind::Docx => "docx",
            Kind::Xlsx => "xlsx",
            Kind::Csv => "csv",
            Kind::Pptx => "pptx",
            Kind::Ipynb => "ipynb",
            Kind::Zip => "zip",
            Kind::Dir => "dir",
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct Opts {
    pub find: Option<String>,
    pub regex: bool,
    /// `N` atau `N-M` (pdf, pptx).
    pub page: Option<String>,
    /// Id bagian (docx, xlsx/csv, ipynb, zip/folder).
    pub section: Option<String>,
}

pub fn peek(path: &Path, opts: &Opts) -> Result<Report, KitError> {
    // Galat penggunaan (exit 1) didahulukan sebelum berkas disentuh.
    check_exclusive(opts)?;
    let kind = detect(path)?;
    check_opts(kind, opts)?;
    let what = kind.name();
    guarded(what, || run(kind, path, opts))
}

fn run(kind: Kind, path: &Path, opts: &Opts) -> Result<Report, KitError> {
    if let Some(q) = &opts.find {
        let finder = find::Finder::new(q, opts.regex)?;
        return find::search(&finder, |v| scan(kind, path, v));
    }
    if let Some(p) = &opts.page {
        let (a, b) = parse_range(p)?;
        return match kind {
            Kind::Pdf => pdf::pages(path, a, b),
            _ => pptx::slides(path, a, b),
        };
    }
    if let Some(s) = &opts.section {
        return match kind {
            Kind::Docx => docx::section(path, s),
            Kind::Xlsx | Kind::Csv => sheet::section(path, kind, s),
            Kind::Ipynb => ipynb::section(path, s),
            _ => archive::section(path, kind == Kind::Dir, s),
        };
    }
    match kind {
        Kind::Pdf => pdf::summary(path),
        Kind::Docx => docx::summary(path),
        Kind::Xlsx | Kind::Csv => sheet::summary(path, kind),
        Kind::Pptx => pptx::summary(path),
        Kind::Ipynb => ipynb::summary(path),
        Kind::Zip | Kind::Dir => archive::summary(path, kind == Kind::Dir),
    }
}

fn scan(kind: Kind, path: &Path, v: Visit) -> Result<(), KitError> {
    match kind {
        Kind::Pdf => pdf::scan(path, v),
        Kind::Docx => docx::scan(path, v),
        Kind::Xlsx | Kind::Csv => sheet::scan(path, kind, v),
        Kind::Pptx => pptx::scan(path, v),
        Kind::Ipynb => ipynb::scan(path, v),
        Kind::Zip | Kind::Dir => archive::scan(path, kind == Kind::Dir, v),
    }
}

fn check_exclusive(o: &Opts) -> Result<(), KitError> {
    let used = [o.find.is_some(), o.page.is_some(), o.section.is_some()];
    if used.iter().filter(|b| **b).count() > 1 {
        return Err(KitError::usage("use only one of --find, --page, --section"));
    }
    if let Some(p) = &o.page {
        parse_range(p)?;
    }
    Ok(())
}

fn check_opts(kind: Kind, o: &Opts) -> Result<(), KitError> {
    if o.page.is_some() && !matches!(kind, Kind::Pdf | Kind::Pptx) {
        return Err(KitError::usage(format!(
            "--page applies to pdf and pptx; use --section for {}",
            kind.name()
        )));
    }
    if o.section.is_some() && matches!(kind, Kind::Pdf | Kind::Pptx) {
        return Err(KitError::usage(format!(
            "--section does not apply to {}; use --page",
            kind.name()
        )));
    }
    Ok(())
}

/// Jalankan `f` dan ubah panic parser menjadi galat input satu baris.
pub fn guarded<T>(what: &str, f: impl FnOnce() -> Result<T, KitError>) -> Result<T, KitError> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => Err(KitError::input(format!(
            "malformed {what}: parser failed (file may be corrupt)"
        ))),
    }
}

/// `N` atau `N-M` (1-based, M >= N).
pub fn parse_range(s: &str) -> Result<(usize, usize), KitError> {
    let bad = || KitError::usage(format!("bad range '{s}' (use N or N-M, from 1)"));
    let (a, b) = match s.split_once('-') {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (s.trim(), s.trim()),
    };
    let a: usize = a.parse().map_err(|_| bad())?;
    let b: usize = b.parse().map_err(|_| bad())?;
    if a == 0 || b < a {
        return Err(bad());
    }
    Ok((a, b))
}

/// Tentukan tipe dari folder, ekstensi, atau isi (magic bytes) bila ekstensi tak dikenal.
pub fn detect(path: &Path) -> Result<Kind, KitError> {
    let meta = fs::metadata(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    if meta.is_dir() {
        return Ok(Kind::Dir);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let by_ext = match ext.as_str() {
        "pdf" => Some(Kind::Pdf),
        "docx" | "docm" => Some(Kind::Docx),
        "xlsx" | "xlsm" => Some(Kind::Xlsx),
        "csv" | "tsv" => Some(Kind::Csv),
        "pptx" | "pptm" => Some(Kind::Pptx),
        "ipynb" => Some(Kind::Ipynb),
        "zip" => Some(Kind::Zip),
        _ => None,
    };
    if let Some(k) = by_ext {
        return Ok(k);
    }
    sniff(path).ok_or_else(|| {
        KitError::input(format!(
            "unsupported file type '{}' (supported: pdf docx xlsx csv pptx ipynb zip, or a folder)",
            if ext.is_empty() { "(none)" } else { &ext }
        ))
    })
}

fn sniff(path: &Path) -> Option<Kind> {
    use std::io::Read;
    let mut head = [0u8; 512];
    let n = fs::File::open(path).ok()?.read(&mut head).ok()?;
    let head = &head[..n];
    if head.starts_with(b"%PDF") {
        return Some(Kind::Pdf);
    }
    if head.starts_with(b"PK\x03\x04") {
        let pkg = ooxml::Package::open(path, "zip").ok()?;
        return Some(if pkg.has_prefix("word/") {
            Kind::Docx
        } else if pkg.has_prefix("xl/") {
            Kind::Xlsx
        } else if pkg.has_prefix("ppt/") {
            Kind::Pptx
        } else {
            Kind::Zip
        });
    }
    let text = String::from_utf8_lossy(head);
    if text.trim_start().starts_with('{') && text.contains("\"cells\"") {
        return Some(Kind::Ipynb);
    }
    None
}

pub(crate) fn io_msg(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "no such file or directory".into(),
        PermissionDenied => "permission denied".into(),
        _ => e.to_string(),
    }
}

/// Ukuran berkas dalam byte, dengan batas `MAX_FILE`.
pub(crate) fn file_size(path: &Path) -> Result<u64, KitError> {
    let meta = fs::metadata(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    if meta.len() > MAX_FILE {
        return Err(KitError::input(format!(
            "file too large: {} (max {})",
            kit_core::text::human_bytes(meta.len()),
            kit_core::text::human_bytes(MAX_FILE)
        )));
    }
    Ok(meta.len())
}

/// Nama berkas tanpa folder, untuk baris judul.
pub(crate) fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Baris judul seragam: `kind  nama  ukuran  tambahan`.
pub(crate) fn head_line(kind: &str, path: &Path, bytes: u64, extra: &str) -> String {
    let mut s = format!(
        "{kind}  {}  {}",
        base_name(path),
        kit_core::text::human_bytes(bytes)
    );
    if !extra.is_empty() {
        s.push_str("  ");
        s.push_str(extra);
    }
    s
}

/// Awal JSON seragam.
pub(crate) fn json_base(kind: &str, path: &Path, bytes: u64) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    m.insert("kind".into(), json!(kind));
    m.insert("file".into(), json!(base_name(path)));
    m.insert("bytes".into(), json!(bytes));
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_parses() {
        assert_eq!(parse_range("3").unwrap(), (3, 3));
        assert_eq!(parse_range("2-5").unwrap(), (2, 5));
        assert!(parse_range("0").is_err());
        assert!(parse_range("5-2").is_err());
        assert!(parse_range("x").is_err());
    }

    #[test]
    fn opts_conflicts_are_usage_errors() {
        let both = Opts {
            find: Some("a".into()),
            page: Some("1".into()),
            ..Default::default()
        };
        assert_eq!(check_exclusive(&both).unwrap_err().code, 1);
        let bad_range = Opts {
            page: Some("3-2".into()),
            ..Default::default()
        };
        assert_eq!(check_exclusive(&bad_range).unwrap_err().code, 1);
        let page_docx = Opts {
            page: Some("1".into()),
            ..Default::default()
        };
        assert_eq!(check_opts(Kind::Docx, &page_docx).unwrap_err().code, 1);
        let sec_pdf = Opts {
            section: Some("1".into()),
            ..Default::default()
        };
        assert_eq!(check_opts(Kind::Pdf, &sec_pdf).unwrap_err().code, 1);
    }

    #[test]
    fn guarded_turns_panic_into_input_error() {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let r: Result<(), KitError> = guarded("pdf", || panic!("boom"));
        std::panic::set_hook(prev);
        let e = r.unwrap_err();
        assert_eq!(e.code, 2);
        assert!(e.msg.starts_with("malformed pdf"));
    }
}
