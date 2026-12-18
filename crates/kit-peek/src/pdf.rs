//! pdf: jumlah halaman, ada teks atau scan, heading terdeteksi + halaman, baris awal tiap halaman.
//!
//! Pustaka: pdf-extract (dipilih setelah uji dibanding lopdf dan pdf_oxide; lihat CHANGELOG).
//! Ukuran font per karakter diambil lewat `OutputDev` sendiri, lalu heading dideteksi dari
//! ukuran font dan pola penomoran (BAB, 1.1, huruf kapital) karena banyak dokumen kampus
//! memakai judul tebal seukuran isi.

use crate::{file_size, head_line, io_msg, json_base, Report, Visit};
use kit_core::error::KitError;
use kit_core::text::{one_line, truncate_chars};
use pdf_extract::{
    output_doc_page, Document, MediaBox, Object, ObjectId, OutputDev, OutputError, Transform,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

/// Halaman yang diproses untuk ringkasan.
const MAX_PAGES: usize = 2000;
pub const MAX_HEADINGS: usize = 200;
const LINE_CAP: usize = 200;

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    /// Ukuran font rata-rata (pt, setelah transformasi).
    pub size: f64,
    /// Ada jarak vertikal lebih besar dari biasa di atas baris ini (atau baris pertama halaman).
    pub gap: bool,
}

pub struct PageInfo {
    pub n: u32,
    pub lines: Vec<Line>,
    pub chars: usize,
    pub failed: bool,
}

struct LineAcc {
    text: String,
    size_sum: f64,
    n: usize,
    y: f64,
}

/// `OutputDev` yang menyusun baris teks beserta ukuran fontnya (logika spasi dan baris
/// mengikuti `PlainTextOutput` pdf-extract).
struct Collector {
    height: f64,
    last_end: f64,
    last_y: f64,
    first_char: bool,
    cur: Option<LineAcc>,
    done: Vec<(String, f64, f64)>, // teks, ukuran, y
}

impl Collector {
    fn new() -> Self {
        Self {
            height: 0.0,
            last_end: 100_000.0,
            last_y: 0.0,
            first_char: false,
            cur: None,
            done: Vec::new(),
        }
    }

    fn break_line(&mut self) {
        if let Some(acc) = self.cur.take() {
            let text = acc.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !text.is_empty() && acc.n > 0 {
                self.done.push((text, acc.size_sum / acc.n as f64, acc.y));
            }
        }
    }

    fn push(&mut self, s: &str, size: f64, y: f64) {
        let acc = self.cur.get_or_insert(LineAcc {
            text: String::new(),
            size_sum: 0.0,
            n: 0,
            y,
        });
        acc.text.push_str(s);
        if !s.trim().is_empty() {
            acc.size_sum += size;
            acc.n += 1;
        }
    }
}

impl OutputDev for Collector {
    fn begin_page(
        &mut self,
        _page_num: u32,
        media_box: &MediaBox,
        _art: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.height = media_box.ury - media_box.lly;
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        self.break_line();
        Ok(())
    }

    fn output_character(
        &mut self,
        trm: &Transform,
        width: f64,
        _spacing: f64,
        font_size: f64,
        ch: &str,
    ) -> Result<(), OutputError> {
        let (vx, vy) = (
            (trm.m11 + trm.m21) * font_size,
            (trm.m12 + trm.m22) * font_size,
        );
        let fs = (vx * vy).abs().sqrt();
        let x = trm.m31;
        let y = self.height - trm.m32;
        if self.first_char {
            let dy = (y - self.last_y).abs();
            if dy > fs * 1.5 || (x < self.last_end && dy > fs * 0.5) {
                self.break_line();
            }
            if x > self.last_end + fs * 0.1 {
                self.push(" ", fs, y);
            }
        }
        let clean: String = ch
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        self.push(&clean, fs, y);
        self.first_char = false;
        self.last_y = y;
        self.last_end = x + width * fs;
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        self.first_char = true;
        Ok(())
    }

    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v[v.len() / 2]
}

