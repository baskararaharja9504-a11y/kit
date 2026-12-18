//! xlsx/csv: sheet, ukuran, kolom (nama, tipe, % kosong, min/maks/rata-rata atau 3 nilai teratas),
//! 3 baris contoh. Dibaca sebagai aliran baris, jadi memori tidak bergantung ukuran berkas.

use crate::ooxml::Package;
use crate::{file_size, head_line, io_msg, json_base, Kind, Report, Visit};
use calamine::{DataRef, Reader, Xlsx};
use kit_core::error::KitError;
use kit_core::text::{one_line, truncate_chars};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Statistik dihitung dari paling banyak sekian baris pertama.
const MAX_ROWS: usize = 200_000;
const MAX_COLS: usize = 256;
const MAX_DISTINCT: usize = 500;
const MAX_RANGE_ROWS: usize = 1000;
const SAMPLE_ROWS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Empty,
    Int(i64),
    Num(f64),
    Text(String),
    Bool(bool),
    Date(String),
}

impl V {
    fn is_empty(&self) -> bool {
        matches!(self, V::Empty)
    }

    fn show(&self) -> String {
        match self {
            V::Empty => String::new(),
            V::Int(i) => i.to_string(),
            V::Num(f) => fmt_f64(*f),
            V::Text(s) | V::Date(s) => s.clone(),
            V::Bool(b) => b.to_string(),
        }
    }
}

/// `0 -> A`, `25 -> Z`, `26 -> AA`.
pub fn col_letter(mut i: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn fmt_f64(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else if v.abs() >= 1000.0 {
        format!("{v:.1}")
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Serial tanggal Excel -> `YYYY-MM-DD` (+ ` HH:MM` bila ada pecahan hari).
fn serial_to_iso(serial: f64) -> String {
    let days = serial.floor() as i64;
    let z = days - 25569 + 719_468; // hari sejak 0000-03-01
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let frac = serial - serial.floor();
    if frac > 1e-9 {
        let mins = (frac * 1440.0).round() as i64;
        format!(
            "{y:04}-{m:02}-{d:02} {:02}:{:02}",
            (mins / 60) % 24,
            mins % 60
        )
    } else {
        format!("{y:04}-{m:02}-{d:02}")
    }
}

/// Tebak tipe sel CSV. Nol di depan ("0812"), angka sangat panjang, dan nilai campur tetap teks.
fn classify(raw: &str) -> V {
    let s = raw.trim();
    if s.is_empty() {
        return V::Empty;
    }
    match s {
        "true" | "TRUE" | "True" => return V::Bool(true),
        "false" | "FALSE" | "False" => return V::Bool(false),
        _ => {}
    }
    let digits = s.strip_prefix('-').unwrap_or(s);
    let all_digits = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    if all_digits {
        let leading_zero = digits.len() > 1 && digits.starts_with('0');
        if !leading_zero && digits.len() <= 15 {
            if let Ok(i) = s.parse::<i64>() {
                return V::Int(i);
            }
        }
        return V::Text(s.to_string());
    }
    if is_iso_date(s) {
        return V::Date(s.to_string());
    }
    // desimal: 12.5 atau 12,5 (koma hanya bila tepat satu dan tanpa titik)
    let norm = if s.matches(',').count() == 1 && !s.contains('.') {
        s.replace(',', ".")
    } else {
        s.to_string()
    };
    let nd = norm.strip_prefix('-').unwrap_or(&norm);
    let numeric_shape = nd.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && nd.bytes().filter(|b| *b == b'.').count() == 1
        && nd.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && nd.as_bytes().last().is_some_and(u8::is_ascii_digit);
    if numeric_shape {
        if let Ok(f) = norm.parse::<f64>() {
            return V::Num(f);
        }
    }
    V::Text(s.to_string())
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && (b.len() == 10 || b[10] == b'T' || b[10] == b' ')
}

fn conv_xlsx(d: &DataRef) -> V {
    match d {
        DataRef::Empty => V::Empty,
        DataRef::Int(i) => V::Int(*i),
        DataRef::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                V::Int(*f as i64)
            } else {
                V::Num(*f)
            }
        }
        DataRef::String(s) => text_or_empty(s),
        DataRef::SharedString(s) => text_or_empty(s),
        DataRef::Bool(b) => V::Bool(*b),
        DataRef::DateTime(dt) => {
            if dt.is_duration() {
                V::Num(dt.as_f64())
            } else {
                V::Date(serial_to_iso(dt.as_f64()))
            }
        }
        DataRef::DateTimeIso(s) => V::Date(s.clone()),
        DataRef::DurationIso(s) => V::Text(s.clone()),
        DataRef::Error(e) => V::Text(e.to_string()),
    }
}

fn text_or_empty(s: &str) -> V {
    if s.trim().is_empty() {
        V::Empty
    } else {
        V::Text(s.to_string())
    }
}

type RowFn<'a> = &'a mut dyn FnMut(usize, Vec<V>) -> bool;

// ---------------------------------------------------------------- pembaca

fn sniff_delim(path: &Path) -> Result<u8, KitError> {
    let ext_tsv = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tsv"));
    if ext_tsv {
        return Ok(b'\t');
    }
    let mut head = vec![0u8; 16 * 1024];
    let n = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    head.truncate(n);
    let text = String::from_utf8_lossy(&head);
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut counts = [0usize; 4];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => counts[0] += 1,
            ';' if !quoted => counts[1] += 1,
            '\t' if !quoted => counts[2] += 1,
            '|' if !quoted => counts[3] += 1,
            _ => {}
        }
    }
    let best = (0..4)
        .max_by_key(|i| (counts[*i], std::cmp::Reverse(*i)))
        .unwrap_or(0);
    Ok(if counts[best] == 0 {
        b','
    } else {
        b",;\t|"[best]
    })
}

