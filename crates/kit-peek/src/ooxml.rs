//! Akses paket zip (docx/xlsx/pptx) dengan batas ukuran untuk masukan tak tepercaya.

use crate::{io_msg, MAX_ENTRIES, MAX_PART};
use kit_core::error::KitError;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::result::ZipError;
use zip::ZipArchive;

pub struct Package {
    zip: ZipArchive<File>,
    names: Vec<String>,
    what: String,
}

impl Package {
    pub fn open(path: &Path, what: &str) -> Result<Self, KitError> {
        crate::file_size(path)?;
        let file = File::open(path).map_err(|e| {
            KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e)))
        })?;
        let zip = ZipArchive::new(file)
            .map_err(|e| KitError::input(format!("not a valid {what} (zip): {e}")))?;
        if zip.len() > MAX_ENTRIES {
            return Err(KitError::input(format!(
                "too many entries in {what}: {} (max {MAX_ENTRIES})",
                zip.len()
            )));
        }
        let mut names: Vec<String> = zip
            .file_names()
            .filter_map(|n| n.ok().map(|c| c.into_owned()))
            .collect();
        names.sort();
        Ok(Self {
            zip,
            names,
            what: what.to_string(),
        })
    }

    /// Nama entri terurut (deterministik).
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn has(&self, name: &str) -> bool {
        self.names
            .binary_search_by(|n| n.as_str().cmp(name))
            .is_ok()
    }

    pub fn has_prefix(&self, prefix: &str) -> bool {
        self.names.iter().any(|n| n.starts_with(prefix))
    }

    /// Baca satu bagian; `None` bila tidak ada. Gagal bila terdekompresi melebihi `MAX_PART`.
    pub fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, KitError> {
        let entry = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(e) => {
                return Err(KitError::input(format!(
                    "cannot read {name} in {}: {e}",
                    self.what
                )))
            }
        };
        let mut buf = Vec::new();
        entry
            .take(MAX_PART + 1)
            .read_to_end(&mut buf)
            .map_err(|e| KitError::input(format!("cannot read {name} in {}: {e}", self.what)))?;
        if buf.len() as u64 > MAX_PART {
            return Err(KitError::input(format!(
                "{name} in {} is too large when decompressed (max {})",
                self.what,
                kit_core::text::human_bytes(MAX_PART)
            )));
        }
        Ok(Some(buf))
    }

    /// Tolak paket yang entrinya mengaku lebih besar dari `MAX_PART` saat terdekompresi.
    /// Dipakai sebelum menyerahkan berkas ke pustaka yang membuka zip sendiri (calamine);
    /// ukuran terdeklarasi diperiksa pustaka zip saat dibaca, jadi pemalsuan ukuran gagal di sana.
    pub fn check_sizes(&mut self) -> Result<(), KitError> {
        for i in 0..self.zip.len() {
            let entry = self
                .zip
                .by_index_raw(i)
                .map_err(|e| KitError::input(format!("bad {} entry: {e}", self.what)))?;
            if entry.size() > MAX_PART {
                return Err(KitError::input(format!(
                    "{} in {} is too large when decompressed (max {})",
                    entry.name().unwrap_or_default(),
                    self.what,
                    kit_core::text::human_bytes(MAX_PART)
                )));
            }
        }
        Ok(())
    }

    /// Seperti `read`, tetapi galat bila bagian wajib tidak ada.
    pub fn require(&mut self, name: &str) -> Result<Vec<u8>, KitError> {
        let what = self.what.clone();
        self.read(name)?
            .ok_or_else(|| KitError::input(format!("not a valid {what}: missing {name}")))
    }
}

/// Twips -> sentimeter (1 cm = 567 twips), satu desimal.
pub fn twips_to_cm(tw: f64) -> f64 {
    (tw / 567.0 * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twips_convert() {
        assert_eq!(twips_to_cm(2268.0), 4.0);
        assert_eq!(twips_to_cm(1701.0), 3.0);
    }
}

/// Histogram kecil berurutan: nilai dominan dengan bobot, seri dimenangkan yang muncul lebih dulu.
pub struct Hist<K: PartialEq>(Vec<(K, usize)>);

impl<K: PartialEq> Default for Hist<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq> Hist<K> {
    pub fn add(&mut self, key: K, weight: usize) {
        if weight == 0 {
            return;
        }
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += weight,
            None => self.0.push((key, weight)),
        }
    }

    pub fn top(&self) -> Option<&K> {
        let mut best: Option<&(K, usize)> = None;
        for e in &self.0 {
            if best.is_none_or(|b| e.1 > b.1) {
                best = Some(e);
            }
        }
        best.map(|(k, _)| k)
    }
}

/// Kata pertama kode field (`TOC \o "1-3"` -> `TOC`), huruf besar.
pub fn field_code(instr: &str) -> Option<String> {
    let w = instr.split_whitespace().next()?;
    let w = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if w.is_empty() {
        None
    } else {
        Some(w.to_ascii_uppercase())
    }
}

/// Pemindai field Word: `fldSimple@instr` dan rangkaian `fldChar begin` + `instrText`.
#[derive(Default)]
pub struct FieldScan {
    expect: bool,
    in_instr: bool,
    buf: String,
    pub found: Vec<String>,
}

impl FieldScan {
    pub fn feed(&mut self, ev: &crate::xml::Ev) {
        use crate::xml::Ev;
        match ev {
            Ev::Start(t) | Ev::Empty(t) => match t.name.as_str() {
                "fldSimple" => {
                    if let Some(c) = t.attr("instr").and_then(field_code) {
                        self.found.push(c);
                    }
                }
                "fldChar" if t.attr("fldCharType") == Some("begin") => self.expect = true,
                "instrText" if matches!(ev, Ev::Start(_)) => {
                    self.in_instr = true;
                    self.buf.clear();
                }
                _ => {}
            },
            Ev::Text(s) if self.in_instr => self.buf.push_str(s),
            Ev::End(n) if n == "instrText" => {
                self.in_instr = false;
                if self.expect {
                    if let Some(c) = field_code(&self.buf) {
                        self.found.push(c);
                        self.expect = false;
                    }
                }
            }
            _ => {}
        }
    }
}

/// `["PAGE","TOC","PAGE"]` -> `[("PAGE",2),("TOC",1)]`, urutan pertama muncul.
pub fn count_fields(found: &[String]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for f in found {
        match out.iter_mut().find(|(k, _)| k == f) {
            Some((_, n)) => *n += 1,
            None => out.push((f.clone(), 1)),
        }
    }
    out
}

#[cfg(test)]
mod hist_tests {
    use super::*;

    #[test]
    fn hist_picks_heaviest_then_earliest() {
        let mut h = Hist::default();
        h.add("a", 3);
        h.add("b", 5);
        h.add("c", 5);
        assert_eq!(h.top(), Some(&"b"));
        assert_eq!(Hist::<u8>::default().top(), None);
    }

    #[test]
    fn field_codes() {
        assert_eq!(field_code(r#" TOC \o "1-3" "#).as_deref(), Some("TOC"));
        assert_eq!(field_code("page").as_deref(), Some("PAGE"));
        assert_eq!(field_code("   "), None);
    }
}