fn read_page(doc: &Document, n: u32) -> PageInfo {
    let mut c = Collector::new();
    let res = catch_unwind(AssertUnwindSafe(|| output_doc_page(doc, &mut c, n)));
    let failed = !matches!(res, Ok(Ok(())));
    c.break_line();
    // jarak antarbaris: baris dengan jarak >= 1.3x median dianggap diawali celah
    let ys: Vec<f64> = c.done.iter().map(|d| d.2).collect();
    let mut dys: Vec<f64> = ys
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| *d > 0.1)
        .collect();
    let pitch = median(&mut dys);
    let mut lines = Vec::with_capacity(c.done.len());
    let mut chars = 0;
    for (i, (text, size, y)) in c.done.iter().enumerate() {
        chars += text.chars().filter(|ch| !ch.is_whitespace()).count();
        let gap = i == 0 || (pitch > 0.0 && (y - ys[i - 1]) >= pitch * 1.3);
        lines.push(Line {
            text: text.clone(),
            size: (size * 10.0).round() / 10.0,
            gap,
        });
    }
    PageInfo {
        n,
        lines,
        chars,
        failed,
    }
}

pub struct Loaded {
    doc: Document,
    pub bytes: u64,
    /// Nomor halaman (1-based) berurutan.
    pub page_nums: Vec<u32>,
}

pub fn load(path: &Path) -> Result<Loaded, KitError> {
    let bytes = file_size(path)?;
    let data = fs::read(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    let mut doc =
        Document::load_mem(&data).map_err(|e| KitError::input(format!("not a valid pdf: {e}")))?;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err(KitError::input("encrypted pdf: password required"));
    }
    fix_cid_widths(&mut doc);
    let page_nums: Vec<u32> = doc.get_pages().keys().copied().collect();
    if page_nums.is_empty() {
        return Err(KitError::input("not a valid pdf: no pages"));
    }
    Ok(Loaded {
        doc,
        bytes,
        page_nums,
    })
}

/// Batas ekspansi array `/W` per font (jumlah lebar), agar PDF jahat tidak menghabiskan memori.
const MAX_W_ENTRIES: usize = 200_000;

/// Ubah bentuk rentang `c_first c_last w` pada array `/W` menjadi bentuk daftar `c [w w ...]`.
/// `pdf-extract` 0.12 salah membaca bentuk rentang (ketiga nilainya diambil dari elemen yang sama
/// dan rentangnya kosong), sehingga lebar glyph jatuh ke `/DW`. Font monospace dari Chrome/Skia
/// (`/DW 0`, `/W [0 97 600.1]`) lalu berlebar nol dan setiap huruf disisipi spasi.
/// `None` bila tidak ada yang perlu diubah atau susunannya tak terduga (dibiarkan apa adanya).
fn expand_w(w: &[Object]) -> Option<Vec<Object>> {
    let mut out: Vec<Object> = Vec::new();
    let (mut i, mut changed, mut total) = (0usize, false, 0usize);
    while i < w.len() {
        let first = w[i].as_i64().ok()?;
        match w.get(i + 1)? {
            Object::Array(list) => {
                total += list.len();
                out.push(w[i].clone());
                out.push(w[i + 1].clone());
                i += 2;
            }
            other => {
                let last = other.as_i64().ok()?;
                let width = w.get(i + 2)?.clone();
                if last < first {
                    return None;
                }
                let n = usize::try_from(last - first + 1).ok()?;
                total += n;
                if total > MAX_W_ENTRIES {
                    return None;
                }
                out.push(Object::Integer(first));
                out.push(Object::Array(vec![width; n]));
                i += 3;
                changed = true;
            }
        }
        if total > MAX_W_ENTRIES {
            return None;
        }
    }
    changed.then_some(out)
}