fn walk_csv(path: &Path, f: RowFn) -> Result<u8, KitError> {
    let delim = sniff_delim(path)?;
    let file = File::open(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim)
        .has_headers(false)
        .flexible(true)
        .from_reader(BufReader::new(file));
    let mut rec = csv::ByteRecord::new();
    let mut n = 0usize;
    loop {
        match rdr.read_byte_record(&mut rec) {
            Ok(false) => break,
            Ok(true) => {}
            Err(e) => return Err(KitError::input(format!("bad csv near row {}: {e}", n + 1))),
        }
        n += 1;
        let mut row: Vec<V> = rec
            .iter()
            .take(MAX_COLS)
            .map(|b| classify(&String::from_utf8_lossy(b)))
            .collect();
        if n == 1 {
            // BOM UTF-8 melekat di sel pertama
            if let Some(first) = rec.get(0) {
                if first.starts_with(&[0xEF, 0xBB, 0xBF]) {
                    let s = String::from_utf8_lossy(&first[3..]).into_owned();
                    row[0] = classify(&s);
                }
            }
        }
        if row.iter().all(V::is_empty) {
            continue;
        }
        if !f(n, row) {
            break;
        }
    }
    Ok(delim)
}

type Book = Xlsx<BufReader<File>>;

fn open_xlsx(path: &Path) -> Result<Book, KitError> {
    file_size(path)?;
    Package::open(path, "xlsx")?.check_sizes()?;
    let file = File::open(path)
        .map_err(|e| KitError::input(format!("cannot read {}: {}", path.display(), io_msg(&e))))?;
    Xlsx::new(BufReader::new(file)).map_err(|e| KitError::input(format!("not a valid xlsx: {e}")))
}

/// `A1:H5001`. Kosong bila berkas tidak mendeklarasikan dimensi (calamine memberi `A1:A1`),
/// agar angka palsu tidak ditampilkan.
fn dims_text(d: calamine::Dimensions) -> String {
    if d.start == (0, 0) && d.end == (0, 0) {
        return String::new();
    }
    format!(
        "{}{}:{}{}",
        col_letter(d.start.1 as usize),
        d.start.0 + 1,
        col_letter(d.end.1 as usize),
        d.end.0 + 1
    )
}

