//! docx: pohon heading, jumlah tabel/gambar/catatan kaki, font/margin/spasi dominan, field.

use crate::ooxml::{count_fields, twips_to_cm, FieldScan, Hist, Package};
use crate::xml::{Ev, Events, Tag};
use crate::{file_size, head_line, json_base, Report, Visit};
use kit_core::error::KitError;
use kit_core::text::one_line;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

pub struct Para {
    /// Level heading 1..=9, bila paragraf ini heading.
    pub level: Option<u8>,
    pub text: String,
}

struct Doc {
    title: Option<String>,
    paras: Vec<Para>,
    tables: usize,
    images: usize,
    footnotes: usize,
    endnotes: usize,
    words: usize,
    font: Option<String>,
    size_pt: Option<f64>,
    spacing: Option<String>,
    /// kiri, atas, kanan, bawah dalam cm
    margins: Option<[f64; 4]>,
    page: Option<String>,
    fields: Vec<(String, usize)>,
}

#[derive(Default, Clone)]
struct Style {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    font: Option<String>,
    size: Option<u32>,
    line: Option<Line>,
}

#[derive(Clone, PartialEq)]
struct Line {
    val: u32,
    rule: String,
}

#[derive(Default)]
struct Styles {
    map: HashMap<String, Style>,
    def: Style,
    /// Gaya paragraf bawaan (`w:default="1"`, biasanya Normal): dipakai paragraf tanpa `pStyle`.
    default_par: Option<String>,
}

impl Styles {
    /// Gaya `id` lalu leluhurnya lewat `basedOn` (maksimal 12 lompatan, anti siklus).
    fn chain<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a Style> + 'a {
        let mut cur = self.map.get(id);
        let mut hops = 0;
        std::iter::from_fn(move || {
            let s = cur?;
            hops += 1;
            cur = if hops < 12 {
                s.based_on.as_ref().and_then(|b| self.map.get(b))
            } else {
                None
            };
            Some(s)
        })
    }

    fn heading_level(&self, id: &str) -> Option<u8> {
        for s in self.chain(id) {
            if let Some(o) = s.outline {
                return Some((o + 1).min(9));
            }
            let n = s.name.to_ascii_lowercase();
            if let Some(d) = n.strip_prefix("heading ") {
                if let Ok(l) = d.trim().parse::<u8>() {
                    if (1..=9).contains(&l) {
                        return Some(l);
                    }
                }
            }
        }
        None
    }

    fn font(&self, id: Option<&str>) -> Option<String> {
        let id = id.or(self.default_par.as_deref());
        id.and_then(|i| self.chain(i).find_map(|s| s.font.clone()))
            .or_else(|| self.def.font.clone())
    }

    fn size(&self, id: Option<&str>) -> Option<u32> {
        let id = id.or(self.default_par.as_deref());
        id.and_then(|i| self.chain(i).find_map(|s| s.size))
            .or(self.def.size)
    }

    fn line(&self, id: Option<&str>) -> Option<Line> {
        let id = id.or(self.default_par.as_deref());
        id.and_then(|i| self.chain(i).find_map(|s| s.line.clone()))
            .or_else(|| self.def.line.clone())
    }
}

/// Font mayor dan minor dari tema.
fn parse_theme(bytes: &[u8]) -> Result<(Option<String>, Option<String>), KitError> {
    let (mut major, mut minor) = (None, None);
    let mut ctx = "";
    let mut ev = Events::new(bytes, "word/theme/theme1.xml");
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) if t.name == "majorFont" => ctx = "major",
            Ev::Start(t) if t.name == "minorFont" => ctx = "minor",
            Ev::Start(t) | Ev::Empty(t) if t.name == "latin" => {
                let face = t.attr("typeface").filter(|s| !s.is_empty());
                match ctx {
                    "major" if major.is_none() => major = face.map(String::from),
                    "minor" if minor.is_none() => minor = face.map(String::from),
                    _ => {}
                }
            }
            Ev::End(n) if n == "majorFont" || n == "minorFont" => ctx = "",
            _ => {}
        }
    }
    Ok((major, minor))
}

/// Font dari atribut `rFonts`; font tema ditandai `@major`/`@minor` dan diselesaikan belakangan.
fn font_of(t: &Tag) -> Option<String> {
    if let Some(f) = t.attr("ascii").or_else(|| t.attr("hAnsi")) {
        return Some(f.to_string());
    }
    let theme = t.attr("asciiTheme").or_else(|| t.attr("hAnsiTheme"))?;
    Some(if theme.starts_with("major") {
        "@major".into()
    } else {
        "@minor".into()
    })
}