/// Terapkan `expand_w` pada semua font CID (`/W` langsung atau lewat referensi).
fn fix_cid_widths(doc: &mut Document) {
    let mut edits: Vec<(ObjectId, Vec<Object>)> = Vec::new();
    for (id, obj) in &doc.objects {
        let Object::Dictionary(d) = obj else { continue };
        let is_cid = matches!(
            d.get(b"Subtype").and_then(Object::as_name),
            Ok(b"CIDFontType0" | b"CIDFontType2")
        );
        if !is_cid {
            continue;
        }
        match d.get(b"W") {
            Ok(Object::Array(w)) => {
                if let Some(fixed) = expand_w(w) {
                    edits.push((*id, fixed));
                }
            }
            Ok(Object::Reference(r)) => {
                if let Ok(Object::Array(w)) = doc.get_object(*r) {
                    if let Some(fixed) = expand_w(w) {
                        edits.push((*r, fixed));
                    }
                }
            }
            _ => {}
        }
    }
    for (id, fixed) in edits {
        match doc.objects.get_mut(&id) {
            Some(Object::Array(a)) => *a = fixed,
            Some(Object::Dictionary(d)) => d.set("W", Object::Array(fixed)),
            _ => {}
        }
    }
}

/// Judul dari kamus Info (UTF-16BE ber-BOM atau Latin-1).
fn info_title(doc: &Document) -> Option<String> {
    let info = match doc.trailer.get(b"Info").ok()? {
        Object::Reference(id) => doc.get_object(*id).ok()?.as_dict().ok()?,
        Object::Dictionary(d) => d,
        _ => return None,
    };
    let Object::String(raw, _) = info.get(b"Title").ok()? else {
        return None;
    };
    let text = if raw.starts_with(&[0xFE, 0xFF]) {
        let (pairs, _) = raw[2..].as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|c| u16::from_be_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|b| *b as char).collect()
    };
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let t = one_line(&clean, 120);
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

// --------------------------------------------------------------- heading

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub page: u32,
    pub level: u8,
    pub text: String,
}

fn norm_key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_ascii_digit())
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Baris yang berulang di banyak halaman (kepala/kaki halaman).
fn repeating(pages: &[PageInfo]) -> BTreeSet<String> {
    let mut count: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for p in pages {
        for l in &p.lines {
            count.entry(norm_key(&l.text)).or_default().insert(p.n);
        }
    }
    let need = (pages.len() * 3 / 10).max(3);
    if pages.len() < 3 {
        return BTreeSet::new();
    }
    count
        .into_iter()
        .filter(|(k, s)| !k.is_empty() && s.len() >= need)
        .map(|(k, _)| k)
        .collect()
}

/// Ukuran teks isi. Dokumen bisa punya beberapa kelas teks isi (cetak notebook: kode 6,5 pt dan
/// markdown 8 pt), jadi dipilih ukuran **terbesar** di antara kelas yang memuat >= 25% karakter;
/// kalau tidak ada yang sebesar itu, kelas dengan karakter terbanyak.
fn body_size(pages: &[PageInfo]) -> f64 {
    let mut h: BTreeMap<i64, usize> = BTreeMap::new();
    for p in pages {
        for l in &p.lines {
            let key = (l.size * 2.0).round() as i64;
            *h.entry(key).or_insert(0) += l.text.chars().count();
        }
    }
    let total: usize = h.values().sum();
    let big = h
        .iter()
        .filter(|(_, n)| **n * 4 >= total)
        .map(|(k, _)| *k)
        .max();
    let pick = big.or_else(|| {
        h.iter()
            .max_by_key(|(k, n)| (**n, std::cmp::Reverse(**k)))
            .map(|(k, _)| *k)
    });
    pick.map_or(0.0, |k| k as f64 / 2.0)
}

fn has_leader(s: &str) -> bool {
    s.contains("...") || s.contains("…") || s.contains(". . .")
}

fn letters(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().filter(|c| c.is_alphabetic())
}