/// Alirkan baris tak kosong satu sheet; kembalikan rentang dimensi terdeklarasi (`A1:H5001`).
fn walk_xlsx(wb: &mut Book, sheet: &str, f: RowFn) -> Result<String, KitError> {
    let mut reader = wb
        .worksheet_cells_reader(sheet)
        .map_err(|e| KitError::input(format!("cannot read sheet '{sheet}': {e}")))?;
    let dims = dims_text(reader.dimensions());
    let mut cur: Option<u32> = None;
    let mut vals: Vec<V> = Vec::new();
    loop {
        let cell = reader
            .next_cell()
            .map_err(|e| KitError::input(format!("bad sheet '{sheet}': {e}")))?;
        let Some(cell) = cell else { break };
        let (r, c) = cell.get_position();
        let v = conv_xlsx(cell.get_value());
        if v.is_empty() {
            continue;
        }
        if cur != Some(r) {
            if let Some(pr) = cur {
                if !f(pr as usize + 1, std::mem::take(&mut vals)) {
                    return Ok(dims);
                }
            }
            cur = Some(r);
        }
        let c = c as usize;
        if c >= MAX_COLS {
            continue;
        }
        if vals.len() <= c {
            vals.resize(c + 1, V::Empty);
        }
        vals[c] = v;
    }
    if let Some(pr) = cur {
        f(pr as usize + 1, vals);
    }
    Ok(dims)
}

struct SheetInfo {
    name: String,
    dims: String,
    hidden: bool,
}

/// Daftar sheet dengan dimensi terdeklarasi (tanpa memindai isi).
fn xlsx_sheets(wb: &mut Book) -> Result<Vec<SheetInfo>, KitError> {
    let meta: Vec<(String, bool)> = wb
        .sheets_metadata()
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                !matches!(s.visible, calamine::SheetVisible::Visible),
            )
        })
        .collect();
    let mut out = Vec::new();
    for (name, hidden) in meta {
        let dims = match wb.worksheet_cells_reader(&name) {
            Ok(r) => dims_text(r.dimensions()),
            Err(_) => String::new(),
        };
        out.push(SheetInfo { name, dims, hidden });
    }
    Ok(out)
}

// ----------------------------------------------------------------- statistik

#[derive(Default)]
struct Col {
    nonempty: usize,
    ints: usize,
    nums: usize,
    texts: usize,
    bools: usize,
    dates: usize,
    min: Option<f64>,
    max: Option<f64>,
    sum: f64,
    dmin: Option<String>,
    dmax: Option<String>,
    top: BTreeMap<String, usize>,
    overflow: bool,
}

impl Col {
    fn add(&mut self, v: &V) {
        let mut num = None;
        match v {
            V::Empty => return,
            V::Int(i) => {
                self.ints += 1;
                num = Some(*i as f64);
            }
            V::Num(f) => {
                self.nums += 1;
                num = Some(*f);
            }
            V::Text(s) => {
                self.texts += 1;
                let key = truncate_chars(s, 40);
                if self.top.contains_key(&key) || self.top.len() < MAX_DISTINCT {
                    *self.top.entry(key).or_insert(0) += 1;
                } else {
                    self.overflow = true;
                }
            }
            V::Bool(_) => self.bools += 1,
            V::Date(s) => {
                self.dates += 1;
                if self.dmin.as_ref().is_none_or(|m| s < m) {
                    self.dmin = Some(s.clone());
                }
                if self.dmax.as_ref().is_none_or(|m| s > m) {
                    self.dmax = Some(s.clone());
                }
            }
        }
        if let Some(n) = num {
            self.sum += n;
            self.min = Some(self.min.map_or(n, |m| m.min(n)));
            self.max = Some(self.max.map_or(n, |m| m.max(n)));
        }
        self.nonempty += 1;
    }