fn line_of(t: &Tag) -> Option<Line> {
    let val = t.attr("line")?.parse().ok()?;
    Some(Line {
        val,
        rule: t.attr("lineRule").unwrap_or("auto").to_string(),
    })
}

fn parse_styles(bytes: &[u8]) -> Result<Styles, KitError> {
    let mut st = Styles::default();
    let mut in_defaults = false;
    let mut cur: Option<(String, Style)> = None;
    let mut ev = Events::new(bytes, "word/styles.xml");
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) if t.name == "docDefaults" => in_defaults = true,
            Ev::End(n) if n == "docDefaults" => in_defaults = false,
            Ev::Start(t) if t.name == "style" => {
                cur = t
                    .attr("styleId")
                    .map(|id| (id.to_string(), Style::default()));
                if let Some((id, _)) = &cur {
                    if t.attr("type") == Some("paragraph") && t.attr("default") == Some("1") {
                        st.default_par = Some(id.clone());
                    }
                }
            }
            Ev::End(n) if n == "style" => {
                if let Some((id, s)) = cur.take() {
                    st.map.insert(id, s);
                }
            }
            Ev::Start(t) | Ev::Empty(t) => {
                let target = match (&mut cur, in_defaults) {
                    (Some((_, s)), _) => s,
                    (None, true) => &mut st.def,
                    _ => continue,
                };
                match t.name.as_str() {
                    "name" => target.name = t.attr("val").unwrap_or("").to_string(),
                    "basedOn" => target.based_on = t.attr("val").map(String::from),
                    "outlineLvl" => target.outline = t.attr("val").and_then(|v| v.parse().ok()),
                    "rFonts" => {
                        if let Some(f) = font_of(&t) {
                            target.font = Some(f);
                        }
                    }
                    "sz" => target.size = t.attr("val").and_then(|v| v.parse().ok()),
                    "spacing" => {
                        if let Some(l) = line_of(&t) {
                            target.line = Some(l);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(st)
}

fn spacing_key(l: &Line) -> String {
    match l.rule.as_str() {
        "auto" => {
            let v = f64::from(l.val) / 240.0;
            let s = format!("{v:.2}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s.contains('.') {
                s.to_string()
            } else {
                format!("{s}.0")
            }
        }
        "exact" => format!("exact {}pt", f64::from(l.val) / 20.0),
        _ => format!("min {}pt", f64::from(l.val) / 20.0),
    }
}

fn page_name(w: u32, h: u32) -> String {
    let near = |a: u32, b: u32| a.abs_diff(b) <= 60;
    let (w, h) = (w.min(h), w.max(h));
    if near(w, 11906) && near(h, 16838) {
        "A4".into()
    } else if near(w, 12240) && near(h, 15840) {
        "Letter".into()
    } else if near(w, 8391) && near(h, 11906) {
        "A5".into()
    } else {
        format!(
            "{}x{} cm",
            twips_to_cm(f64::from(w)),
            twips_to_cm(f64::from(h))
        )
    }
}

#[derive(Default)]
struct ParaAcc {
    style: Option<String>,
    outline: Option<u8>,
    line: Option<Line>,
    text: String,
    in_table: bool,
}

/// Parser `word/document.xml` berstatus: satu kali lintas, tanpa rekursi.
struct Parser<'a> {
    styles: &'a Styles,
    major: Option<String>,
    minor: Option<String>,
    stack: Vec<ParaAcc>,
    paras: Vec<Para>,
    tbl_depth: usize,
    tables: usize,
    images: usize,
    words: usize,
    in_run: bool,
    in_rpr: bool,
    in_ppr: bool,
    in_t: bool,
    run_font: Option<String>,
    run_size: Option<u32>,
    fonts: Hist<String>,
    sizes: Hist<u32>,
    spacings: Hist<String>,
    margins: Hist<[i64; 4]>,
    pages: Hist<String>,
}

impl<'a> Parser<'a> {
    fn new(styles: &'a Styles, major: Option<String>, minor: Option<String>) -> Self {
        Self {
            styles,
            major,
            minor,
            stack: Vec::new(),
            paras: Vec::new(),
            tbl_depth: 0,
            tables: 0,
            images: 0,
            words: 0,
            in_run: false,
            in_rpr: false,
            in_ppr: false,
            in_t: false,
            run_font: None,
            run_size: None,
            fonts: Hist::default(),
            sizes: Hist::default(),
            spacings: Hist::default(),
            margins: Hist::default(),
            pages: Hist::default(),
        }
    }

    fn theme(&self, f: String) -> Option<String> {
        match f.as_str() {
            "@major" => self.major.clone(),
            "@minor" => self.minor.clone(),
            _ => Some(f),
        }
    }

    /// Pembuka elemen. `start` benar untuk `<x>`, salah untuk `<x/>`.
    fn open(&mut self, t: &Tag, start: bool) {
        match t.name.as_str() {
            "tbl" if start => {
                if self.tbl_depth == 0 {
                    self.tables += 1;
                }
                self.tbl_depth += 1;
            }
            "pic" | "imagedata" => self.images += 1,
            "p" if start => self.stack.push(ParaAcc {
                in_table: self.tbl_depth > 0,
                ..ParaAcc::default()
            }),
            "pPr" if start => self.in_ppr = true,
            "r" if start => {
                self.in_run = true;
                self.run_font = None;
                self.run_size = None;
            }
            "rPr" if start && self.in_run => self.in_rpr = true,
            "t" if start => self.in_t = true,
            "pStyle" if self.in_ppr => {
                if let Some(p) = self.stack.last_mut() {
                    p.style = t.attr("val").map(String::from);
                }
            }
            "outlineLvl" if self.in_ppr => {
                if let Some(p) = self.stack.last_mut() {
                    p.outline = t.attr("val").and_then(|v| v.parse().ok());
                }
            }
            "spacing" if self.in_ppr && !self.in_rpr => {
                if let (Some(p), Some(l)) = (self.stack.last_mut(), line_of(t)) {
                    p.line = Some(l);
                }
            }
            "rFonts" if self.in_rpr => self.run_font = font_of(t),
            "sz" if self.in_rpr => self.run_size = t.attr("val").and_then(|v| v.parse().ok()),
            "tab" | "br" | "cr" if self.in_run && !self.in_rpr => {
                if let Some(p) = self.stack.last_mut() {
                    p.text.push(' ');
                }
            }
            "pgMar" => {
                let g = |k: &str| t.attr(k).and_then(|v| v.parse::<i64>().ok());
                if let (Some(l), Some(tp), Some(r), Some(b)) =
                    (g("left"), g("top"), g("right"), g("bottom"))
                {
                    self.margins.add([l, tp, r, b], 1);
                }
            }
            "pgSz" => {
                let g = |k: &str| t.attr(k).and_then(|v| v.parse::<u32>().ok());
                if let (Some(w), Some(h)) = (g("w"), g("h")) {
                    self.pages.add(page_name(w, h), 1);
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, s: &str) {
        if !self.in_t {
            return;
        }
        let Some(style) = self.stack.last().map(|p| p.style.clone()) else {
            return;
        };
        let n = s.chars().count();
        let font = self
            .run_font
            .clone()
            .or_else(|| self.styles.font(style.as_deref()))
            .and_then(|f| self.theme(f));
        if let Some(f) = font {
            self.fonts.add(f, n);
        }
        if let Some(sz) = self.run_size.or_else(|| self.styles.size(style.as_deref())) {
            self.sizes.add(sz, n);
        }
        if let Some(p) = self.stack.last_mut() {
            p.text.push_str(s);
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "tbl" => self.tbl_depth = self.tbl_depth.saturating_sub(1),
            "pPr" => self.in_ppr = false,
            "rPr" => self.in_rpr = false,
            "r" => {
                self.in_run = false;
                self.in_rpr = false;
            }
            "t" => self.in_t = false,
            "p" => self.finish_para(),
            _ => {}
        }
    }

    fn finish_para(&mut self) {
        let Some(p) = self.stack.pop() else { return };
        let text = p.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let chars = text.chars().count();
        self.words += text.split_whitespace().count();
        let line = p
            .line
            .clone()
            .or_else(|| self.styles.line(p.style.as_deref()));
        if let Some(l) = line {
            self.spacings.add(spacing_key(&l), chars);
        }
        let level = if p.in_table {
            None
        } else {
            p.outline.map(|o| (o + 1).min(9)).or_else(|| {
                p.style
                    .as_deref()
                    .and_then(|s| self.styles.heading_level(s))
            })
        };
        self.paras.push(Para { level, text });
    }
}

/// Hitung catatan kaki/akhir (`footnote`/`endnote` bukan pemisah).
fn count_notes(bytes: &[u8], what: &str, tag: &str) -> Result<usize, KitError> {
    let mut n = 0;
    let mut ev = Events::new(bytes, what);
    while let Some(e) = ev.next_event()? {
        if let Ev::Start(t) = e {
            if t.name == tag && matches!(t.attr("type"), None | Some("normal")) {
                n += 1;
            }
        }
    }
    Ok(n)
}

fn parse_title(bytes: &[u8]) -> Result<Option<String>, KitError> {
    let mut ev = Events::new(bytes, "docProps/core.xml");
    let mut in_title = false;
    let mut title = String::new();
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) if t.name == "title" => in_title = true,
            Ev::Text(s) if in_title => title.push_str(&s),
            Ev::End(n) if n == "title" => in_title = false,
            _ => {}
        }
    }
    let t = one_line(&title, 120);
    Ok(if t.is_empty() { None } else { Some(t) })
}

fn parse(path: &Path) -> Result<Doc, KitError> {
    file_size(path)?;
    let mut pkg = Package::open(path, "docx")?;
    let body = pkg.require("word/document.xml")?;
    let styles = match pkg.read("word/styles.xml")? {
        Some(b) => parse_styles(&b)?,
        None => Styles::default(),
    };
    let (major, minor) = match pkg.read("word/theme/theme1.xml")? {
        Some(b) => parse_theme(&b)?,
        None => (None, None),
    };

    let mut parser = Parser::new(&styles, major, minor);
    let mut fields = FieldScan::default();
    let mut ev = Events::new(&body, "word/document.xml");
    while let Some(e) = ev.next_event()? {
        fields.feed(&e);
        match e {
            Ev::Start(t) => parser.open(&t, true),
            Ev::Empty(t) => parser.open(&t, false),
            Ev::Text(s) => parser.text(&s),
            Ev::End(n) => parser.close(&n),
        }
    }

    // field di header/footer (PAGE, NUMPAGES) ikut dihitung
    let extra: Vec<String> = pkg
        .names()
        .iter()
        .filter(|n| {
            (n.starts_with("word/header") || n.starts_with("word/footer")) && n.ends_with(".xml")
        })
        .cloned()
        .collect();
    for name in extra {
        if let Some(b) = pkg.read(&name)? {
            let mut ev = Events::new(&b, "word header/footer");
            while let Some(e) = ev.next_event()? {
                fields.feed(&e);
            }
        }
    }

    let footnotes = match pkg.read("word/footnotes.xml")? {
        Some(b) => count_notes(&b, "word/footnotes.xml", "footnote")?,
        None => 0,
    };
    let endnotes = match pkg.read("word/endnotes.xml")? {
        Some(b) => count_notes(&b, "word/endnotes.xml", "endnote")?,
        None => 0,
    };
    let title = match pkg.read("docProps/core.xml")? {
        Some(b) => parse_title(&b)?,
        None => None,
    };

    let margins = parser.margins.top().map(|m| {
        [
            twips_to_cm(m[0] as f64),
            twips_to_cm(m[1] as f64),
            twips_to_cm(m[2] as f64),
            twips_to_cm(m[3] as f64),
        ]
    });
    Ok(Doc {
        title,
        tables: parser.tables,
        images: parser.images,
        footnotes,
        endnotes,
        words: parser.words,
        font: parser.fonts.top().cloned(),
        size_pt: parser.sizes.top().map(|s| f64::from(*s) / 2.0),
        spacing: parser.spacings.top().cloned(),
        margins,
        page: parser.pages.top().cloned(),
        fields: count_fields(&fields.found),
        paras: parser.paras,
    })
}

/// Id bernomor tiap heading (`1`, `1.1`, `1.1.2`), `None` untuk paragraf biasa.
fn heading_ids(paras: &[Para]) -> Vec<Option<String>> {
    let mut counters = [0u32; 9];
    paras
        .iter()
        .map(|p| {
            let l = p.level? as usize;
            counters[l - 1] += 1;
            for c in counters.iter_mut().skip(l) {
                *c = 0;
            }
            Some(
                counters[..l]
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join("."),
            )
        })
        .collect()
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

pub fn summary(path: &Path) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let d = parse(path)?;
    let ids = heading_ids(&d.paras);
    let heads: Vec<(&String, u8, &str)> = d
        .paras
        .iter()
        .zip(&ids)
        .filter_map(|(p, id)| Some((id.as_ref()?, p.level?, p.text.as_str())))
        .collect();

    let mut m = json_base("docx", path, bytes);
    m.insert("title".into(), json!(d.title));
    m.insert("words".into(), json!(d.words));
    m.insert("font".into(), json!(d.font));
    m.insert("size_pt".into(), json!(d.size_pt));
    m.insert("spacing".into(), json!(d.spacing));
    m.insert(
        "margins_cm".into(),
        match d.margins {
            Some([l, t, r, b]) => json!({"left": l, "top": t, "right": r, "bottom": b}),
            None => Value::Null,
        },
    );
    m.insert("page".into(), json!(d.page));
    m.insert("tables".into(), json!(d.tables));
    m.insert("images".into(), json!(d.images));
    m.insert("footnotes".into(), json!(d.footnotes));
    m.insert("endnotes".into(), json!(d.endnotes));
    m.insert(
        "fields".into(),
        json!(d
            .fields
            .iter()
            .map(|(k, n)| json!({"code": k, "count": n}))
            .collect::<Vec<_>>()),
    );
    m.insert(
        "headings".into(),
        json!(heads
            .iter()
            .map(|(id, l, t)| json!({"id": id, "level": l, "text": one_line(t, 160)}))
            .collect::<Vec<_>>()),
    );
    let mut r = Report::new(Value::Object(m));

    r.line(head_line(
        "docx",
        path,
        bytes,
        &format!("{} words", d.words),
    ));
    let mut fmt = Vec::new();
    match (&d.font, d.size_pt) {
        (Some(f), Some(s)) => fmt.push(format!("font {f} {}pt", fmt_num(s))),
        (Some(f), None) => fmt.push(format!("font {f}")),
        (None, Some(s)) => fmt.push(format!("size {}pt", fmt_num(s))),
        _ => {}
    }
    if let Some([l, t, rr, b]) = d.margins {
        let page = d
            .page
            .as_deref()
            .map(|p| format!(" {p}"))
            .unwrap_or_default();
        fmt.push(format!("margins L{l:.1} T{t:.1} R{rr:.1} B{b:.1} cm{page}"));
    }
    if let Some(s) = &d.spacing {
        fmt.push(format!("spacing {s}"));
    }
    if !fmt.is_empty() {
        r.line(fmt.join("; "));
    }
    let mut counts = format!(
        "tables {}, images {}, footnotes {}",
        d.tables, d.images, d.footnotes
    );
    if d.endnotes > 0 {
        counts.push_str(&format!(", endnotes {}", d.endnotes));
    }
    if !d.fields.is_empty() {
        let f: Vec<String> = d
            .fields
            .iter()
            .map(|(k, n)| {
                if *n > 1 {
                    format!("{k} x{n}")
                } else {
                    k.clone()
                }
            })
            .collect();
        counts.push_str(&format!("; fields: {}", f.join(", ")));
    }
    r.line(counts);
    if let Some(t) = &d.title {
        r.line(format!("title: {t}"));
    }
    if heads.is_empty() {
        r.line("headings: none (no heading styles found)");
    } else {
        r.line(format!("headings ({}):", heads.len()));
        for (id, level, text) in &heads {
            let indent = "  ".repeat(*level as usize);
            r.line(format!("{indent}{id} {}", one_line(text, 100)));
        }
    }
    Ok(r)
}

pub fn scan(path: &Path, v: Visit) -> Result<(), KitError> {
    let d = parse(path)?;
    let ids = heading_ids(&d.paras);
    let mut cur: Option<&String> = None;
    for (i, (p, id)) in d.paras.iter().zip(&ids).enumerate() {
        if id.is_some() {
            cur = id.as_ref();
        }
        let loc = match cur {
            Some(s) => format!("para {} (sec {s})", i + 1),
            None => format!("para {}", i + 1),
        };
        if !v(&loc, &p.text) {
            break;
        }
    }
    Ok(())
}

/// Teks satu bagian: dari heading `id` sampai heading berikutnya yang setingkat atau lebih tinggi.
pub fn section(path: &Path, id: &str) -> Result<Report, KitError> {
    let bytes = file_size(path)?;
    let d = parse(path)?;
    let ids = heading_ids(&d.paras);
    let start = ids.iter().position(|x| x.as_deref() == Some(id.trim()));
    let Some(start) = start else {
        let avail: Vec<&str> = ids.iter().flatten().take(6).map(String::as_str).collect();
        return Err(KitError::input(if avail.is_empty() {
            format!("section '{id}' not found (no headings in this docx)")
        } else {
            format!("section '{id}' not found (try: {})", avail.join(", "))
        }));
    };
    let level = d.paras[start].level.unwrap_or(1);
    let mut end = d.paras.len();
    for (j, p) in d.paras.iter().enumerate().skip(start + 1) {
        if p.level.is_some_and(|l| l <= level) {
            end = j;
            break;
        }
    }
    let body: Vec<&str> = d.paras[start + 1..end]
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    let mut m = json_base("docx", path, bytes);
    m.insert("section".into(), json!(id.trim()));
    m.insert("title".into(), json!(d.paras[start].text));
    m.insert("text".into(), json!(body));
    let mut r = Report::new(Value::Object(m));
    r.line(format!(
        "§ {} {}",
        id.trim(),
        one_line(&d.paras[start].text, 120)
    ));
    for p in body {
        r.line(p);
    }
    Ok(r)
}

/// Format yang benar-benar dipakai dokumen (dominan menurut jumlah karakter), untuk `kit check`.
pub struct FormatFacts {
    pub font: Option<String>,
    pub size_pt: Option<f64>,
    /// Kelipatan spasi baris bila aturannya `auto`; `None` untuk `exact`/`atLeast`.
    pub line: Option<f64>,
    /// kiri, atas, kanan, bawah dalam cm
    pub margins_cm: Option<[f64; 4]>,
    pub page: Option<String>,
}

pub fn format_facts(path: &Path) -> Result<FormatFacts, KitError> {
    let d = parse(path)?;
    Ok(FormatFacts {
        font: d.font,
        size_pt: d.size_pt,
        line: d.spacing.as_deref().and_then(|s| s.parse::<f64>().ok()),
        margins_cm: d.margins,
        page: d.page,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    fn para(level: Option<u8>, text: &str) -> Para {
        Para {
            level,
            text: text.into(),
        }
    }

    #[test]
    fn heading_ids_number_by_level() {
        let ps = vec![
            para(Some(1), "A"),
            para(None, "body"),
            para(Some(2), "B"),
            para(Some(2), "C"),
            para(Some(1), "D"),
            para(Some(3), "E"),
        ];
        let ids = heading_ids(&ps);
        assert_eq!(ids[0].as_deref(), Some("1"));
        assert_eq!(ids[1], None);
        assert_eq!(ids[2].as_deref(), Some("1.1"));
        assert_eq!(ids[3].as_deref(), Some("1.2"));
        assert_eq!(ids[4].as_deref(), Some("2"));
        assert_eq!(ids[5].as_deref(), Some("2.0.1"));
    }

    #[test]
    fn spacing_labels() {
        let auto = |v| Line {
            val: v,
            rule: "auto".into(),
        };
        assert_eq!(spacing_key(&auto(240)), "1.0");
        assert_eq!(spacing_key(&auto(360)), "1.5");
        assert_eq!(spacing_key(&auto(276)), "1.15");
        let exact = Line {
            val: 280,
            rule: "exact".into(),
        };
        assert_eq!(spacing_key(&exact), "exact 14pt");
    }

    #[test]
    fn paragraphs_without_pstyle_use_the_default_paragraph_style() {
        let xml = br#"<w:styles xmlns:w="w"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing w:line="360" w:lineRule="auto"/></w:pPr><w:rPr><w:rFonts w:ascii="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:style><w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="x"/></w:style></w:styles>"#;
        let st = parse_styles(xml).unwrap();
        assert_eq!(st.default_par.as_deref(), Some("Normal"));
        assert_eq!(spacing_key(&st.line(None).unwrap()), "1.5");
        assert_eq!(st.size(None), Some(24));
        assert_eq!(st.font(None).as_deref(), Some("Times New Roman"));
    }

    #[test]
    fn page_names() {
        assert_eq!(page_name(11906, 16838), "A4");
        assert_eq!(page_name(16838, 11906), "A4");
        assert_eq!(page_name(12240, 15840), "Letter");
    }
}