/// Pola judul di ukuran isi: `BAB IV`, `2.1 Data`, atau baris huruf kapital pendek.
/// Mengembalikan level, hanya bila ada celah di atas baris.
fn pattern_level(text: &str, gap: bool) -> Option<u8> {
    if !gap || has_leader(text) {
        return None;
    }
    let t = text.trim();
    let len = t.chars().count();
    if !(3..=90).contains(&len)
        || t.ends_with(['.', ',', ';', ':']) && !t.ends_with("..") && len > 60
    {
        return None;
    }
    let upper = t.to_uppercase();
    if let Some(rest) = upper.strip_prefix("BAB ") {
        if rest
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || "IVXLC".contains(c))
        {
            return Some(1);
        }
    }
    // penomoran bertingkat: 1.1 / 2.3.4 / "1." diikuti judul
    let mut digits_parts = 0usize;
    let mut rest = t;
    loop {
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if n == 0 || n > 3 {
            break;
        }
        digits_parts += 1;
        rest = &rest[n..];
        match rest.strip_prefix('.') {
            Some(r) => rest = r,
            None => break,
        }
    }
    if digits_parts > 0 {
        let body = rest.trim_start();
        let starts_alpha = body.chars().next().is_some_and(char::is_alphabetic);
        let spaced = rest.starts_with(' ') || rest.is_empty();
        if starts_alpha && spaced && !t.ends_with('.') && (digits_parts >= 2 || len <= 60) {
            return Some(digits_parts.min(3) as u8);
        }
        return None;
    }
    let l: Vec<char> = letters(t).collect();
    let all_caps = l.len() >= 4 && l.iter().all(|c| c.is_uppercase());
    let no_digits = !t.chars().any(|c| c.is_ascii_digit());
    if all_caps && no_digits && len <= 60 {
        return Some(1);
    }
    None
}

/// Kandidat judul: berdasar ukuran font (`size`) atau pola penomoran (`level`).
struct Pick {
    page: u32,
    size: Option<f64>,
    level: Option<u8>,
    text: String,
}

pub fn detect_headings(pages: &[PageInfo]) -> Vec<Heading> {
    let body = body_size(pages);
    if body <= 0.0 {
        return Vec::new();
    }
    let skip = repeating(pages);
    let mut picks: Vec<Pick> = Vec::new();
    for p in pages {
        for l in &p.lines {
            let key = norm_key(&l.text);
            if skip.contains(&key) {
                continue;
            }
            let t = l.text.trim();
            let len = t.chars().count();
            if len < 2 || letters(t).count() < 2 || has_leader(t) {
                continue;
            }
            if l.size >= body * 1.15 && l.size >= body + 1.0 && len <= 120 && !t.ends_with(',') {
                picks.push(Pick {
                    page: p.n,
                    size: Some(l.size),
                    level: None,
                    text: t.to_string(),
                });
            } else if let Some(level) = pattern_level(t, l.gap) {
                picks.push(Pick {
                    page: p.n,
                    size: None,
                    level: Some(level),
                    text: t.to_string(),
                });
            }
        }
    }
    // level dari urutan ukuran (terbesar = 1), maksimal 3
    let mut sizes: Vec<i64> = picks
        .iter()
        .filter_map(|p| p.size)
        .map(|s| (s * 2.0).round() as i64)
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    let level_of_size = |s: f64| -> u8 {
        let k = (s * 2.0).round() as i64;
        let idx = sizes.iter().position(|x| *x == k).unwrap_or(0);
        (idx + 1).min(3) as u8
    };
    let mut out: Vec<Heading> = Vec::new();
    for Pick {
        page,
        size,
        level,
        text,
    } in picks
    {
        let lvl = match (size, level) {
            (Some(s), _) => level_of_size(s),
            (None, Some(l)) => l,
            _ => 1,
        };
        if out.last().is_some_and(|h| h.text == text && h.page == page) {
            continue;
        }
        out.push(Heading {
            page,
            level: lvl,
            text,
        });
        if out.len() >= MAX_HEADINGS {
            break;
        }
    }
    out
}

fn first_line(page: &PageInfo, skip: &BTreeSet<String>) -> Option<String> {
    page.lines
        .iter()
        .find(|l| {
            let t = l.text.trim();
            t.chars().count() >= 3
                && !t.chars().all(|c| c.is_ascii_digit() || c.is_whitespace())
                && !skip.contains(&norm_key(t))
        })
        .map(|l| one_line(&l.text, 100))
}