    fn type_name(&self) -> &'static str {
        let n = self.nonempty;
        if n == 0 {
            "empty"
        } else if self.ints == n {
            "int"
        } else if self.ints + self.nums == n {
            "num"
        } else if self.texts == n {
            "text"
        } else if self.bools == n {
            "bool"
        } else if self.dates == n {
            "date"
        } else {
            "mixed"
        }
    }

    fn top3(&self) -> Vec<(&String, usize)> {
        let mut v: Vec<(&String, usize)> = self.top.iter().map(|(k, n)| (k, *n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        v.truncate(3);
        v
    }
}

#[derive(Default)]
struct Table {
    /// Nomor baris sumber dan nilai baris pertama yang belum diputuskan sebagai header atau data.
    pending: Option<(usize, Vec<V>)>,
    decided: bool,
    header: Option<Vec<String>>,
    header_row: usize,
    cols: Vec<Col>,
    data_rows: usize,
    total_rows: usize,
    sample: Vec<(usize, Vec<V>)>,
    capped: bool,
    /// Perkiraan jumlah baris berkas (hitung newline) bila pemindaian berhenti di batas; hanya csv.
    file_lines: Option<usize>,
}

fn looks_like_header(row: &[V]) -> bool {
    let cells: Vec<&V> = row.iter().filter(|v| !v.is_empty()).collect();
    if cells.is_empty() || cells.len() * 2 < row.len() {
        return false;
    }
    let mut seen: Vec<String> = Vec::new();
    for c in cells {
        match c {
            V::Text(s) => {
                let k = s.to_lowercase();
                if seen.contains(&k) {
                    return false;
                }
                seen.push(k);
            }
            _ => return false,
        }
    }
    true
}

impl Table {
    /// Terima satu baris; `false` bila pemindaian harus berhenti (batas baris).
    fn push(&mut self, rownum: usize, row: Vec<V>) -> bool {
        if self.total_rows >= MAX_ROWS {
            self.capped = true;
            return false;
        }
        self.total_rows += 1;
        if !self.decided {
            match self.pending.take() {
                None => {
                    self.pending = Some((rownum, row));
                    return true;
                }
                Some((fr, first)) => {
                    self.decided = true;
                    if looks_like_header(&first) {
                        self.header = Some(first.iter().map(|v| one_line(&v.show(), 40)).collect());
                        self.header_row = fr;
                    } else {
                        self.feed(fr, first);
                    }
                }
            }
        }
        self.feed(rownum, row);
        true
    }

    fn finish(&mut self) {
        if let Some((fr, first)) = self.pending.take() {
            self.decided = true;
            self.feed(fr, first);
        }
    }

    fn feed(&mut self, rownum: usize, row: Vec<V>) {
        self.data_rows += 1;
        if self.cols.len() < row.len() {
            self.cols.resize_with(row.len(), Col::default);
        }
        for (i, v) in row.iter().enumerate() {
            self.cols[i].add(v);
        }
        if self.sample.len() < SAMPLE_ROWS {
            self.sample.push((rownum, row));
        }
    }

    fn col_name(&self, i: usize) -> String {
        match self.header.as_ref().and_then(|h| h.get(i)) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => "-".into(),
        }
    }
}

fn fill_table(
    path: &Path,
    kind: Kind,
    sheet: Option<&str>,
) -> Result<(Table, String, String), KitError> {
    let mut t = Table::default();
    let (note, dims) = match kind {
        Kind::Csv => {
            let d = walk_csv(path, &mut |n, row| t.push(n, row))?;
            if t.capped {
                t.file_lines = count_file_lines(path);
            }
            (format!("delim '{}'", delim_label(d)), String::new())
        }
        _ => {
            let mut wb = open_xlsx(path)?;
            let name = resolve_sheet(&mut wb, sheet)?;
            let dims = walk_xlsx(&mut wb, &name, &mut |n, row| t.push(n, row))?;
            (name, dims)
        }
    };
    t.finish();
    Ok((t, note, dims))
}

/// Jumlah baris (newline) berkas, dibaca per potongan; `None` bila gagal dibaca.
fn count_file_lines(path: &Path) -> Option<usize> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; 1 << 16];
    let (mut n, mut last) = (0usize, b'\n');
    loop {
        let got = f.read(&mut buf).ok()?;
        if got == 0 {
            break;
        }
        n += buf[..got].iter().filter(|b| **b == b'\n').count();
        last = buf[got - 1];
    }
    Some(if last == b'\n' { n } else { n + 1 })
}

fn delim_label(d: u8) -> String {
    match d {
        b'\t' => "\\t".into(),
        other => (other as char).to_string(),
    }
}