fn read_all(ld: &Loaded, limit: usize) -> Vec<PageInfo> {
    ld.page_nums
        .iter()
        .take(limit)
        .map(|n| read_page(&ld.doc, *n))
        .collect()
}

fn ranges(nums: &[u32]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < nums.len() {
        let mut j = i;
        while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
            j += 1;
        }
        out.push(if j > i {
            format!("{}-{}", nums[i], nums[j])
        } else {
            nums[i].to_string()
        });
        i = j + 1;
    }
    out.join(",")
}

pub fn summary(path: &Path) -> Result<Report, KitError> {
    let ld = load(path)?;
    let total = ld.page_nums.len();
    let pages = read_all(&ld, MAX_PAGES);
    let empty: Vec<u32> = pages.iter().filter(|p| p.chars == 0).map(|p| p.n).collect();
    let failed: Vec<u32> = pages.iter().filter(|p| p.failed).map(|p| p.n).collect();
    let status = if empty.len() == pages.len() {
        "scan"
    } else if empty.is_empty() {
        "text"
    } else {
        "mixed"
    };
    let skip = repeating(&pages);
    let heads = detect_headings(&pages);
    let title = info_title(&ld.doc);

    let mut m = json_base("pdf", path, ld.bytes);
    m.insert("pages".into(), json!(total));
    m.insert("text".into(), json!(status));
    m.insert("empty_pages".into(), json!(empty));
    m.insert("failed_pages".into(), json!(failed));
    m.insert("title".into(), json!(title));
    m.insert(
        "headings".into(),
        json!(heads
            .iter()
            .map(|h| json!({"page": h.page, "level": h.level, "text": h.text}))
            .collect::<Vec<_>>()),
    );
    let firsts: Vec<(u32, String)> = pages
        .iter()
        .map(|p| (p.n, first_line(p, &skip).unwrap_or_default()))
        .collect();
    m.insert(
        "first_lines".into(),
        json!(firsts
            .iter()
            .map(|(n, t)| json!({"page": n, "text": t}))
            .collect::<Vec<_>>()),
    );
    let mut r = Report::new(Value::Object(m));

    let label = match status {
        "text" => "text".to_string(),
        "scan" => "scan (no text layer)".to_string(),
        _ => format!(
            "mixed ({} of {} pages without text)",
            empty.len(),
            pages.len()
        ),
    };
    r.line(head_line(
        "pdf",
        path,
        ld.bytes,
        &format!(
            "{total} {}, {label}",
            if total == 1 { "page" } else { "pages" }
        ),
    ));
    if status != "text" {
        let list = ranges(&empty);
        let hint = if status == "scan" {
            "scanned? text extraction needs OCR (not built in)"
        } else {
            "scanned pages?"
        };
        r.line(format!(
            "warn: no text on pages {} - {hint}",
            truncate_chars(&list, 60)
        ));
    }
    if !failed.is_empty() {
        r.line(format!(
            "warn: could not read pages {}",
            truncate_chars(&ranges(&failed), 60)
        ));
    }
    if total > pages.len() {
        r.line(format!(
            "note: summary covers the first {} of {total} pages",
            pages.len()
        ));
    }
    if let Some(t) = &title {
        r.line(format!("title: {t}"));
    }
    if status != "scan" {
        if heads.is_empty() {
            r.line("headings: none detected");
        } else {
            let more = if heads.len() >= MAX_HEADINGS {
                "+, first ones only"
            } else {
                ""
            };
            r.line(format!("headings ({}{more}):", heads.len()));
            for h in &heads {
                let indent = "  ".repeat(h.level as usize);
                r.line(format!("{indent}p{}  {}", h.page, one_line(&h.text, 90)));
            }
        }
        r.line("pages (first line):");
        for (n, t) in &firsts {
            if !t.is_empty() {
                r.line(format!("  p{n}  {t}"));
            }
        }
    }
    Ok(r)
}