/// Nama sheet: yang diminta (nama, tak peka huruf besar, atau `#N`), atau sheet tampak pertama.
fn resolve_sheet(wb: &mut Book, want: Option<&str>) -> Result<String, KitError> {
    let metas: Vec<(String, bool)> = wb
        .sheets_metadata()
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                matches!(s.visible, calamine::SheetVisible::Visible),
            )
        })
        .collect();
    if metas.is_empty() {
        return Err(KitError::input("xlsx has no sheets"));
    }
    let Some(w) = want else {
        let pick = metas.iter().find(|m| m.1).unwrap_or(&metas[0]);
        return Ok(pick.0.clone());
    };
    if let Some(idx) = w.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
        return metas
            .get(idx.wrapping_sub(1))
            .map(|m| m.0.clone())
            .ok_or_else(|| {
                KitError::input(format!("sheet #{idx} out of range (1..{})", metas.len()))
            });
    }
    metas
        .iter()
        .find(|m| m.0.eq_ignore_ascii_case(w))
        .map(|m| m.0.clone())
        .ok_or_else(|| {
            let names: Vec<&str> = metas.iter().take(6).map(|m| m.0.as_str()).collect();
            KitError::input(format!(
                "sheet '{w}' not found (have: {})",
                names.join(", ")
            ))
        })
}

// ---------------------------------------------------------------- tampilan

struct ColInfo {
    letter: String,
    name: String,
    ty: &'static str,
    empty_pct: usize,
    summary: String,
    json: Value,
}

fn describe(t: &Table) -> (Vec<ColInfo>, usize) {
    let mut out = Vec::new();
    let mut all_empty = 0usize;
    for (i, c) in t.cols.iter().enumerate() {
        if c.nonempty == 0 {
            all_empty += 1;
            continue;
        }
        let empty = t.data_rows.saturating_sub(c.nonempty);
        let empty_pct = (empty * 100 + t.data_rows / 2)
            .checked_div(t.data_rows)
            .unwrap_or(0);
        let ty = c.type_name();
        let (summary, extra) = match ty {
            "int" | "num" => {
                let n = (c.ints + c.nums) as f64;
                let (mn, mx, avg) = (c.min.unwrap_or(0.0), c.max.unwrap_or(0.0), c.sum / n);
                (
                    format!(
                        "min {} max {} avg {}",
                        fmt_f64(mn),
                        fmt_f64(mx),
                        fmt_f64(avg)
                    ),
                    json!({"min": mn, "max": mx, "avg": avg}),
                )
            }
            "text" => {
                let distinct = if c.overflow {
                    format!("{}+ distinct", c.top.len())
                } else {
                    format!("{} distinct", c.top.len())
                };
                let top = c.top3();
                let show_top = top.first().is_some_and(|t| t.1 > 1);
                let mut s = distinct.clone();
                if show_top {
                    let parts: Vec<String> = top
                        .iter()
                        .map(|(k, n)| format!("{}({n})", truncate_chars(k, 18)))
                        .collect();
                    s = format!("{distinct}; top: {}", parts.join(", "));
                }
                (
                    s,
                    json!({"distinct": c.top.len(), "distinct_capped": c.overflow,
                           "top": top.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>()}),
                )
            }
            "bool" => (format!("{} values", c.bools), json!({})),
            "date" => (
                format!(
                    "{} .. {}",
                    c.dmin.clone().unwrap_or_default(),
                    c.dmax.clone().unwrap_or_default()
                ),
                json!({"min": c.dmin, "max": c.dmax}),
            ),
            _ => {
                let mut parts = Vec::new();
                for (lbl, n) in [
                    ("int", c.ints),
                    ("num", c.nums),
                    ("text", c.texts),
                    ("bool", c.bools),
                    ("date", c.dates),
                ] {
                    if n > 0 {
                        parts.push(format!("{lbl} {n}"));
                    }
                }
                (parts.join(", "), json!({}))
            }
        };
        let name = t.col_name(i);
        let letter = col_letter(i);
        let mut j = json!({"col": letter, "name": name, "type": ty, "empty_pct": empty_pct});
        if let (Some(o), Some(e)) = (j.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                o.insert(k.clone(), v.clone());
            }
        }
        out.push(ColInfo {
            letter,
            name,
            ty,
            empty_pct,
            summary,
            json: j,
        });
    }
    (out, all_empty)
}