pub fn scan(path: &Path, v: Visit) -> Result<(), KitError> {
    let ld = load(path)?;
    for n in &ld.page_nums {
        let p = read_page(&ld.doc, *n);
        for (i, l) in p.lines.iter().enumerate() {
            if !v(&format!("p{}:{}", p.n, i + 1), &l.text) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Teks halaman `a..=b` (`--page`).
pub fn pages(path: &Path, a: usize, b: usize) -> Result<Report, KitError> {
    let ld = load(path)?;
    let total = ld.page_nums.len();
    if a > total {
        return Err(KitError::input(format!(
            "page {a} out of range (1..{total})"
        )));
    }
    let b = b.min(total);
    let mut m = json_base("pdf", path, ld.bytes);
    let mut items = Vec::new();
    let mut r = Report::new(Value::Null);
    for n in a..=b {
        let p = read_page(&ld.doc, ld.page_nums[n - 1]);
        r.line(format!("-- p{n} ({} lines) --", p.lines.len()));
        if p.lines.is_empty() {
            r.line("(no text on this page)");
        }
        for l in &p.lines {
            r.line(truncate_chars(&l.text, LINE_CAP));
        }
        items.push(
            json!({"page": n, "lines": p.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>()}),
        );
    }
    m.insert("pages".into(), json!(items));
    r.json = Value::Object(m);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, size: f64, gap: bool) -> Line {
        Line {
            text: text.into(),
            size,
            gap,
        }
    }

    fn page(n: u32, lines: Vec<Line>) -> PageInfo {
        let chars = lines.iter().map(|l| l.text.len()).sum();
        PageInfo {
            n,
            lines,
            chars,
            failed: false,
        }
    }

    #[test]
    fn size_based_headings_get_levels() {
        let body = |t: &str| line(t, 12.0, false);
        let p1 = page(
            1,
            vec![
                line("Laporan Praktikum", 18.0, true),
                line("1 Pendahuluan", 16.0, true),
                body("Isi paragraf yang cukup panjang untuk menjadi ukuran isi dokumen ini."),
                body("Isi paragraf kedua yang juga cukup panjang untuk menjadi isi dokumen."),
                line("Latar Belakang", 14.0, true),
                body("Isi paragraf ketiga yang juga cukup panjang untuk jadi isi dokumen."),
            ],
        );
        let h = detect_headings(&[p1]);
        let got: Vec<(u8, &str)> = h.iter().map(|h| (h.level, h.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (1, "Laporan Praktikum"),
                (2, "1 Pendahuluan"),
                (3, "Latar Belakang")
            ]
        );
    }

    #[test]
    fn w_range_form_is_expanded_to_list_form() {
        // bentuk Chrome/Skia: /W [0 3 600.5]
        let w = vec![Object::Integer(0), Object::Integer(3), Object::Real(600.5)];
        let out = expand_w(&w).expect("range form must be rewritten");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Object::Integer(0));
        let Object::Array(list) = &out[1] else {
            panic!("list expected")
        };
        assert_eq!(list.len(), 4);
        assert!(list.iter().all(|o| *o == Object::Real(600.5)));
    }

    #[test]
    fn w_list_form_and_mixed_forms() {
        let list = vec![
            Object::Integer(5),
            Object::Array(vec![Object::Integer(500), Object::Integer(600)]),
        ];
        assert!(expand_w(&list).is_none(), "list form needs no change");
        let mixed = vec![
            Object::Integer(1),
            Object::Array(vec![Object::Integer(250)]),
            Object::Integer(10),
            Object::Integer(11),
            Object::Integer(700),
        ];
        let out = expand_w(&mixed).expect("mixed has a range");
        assert_eq!(out.len(), 4);
        assert_eq!(out[2], Object::Integer(10));
    }

    #[test]
    fn w_malformed_or_huge_is_left_alone() {
        // rentang terbalik, elemen kurang, dan rentang raksasa tidak boleh panic atau memakan memori
        let reversed = vec![Object::Integer(9), Object::Integer(2), Object::Integer(500)];
        assert!(expand_w(&reversed).is_none());
        let short = vec![Object::Integer(0), Object::Integer(5)];
        assert!(expand_w(&short).is_none());
        let huge = vec![
            Object::Integer(0),
            Object::Integer(10_000_000),
            Object::Integer(500),
        ];
        assert!(expand_w(&huge).is_none());
        let not_ints = vec![
            Object::Name(b"x".to_vec()),
            Object::Integer(1),
            Object::Integer(2),
        ];
        assert!(expand_w(&not_ints).is_none());
    }

    #[test]
    fn two_body_classes_do_not_turn_paragraphs_into_headings() {
        // meniru cetak notebook: kode 6,5 pt, teks markdown 8 pt, judul sedikit dan lebih besar
        let code = |t: &str| line(t, 6.5, false);
        let text = |t: &str| line(t, 8.0, false);
        let mut lines = vec![line("1. Extract: membaca dataset", 12.5, true)];
        for _ in 0..30 {
            lines.push(code(
                "df = pd.read_excel(nama_file, sheet_name='qris_dompet_digital')",
            ));
        }
        for _ in 0..20 {
            lines.push(text(
                "Data terdiri dari 240 baris dan 10 kolom, satu baris untuk satu responden.",
            ));
        }
        lines.push(line("2. Transform dan Load", 11.5, true));
        let h = detect_headings(&[page(1, lines)]);
        let got: Vec<&str> = h.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(
            got,
            vec!["1. Extract: membaca dataset", "2. Transform dan Load"]
        );
    }

    #[test]
    fn pattern_headings_at_body_size() {
        let b = |t: &str| line(t, 12.0, false);
        let p = page(
            2,
            vec![
                line("BAB II TINJAUAN PUSTAKA", 12.0, true),
                b("Paragraf isi yang panjang untuk menjadi ukuran isi dokumen ini saja."),
                line("2.1 Jaringan Komputer", 12.0, true),
                b("Paragraf isi yang panjang untuk menjadi ukuran isi dokumen ini saja."),
                line("DAFTAR PUSTAKA", 12.0, true),
                line("Pendahuluan ........ 3", 12.0, true),
            ],
        );
        let h = detect_headings(&[p]);
        let got: Vec<(u8, &str)> = h.iter().map(|h| (h.level, h.text.as_str())).collect();
        assert_eq!(
            got,
            vec![
                (1, "BAB II TINJAUAN PUSTAKA"),
                (2, "2.1 Jaringan Komputer"),
                (1, "DAFTAR PUSTAKA")
            ]
        );
    }

    #[test]
    fn pattern_needs_a_gap() {
        assert_eq!(pattern_level("2.1 Jaringan Komputer", false), None);
        assert_eq!(pattern_level("2.1 Jaringan Komputer", true), Some(2));
        assert_eq!(pattern_level("1. Pendahuluan", true), Some(1));
        assert_eq!(pattern_level("2.5 GHz", true), Some(2));
        assert_eq!(pattern_level("38,2 Mbps", true), None);
    }

    #[test]
    fn repeating_header_is_not_a_heading() {
        let mk = |n| {
            page(
                n,
                vec![
                    line("LAPORAN PRAKTIKUM JARINGAN", 14.0, true),
                    line(
                        "isi teks panjang untuk ukuran isi dokumen ini saja ya",
                        12.0,
                        false,
                    ),
                    line(
                        "isi teks panjang lagi untuk ukuran isi dokumen ini saja",
                        12.0,
                        false,
                    ),
                ],
            )
        };
        let pages: Vec<PageInfo> = (1..=5).map(mk).collect();
        assert!(detect_headings(&pages).is_empty());
    }

    #[test]
    fn ranges_compress() {
        assert_eq!(ranges(&[1, 2, 3, 5, 7, 8]), "1-3,5,7-8");
        assert_eq!(ranges(&[]), "");
    }
}