/// Baris contoh pada ringkasan: sel dipangkas pendek agar muat anggaran.
fn row_line(rownum: usize, row: &[V]) -> String {
    row_line_w(rownum, row, 24, 150)
}

/// Baris pada irisan `--section 10-20`: pengguna memintanya, jadi sel (misalnya catatan atau
/// komentar panjang) diberi ruang jauh lebih lebar.
fn row_line_w(rownum: usize, row: &[V], cell_cap: usize, line_cap: usize) -> String {
    let cells: Vec<String> = row
        .iter()
        .map(|v| truncate_chars(&one_line(&v.show(), cell_cap), cell_cap))
        .collect();
    truncate_chars(&format!("  r{rownum}: {}", cells.join(" | ")), line_cap)
}

/// Blok statistik satu tabel, ditambahkan ke `r`.
fn table_block(r: &mut Report, t: &Table, title: &str) -> Value {
    let (cols, all_empty) = describe(t);
    let ncols = t.cols.len();
    let plus = if t.capped { "+" } else { "" };
    let mut head = format!("{title}: {}{plus} rows x {ncols} cols", t.data_rows);
    if t.header.is_some() {
        head.push_str(&format!(", header row {}", t.header_row));
    } else {
        head.push_str(", no header");
    }
    if t.capped {
        head.push_str(&format!(", stats from first {MAX_ROWS} rows"));
        if let Some(n) = t.file_lines {
            head.push_str(&format!(", ~{n} lines in file"));
        }
    }
    r.line(head);
    let name_w = cols
        .iter()
        .map(|c| c.name.chars().count())
        .max()
        .unwrap_or(1)
        .min(16);
    let letter_w = cols.iter().map(|c| c.letter.len()).max().unwrap_or(1);
    for c in &cols {
        r.line(format!(
            "  {:<lw$} {:<nw$} {:<5} {:>3}% empty  {}",
            c.letter,
            truncate_chars(&c.name, 16),
            c.ty,
            c.empty_pct,
            c.summary,
            lw = letter_w,
            nw = name_w
        ));
    }
    if all_empty > 0 {
        r.line(format!("  ({all_empty} fully empty column(s) not shown)"));
    }
    if !t.sample.is_empty() {
        r.line("sample:");
        for (n, row) in &t.sample {
            r.line(row_line(*n, row));
        }
    }
    json!({
        "rows": t.data_rows,
        "cols": ncols,
        "header": t.header.is_some(),
        "header_row": if t.header.is_some() { json!(t.header_row) } else { Value::Null },
        "capped": t.capped,
        "file_lines": t.file_lines,
        "columns": cols.iter().map(|c| c.json.clone()).collect::<Vec<_>>(),
        "sample": t.sample.iter().map(|(n, row)| json!({
            "row": n,
            "values": row.iter().map(V::show).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

pub fn summary(path: &Path, kind: Kind) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let mut m = json_base(kind.name(), path, bytes);
    let mut r = Report::new(Value::Null);
    if kind == Kind::Csv {
        let (t, note, _) = fill_table(path, kind, None)?;
        r.line(head_line("csv", path, bytes, &note));
        let block = table_block(&mut r, &t, "table");
        m.insert("table".into(), block);
    } else {
        let mut wb = open_xlsx(path)?;
        let sheets = xlsx_sheets(&mut wb)?;
        r.line(head_line(
            "xlsx",
            path,
            bytes,
            &format!("{} sheet(s)", sheets.len()),
        ));
        let list: Vec<String> = sheets
            .iter()
            .map(|s| {
                let hid = if s.hidden { " (hidden)" } else { "" };
                if s.dims.is_empty() {
                    format!("{}{hid}", s.name)
                } else {
                    format!("{} {}{hid}", s.name, s.dims)
                }
            })
            .collect();
        r.line(format!("sheets: {}", list.join(", ")));
        m.insert(
            "sheets".into(),
            json!(sheets
                .iter()
                .map(|s| json!({"name": s.name, "dims": s.dims, "hidden": s.hidden}))
                .collect::<Vec<_>>()),
        );
        let name = resolve_sheet(&mut wb, None)?;
        let mut t = Table::default();
        walk_xlsx(&mut wb, &name, &mut |n, row| t.push(n, row))?;
        t.finish();
        let block = table_block(&mut r, &t, &format!("sheet \"{name}\""));
        m.insert("sheet".into(), json!(name));
        m.insert("table".into(), block);
        if sheets.len() > 1 {
            r.line("other sheets: --section <name> (or #N)");
        }
    }
    r.json = Value::Object(m);
    Ok(r)
}

pub fn scan(path: &Path, kind: Kind, v: Visit) -> Result<(), KitError> {
    let visit_row =
        |prefix: &str, n: usize, row: Vec<V>, v: &mut dyn FnMut(&str, &str) -> bool| -> bool {
            for (i, cell) in row.iter().enumerate() {
                if cell.is_empty() {
                    continue;
                }
                if !v(&format!("{prefix}{}{n}", col_letter(i)), &cell.show()) {
                    return false;
                }
            }
            true
        };
    if kind == Kind::Csv {
        walk_csv(path, &mut |n, row| visit_row("", n, row, v))?;
        return Ok(());
    }
    let mut wb = open_xlsx(path)?;
    let names: Vec<String> = wb.sheet_names();
    for name in names {
        let prefix = format!("{name}!");
        let mut go = true;
        walk_xlsx(&mut wb, &name, &mut |n, row| {
            go = visit_row(&prefix, n, row, v);
            go
        })?;
        if !go {
            break;
        }
    }
    Ok(())
}

/// `<sheet>`, `<sheet>:<a>-<b>`, atau `<a>-<b>` (baris, sheet pertama / csv).
struct Spec {
    sheet: Option<String>,
    rows: Option<(usize, usize)>,
}

fn parse_spec(s: &str) -> Result<Spec, KitError> {
    let s = s.trim();
    if let Some((sheet, rng)) = s.rsplit_once(':') {
        let rows = crate::parse_range(rng)?;
        return Ok(Spec {
            sheet: Some(sheet.to_string()).filter(|x| !x.is_empty()),
            rows: Some(rows),
        });
    }
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Ok(Spec {
            sheet: None,
            rows: Some(crate::parse_range(s)?),
        });
    }
    Ok(Spec {
        sheet: Some(s.to_string()),
        rows: None,
    })
}

pub fn section(path: &Path, kind: Kind, spec: &str) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let spec = parse_spec(spec)?;
    if kind == Kind::Csv && spec.sheet.is_some() {
        return Err(KitError::usage(
            "csv has no sheets; use a row range like 10-20",
        ));
    }
    let mut m = json_base(kind.name(), path, bytes);
    let mut r = Report::new(Value::Null);
    let sheet = spec.sheet.as_deref();

    let Some((a, b)) = spec.rows else {
        let (t, note, _) = fill_table(path, kind, sheet)?;
        r.line(head_line(kind.name(), path, bytes, &note));
        let block = table_block(&mut r, &t, "table");
        m.insert("table".into(), block);
        r.json = Value::Object(m);
        return Ok(r);
    };

    let b = b.min(a + MAX_RANGE_ROWS - 1);
    let mut rows: Vec<(usize, Vec<V>)> = Vec::new();
    let mut seen = 0usize;
    let mut collect = |n: usize, row: Vec<V>| -> bool {
        seen = n;
        if n > b {
            return false;
        }
        if n >= a {
            rows.push((n, row));
        }
        true
    };
    let label = if kind == Kind::Csv {
        walk_csv(path, &mut collect)?;
        "csv".to_string()
    } else {
        let mut wb = open_xlsx(path)?;
        let name = resolve_sheet(&mut wb, sheet)?;
        walk_xlsx(&mut wb, &name, &mut collect)?;
        name
    };
    if rows.is_empty() {
        return Err(KitError::input(format!(
            "rows {a}-{b} out of range ({label} has {seen} rows)"
        )));
    }
    r.line(format!("{label} rows {a}-{b}: {} row(s)", rows.len()));
    for (n, row) in &rows {
        r.line(row_line_w(*n, row, 200, 800));
    }
    m.insert("range".into(), json!([a, b]));
    m.insert(
        "rows".into(),
        json!(rows
            .iter()
            .map(
                |(n, row)| json!({"row": n, "values": row.iter().map(V::show).collect::<Vec<_>>()})
            )
            .collect::<Vec<_>>()),
    );
    r.json = Value::Object(m);
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters() {
        assert_eq!(col_letter(0), "A");
        assert_eq!(col_letter(25), "Z");
        assert_eq!(col_letter(26), "AA");
        assert_eq!(col_letter(701), "ZZ");
        assert_eq!(col_letter(702), "AAA");
    }

    #[test]
    fn classify_types() {
        assert_eq!(classify("42"), V::Int(42));
        assert_eq!(classify("-7"), V::Int(-7));
        assert_eq!(classify("38,2"), V::Num(38.2));
        assert_eq!(classify("3.25"), V::Num(3.25));
        assert_eq!(classify("0812345678"), V::Text("0812345678".into()));
        assert_eq!(
            classify("1234567890123456789"),
            V::Text("1234567890123456789".into())
        );
        assert_eq!(classify("2025-01-02"), V::Date("2025-01-02".into()));
        assert_eq!(
            classify("2025-01-02T10:00:00"),
            V::Date("2025-01-02T10:00:00".into())
        );
        assert_eq!(classify("1,234.5"), V::Text("1,234.5".into()));
        assert_eq!(classify("TRUE"), V::Bool(true));
        assert_eq!(classify("  "), V::Empty);
        assert_eq!(classify("Semarang"), V::Text("Semarang".into()));
    }

    #[test]
    fn excel_serial_dates() {
        assert_eq!(serial_to_iso(45658.0), "2025-01-01");
        assert_eq!(serial_to_iso(25569.0), "1970-01-01");
        assert_eq!(serial_to_iso(45658.5), "2025-01-01 12:00");
    }

    #[test]
    fn header_heuristic() {
        let t = |s: &str| V::Text(s.into());
        assert!(looks_like_header(&[t("id"), t("nama"), t("kota")]));
        assert!(!looks_like_header(&[t("id"), V::Int(2), t("kota")]));
        assert!(!looks_like_header(&[t("a"), t("A")]));
        assert!(!looks_like_header(&[t("a"), V::Empty, V::Empty]));
    }

    #[test]
    fn table_stats_and_header() {
        let mut t = Table::default();
        let tx = |s: &str| V::Text(s.into());
        assert!(t.push(1, vec![tx("umur"), tx("kota")]));
        assert!(t.push(2, vec![V::Int(20), tx("Semarang")]));
        assert!(t.push(3, vec![V::Int(30), tx("Semarang")]));
        assert!(t.push(4, vec![V::Empty, tx("Solo")]));
        t.finish();
        assert_eq!(t.data_rows, 3);
        assert_eq!(t.header_row, 1);
        let (cols, _) = describe(&t);
        assert_eq!(cols[0].ty, "int");
        assert_eq!(cols[0].empty_pct, 33);
        assert!(cols[0].summary.contains("min 20 max 30 avg 25"));
        assert!(cols[1].summary.contains("Semarang(2)"));
    }

    #[test]
    fn single_row_is_data_not_header() {
        let mut t = Table::default();
        t.push(1, vec![V::Text("a".into()), V::Text("b".into())]);
        t.finish();
        assert!(t.header.is_none());
        assert_eq!(t.data_rows, 1);
    }

    #[test]
    fn spec_parsing() {
        let s = parse_spec("Sheet1:10-20").unwrap();
        assert_eq!(s.sheet.as_deref(), Some("Sheet1"));
        assert_eq!(s.rows, Some((10, 20)));
        let s = parse_spec("5-9").unwrap();
        assert!(s.sheet.is_none());
        assert_eq!(s.rows, Some((5, 9)));
        let s = parse_spec("Transaksi").unwrap();
        assert_eq!(s.sheet.as_deref(), Some("Transaksi"));
        assert!(s.rows.is_none());
        assert!(parse_spec("S:0-3").is_err());
    }
}
