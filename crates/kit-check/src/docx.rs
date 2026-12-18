//! Pemeriksaan docx: satu kali lintas `word/document.xml`, lalu aturan R1..R9.

use crate::common::*;
use crate::{Facts, Finding, Options};
use kit_core::error::KitError;
use kit_make::profile::{self, PageSize, Profile};
use kit_peek::ooxml::Package;
use kit_peek::xml::{Ev, Events, Tag};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default, Clone)]
struct P {
    /// Nomor paragraf berteks (sama dengan `kit peek`); 0 bila kosong.
    n: u32,
    /// Banyak paragraf berteks sebelum ini (untuk lokasi paragraf kosong).
    before: u32,
    level: Option<u8>,
    text: String,
    drawing: bool,
    toc: bool,
    caption_style: bool,
}

#[derive(Default)]
struct Cell {
    text: String,
    vmerge_cont: bool,
    drawing: bool,
}

#[derive(Default)]
struct Tbl {
    rows: Vec<Vec<Cell>>,
    /// Banyak paragraf berteks sebelum tabel (lokasi).
    before: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Elem {
    P(usize),
    T(usize),
}

#[derive(Default)]
struct Scan {
    paras: Vec<P>,
    tbls: Vec<Tbl>,
    elems: Vec<Elem>,
    bookmarks: HashSet<String>,
    /// (target, paragraf-index) dari field REF/PAGEREF.
    refs: Vec<(String, usize)>,
    n_total: u32,
}

#[derive(Default, Clone)]
struct StyleInfo {
    name: String,
    based: Option<String>,
    outline: Option<u8>,
}

fn parse_styles(bytes: &[u8]) -> Result<HashMap<String, StyleInfo>, KitError> {
    let mut map: HashMap<String, StyleInfo> = HashMap::new();
    let mut ev = Events::new(bytes, "word/styles.xml");
    let mut cur: Option<(String, StyleInfo)> = None;
    let mut in_ppr = false;
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) | Ev::Empty(t) => match t.name.as_str() {
                "style" => {
                    if let Some(id) = t.attr("styleId") {
                        cur = Some((id.to_string(), StyleInfo::default()));
                    }
                }
                "name" => {
                    if let (Some((_, s)), Some(v)) = (cur.as_mut(), t.attr("val")) {
                        s.name = v.to_string();
                    }
                }
                "basedOn" => {
                    if let (Some((_, s)), Some(v)) = (cur.as_mut(), t.attr("val")) {
                        s.based = Some(v.to_string());
                    }
                }
                "pPr" => in_ppr = true,
                "outlineLvl" if in_ppr => {
                    if let (Some((_, s)), Some(v)) = (cur.as_mut(), t.attr("val")) {
                        s.outline = v.parse().ok();
                    }
                }
                _ => {}
            },
            Ev::End(n) => match n.as_str() {
                "pPr" => in_ppr = false,
                "style" => {
                    if let Some((id, s)) = cur.take() {
                        map.insert(id, s);
                    }
                }
                _ => {}
            },
            Ev::Text(_) => {}
        }
    }
    Ok(map)
}

fn heading_level(styles: &HashMap<String, StyleInfo>, id: &str) -> Option<u8> {
    let mut cur = Some(id.to_string());
    for _ in 0..12 {
        let c = cur?;
        let s = styles.get(&c);
        let name = s.map_or(c.as_str(), |s| s.name.as_str()).to_lowercase();
        if let Some(n) = name
            .strip_prefix("heading ")
            .or_else(|| name.strip_prefix("heading"))
            .and_then(|n| n.trim().parse::<u8>().ok())
        {
            return Some(n.clamp(1, 9));
        }
        if let Some(o) = s.and_then(|s| s.outline) {
            return Some((o + 1).min(9));
        }
        cur = s.and_then(|s| s.based.clone());
    }
    None
}

#[derive(Default)]
struct Acc {
    style: String,
    outline: Option<u8>,
    text: String,
    drawing: bool,
    instrs: Vec<String>,
    in_table: bool,
}

struct Reader<'a> {
    styles: &'a HashMap<String, StyleInfo>,
    scan: Scan,
    stack: Vec<Acc>,
    depth: usize,
    cur_row: Option<Vec<Cell>>,
    cur_cell: Option<Cell>,
    in_ppr: bool,
    in_tcpr: bool,
    in_t: bool,
    in_instr: bool,
    flds: Vec<(String, bool)>,
}

impl Reader<'_> {
    fn open(&mut self, t: &Tag, start: bool) {
        match t.name.as_str() {
            "tbl" if start => {
                self.depth += 1;
                if self.depth == 1 {
                    self.scan.tbls.push(Tbl {
                        before: self.scan.n_total,
                        ..Tbl::default()
                    });
                }
            }
            "tr" if start && self.depth == 1 => self.cur_row = Some(Vec::new()),
            "tc" if start && self.depth == 1 => self.cur_cell = Some(Cell::default()),
            "tcPr" if start => self.in_tcpr = true,
            "vMerge" if self.in_tcpr && self.depth == 1 => {
                if t.attr("val") != Some("restart") {
                    if let Some(c) = self.cur_cell.as_mut() {
                        c.vmerge_cont = true;
                    }
                }
            }
            "p" if start => self.stack.push(Acc {
                in_table: self.depth > 0,
                ..Acc::default()
            }),
            "pPr" if start => self.in_ppr = true,
            "pStyle" if self.in_ppr => {
                if let (Some(p), Some(v)) = (self.stack.last_mut(), t.attr("val")) {
                    p.style = v.to_string();
                }
            }
            "outlineLvl" if self.in_ppr => {
                if let Some(p) = self.stack.last_mut() {
                    p.outline = t.attr("val").and_then(|v| v.parse().ok());
                }
            }
            "t" if start => self.in_t = true,
            "instrText" if start => self.in_instr = true,
            "tab" | "br" | "cr" if !self.in_ppr => {
                if let Some(p) = self.stack.last_mut() {
                    p.text.push(' ');
                }
            }
            "fldChar" => match t.attr("fldCharType") {
                Some("begin") => self.flds.push((String::new(), false)),
                Some("separate") => {
                    if let Some(l) = self.flds.last_mut() {
                        l.1 = true;
                    }
                }
                Some("end") => {
                    if let Some((instr, _)) = self.flds.pop() {
                        if let Some(p) = self.stack.last_mut() {
                            p.instrs.push(instr);
                        }
                    }
                }
                _ => {}
            },
            "fldSimple" => {
                if let (Some(p), Some(i)) = (self.stack.last_mut(), t.attr("instr")) {
                    p.instrs.push(i.to_string());
                }
            }
            "drawing" | "pict" | "pic" => {
                if let Some(p) = self.stack.last_mut() {
                    p.drawing = true;
                }
            }
            "bookmarkStart" => {
                if let Some(n) = t.attr("name") {
                    self.scan.bookmarks.insert(n.to_string());
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, s: &str) {
        if self.in_instr {
            if let Some(f) = self.flds.last_mut() {
                if !f.1 {
                    f.0.push_str(s);
                }
            }
        } else if self.in_t {
            if let Some(p) = self.stack.last_mut() {
                p.text.push_str(s);
            }
        }
    }

    fn close(&mut self, name: &str) {
        match name {
            "tbl" => {
                if self.depth == 1 {
                    let idx = self.scan.tbls.len() - 1;
                    self.scan.elems.push(Elem::T(idx));
                }
                self.depth = self.depth.saturating_sub(1);
            }
            "tc" if self.depth == 1 => {
                if let (Some(c), Some(r)) = (self.cur_cell.take(), self.cur_row.as_mut()) {
                    r.push(c);
                }
            }
            "tr" if self.depth == 1 => {
                if let (Some(r), Some(t)) = (self.cur_row.take(), self.scan.tbls.last_mut()) {
                    t.rows.push(r);
                }
            }
            "tcPr" => self.in_tcpr = false,
            "pPr" => self.in_ppr = false,
            "t" => self.in_t = false,
            "instrText" => self.in_instr = false,
            "p" => self.finish_para(),
            _ => {}
        }
    }

    fn finish_para(&mut self) {
        let Some(a) = self.stack.pop() else { return };
        let text = a.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let before = self.scan.n_total;
        let n = if text.is_empty() {
            0
        } else {
            self.scan.n_total += 1;
            self.scan.n_total
        };
        if a.in_table {
            if let Some(c) = self.cur_cell.as_mut() {
                if !text.is_empty() {
                    if !c.text.is_empty() {
                        c.text.push(' ');
                    }
                    c.text.push_str(&text);
                }
                c.drawing |= a.drawing;
            }
            return;
        }
        let level = if n == 0 {
            None
        } else {
            a.outline
                .map(|o| (o + 1).min(9))
                .or_else(|| heading_level(self.styles, &a.style))
        };
        let style_name = self
            .styles
            .get(&a.style)
            .map_or(a.style.as_str(), |s| s.name.as_str())
            .to_lowercase();
        let toc = style_name.starts_with("toc")
            || style_name.contains("table of figures")
            || a.instrs.iter().any(|i| i.trim_start().starts_with("TOC"));
        let idx = self.scan.paras.len();
        let refs: Vec<String> = a.instrs.iter().filter_map(|i| ref_target(i)).collect();
        for r in refs {
            self.scan.refs.push((r, idx));
        }
        self.scan.paras.push(P {
            n,
            before,
            caption_style: style_name == "caption",
            level,
            text,
            drawing: a.drawing,
            toc,
        });
        self.scan.elems.push(Elem::P(idx));
    }
}

/// Target bookmark dari instruksi `REF name ...` atau `PAGEREF name ...`.
fn ref_target(instr: &str) -> Option<String> {
    let mut it = instr.split_whitespace();
    let kind = it.next()?.to_ascii_uppercase();
    if kind != "REF" && kind != "PAGEREF" {
        return None;
    }
    it.next().map(|s| s.trim_matches('"').to_string())
}

fn scan_docx(path: &Path) -> Result<Scan, KitError> {
    let mut pkg = Package::open(path, "docx")?;
    let body = pkg.require("word/document.xml")?;
    let styles = match pkg.read("word/styles.xml")? {
        Some(b) => parse_styles(&b)?,
        None => HashMap::new(),
    };
    let mut r = Reader {
        styles: &styles,
        scan: Scan::default(),
        stack: Vec::new(),
        depth: 0,
        cur_row: None,
        cur_cell: None,
        in_ppr: false,
        in_tcpr: false,
        in_t: false,
        in_instr: false,
        flds: Vec::new(),
    };
    let mut ev = Events::new(&body, "word/document.xml");
    while let Some(e) = ev.next_event()? {
        match e {
            Ev::Start(t) => r.open(&t, true),
            Ev::Empty(t) => r.open(&t, false),
            Ev::Text(s) => r.text(&s),
            Ev::End(n) => r.close(&n),
        }
    }
    Ok(r.scan)
}

struct Caps {
    kind_is_table: bool,
    num: String,
}

fn caption_of(p: &P, re: &Regex, table_labels: &[String]) -> Option<Caps> {
    if p.toc || p.level.is_some() {
        return None;
    }
    let c = re.captures(&p.text)?;
    let delim = c.get(3).is_some();
    if !(p.caption_style || delim) {
        return None;
    }
    let label = c[1].to_lowercase();
    Some(Caps {
        kind_is_table: table_labels.iter().any(|l| l.to_lowercase() == label),
        num: c[2].to_string(),
    })
}

pub fn check(
    path: &Path,
    name: &str,
    opts: &Options,
    facts: Option<&Facts>,
) -> Result<Vec<Finding>, KitError> {
    let _ = name;
    let scan = scan_docx(path)?;
    let explicit = match &opts.profile {
        Some(p) => Some(profile::load(p, Path::new("."))?.profile),
        None => None,
    };
    let prof = match &explicit {
        Some(p) => p.clone(),
        None => Profile::default(),
    };
    let mut out: Vec<Finding> = Vec::new();

    // Lokasi tiap paragraf: "para N (sec X)".
    let mut counters = [0u32; 9];
    let mut cur_sec: Option<String> = None;
    let mut locs: Vec<String> = Vec::new();
    for p in &scan.paras {
        if let Some(l) = p.level {
            let l = usize::from(l);
            counters[l - 1] += 1;
            for c in counters.iter_mut().skip(l) {
                *c = 0;
            }
            cur_sec = Some(
                counters[..l]
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join("."),
            );
        }
        let base = if p.n > 0 {
            format!("para {}", p.n)
        } else if p.before > 0 {
            format!("after para {}", p.before)
        } else {
            "start".to_string()
        };
        locs.push(match &cur_sec {
            Some(s) => format!("{base} (sec {s})"),
            None => base,
        });
    }
    let tbl_loc = |t: &Tbl| {
        if t.before > 0 {
            format!("after para {}", t.before)
        } else {
            "start".to_string()
        }
    };
    let push = |out: &mut Vec<Finding>, rule: &'static str, loc: String, pos: u32, msg: String| {
        out.push(Finding {
            rule,
            loc,
            msg,
            pos,
        });
    };
    let pos_of = |p: &P| if p.n > 0 { p.n } else { p.before };

    // Label keterangan: dari profil, ditambah bawaan Indonesia.
    let mut table_labels = vec![prof.captions.label_table.clone(), "Tabel".to_string()];
    let mut fig_labels = vec![prof.captions.label_figure.clone(), "Gambar".to_string()];
    table_labels.dedup();
    fig_labels.dedup();
    let alt: Vec<String> = table_labels
        .iter()
        .chain(fig_labels.iter())
        .map(|l| regex::escape(l))
        .collect();
    let cap_re = Regex::new(&format!(
        r"(?i)^\s*({})\s+(\d+(?:\.\d+)*)\s*([.:\u2013\u2014-])?",
        alt.join("|")
    ))
    .map_err(|e| KitError::internal(format!("regex: {e}")))?;
    let mention_re = Regex::new(&format!(r"(?i)\b({})\s+(\d+(?:\.\d+)*)", alt.join("|")))
        .map_err(|e| KitError::internal(format!("regex: {e}")))?;

    let caps: Vec<Option<Caps>> = scan
        .paras
        .iter()
        .map(|p| caption_of(p, &cap_re, &table_labels))
        .collect();

    // R1 (a): field REF tanpa bookmark.
    for (target, pi) in &scan.refs {
        if !scan.bookmarks.contains(target) {
            let p = &scan.paras[*pi];
            push(
                &mut out,
                "R1",
                locs[*pi].clone(),
                pos_of(p),
                format!("cross-reference to missing bookmark '{target}'"),
            );
        }
    }

    // R1 (b): sebutan "Tabel N"/"Gambar N" tanpa keterangan bernomor itu.
    let mut have_tab: HashSet<String> = HashSet::new();
    let mut have_fig: HashSet<String> = HashSet::new();
    for c in caps.iter().flatten() {
        if c.kind_is_table {
            have_tab.insert(c.num.clone());
        } else {
            have_fig.insert(c.num.clone());
        }
    }
    for (i, p) in scan.paras.iter().enumerate() {
        if p.toc || caps[i].is_some() || p.n == 0 {
            continue;
        }
        let mut said: HashSet<String> = HashSet::new();
        for m in mention_re.captures_iter(&p.text) {
            let label = m[1].to_lowercase();
            let is_tab = table_labels.iter().any(|l| l.to_lowercase() == label);
            let have = if is_tab { &have_tab } else { &have_fig };
            if !have.contains(&m[2]) && said.insert(format!("{label} {}", &m[2])) {
                push(
                    &mut out,
                    "R1",
                    locs[i].clone(),
                    p.n,
                    format!("mentions {} {} but no such caption exists", &m[1], &m[2]),
                );
            }
        }
    }

    // R2: nomor keterangan loncat atau ganda.
    for (is_table, label) in [
        (true, &prof.captions.label_table),
        (false, &prof.captions.label_figure),
    ] {
        let items: Vec<(usize, String)> = caps
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                c.as_ref()
                    .filter(|c| c.kind_is_table == is_table)
                    .map(|c| (i, c.num.clone()))
            })
            .collect();
        let nums: Vec<String> = items.iter().map(|(_, n)| n.clone()).collect();
        for (k, msg) in sequence_problems(label, &nums) {
            let i = items[k].0;
            push(&mut out, "R2", locs[i].clone(), pos_of(&scan.paras[i]), msg);
        }
    }

    // R4 dan R9 pada paragraf dan sel tabel.
    for (i, p) in scan.paras.iter().enumerate() {
        if p.n == 0 {
            continue;
        }
        if let Some(m) = placeholder(&p.text) {
            push(
                &mut out,
                "R4",
                locs[i].clone(),
                p.n,
                format!("placeholder left: {}", clip(&m, 30)),
            );
        }
        if let Some(f) = facts {
            for msg in f.check(&p.text) {
                push(&mut out, "R9", locs[i].clone(), p.n, msg);
            }
        }
    }
    for t in &scan.tbls {
        for row in &t.rows {
            for c in row {
                if let Some(m) = placeholder(&c.text) {
                    push(
                        &mut out,
                        "R4",
                        tbl_loc(t),
                        t.before,
                        format!("placeholder left in table: {}", clip(&m, 30)),
                    );
                }
                if let Some(f) = facts {
                    for msg in f.check(&c.text) {
                        push(&mut out, "R9", tbl_loc(t), t.before, msg);
                    }
                }
            }
        }
    }

    // R6: loncat level heading.
    let heads: Vec<usize> = scan
        .paras
        .iter()
        .enumerate()
        .filter(|(_, p)| p.level.is_some())
        .map(|(i, _)| i)
        .collect();
    let levels: Vec<u8> = heads.iter().filter_map(|&i| scan.paras[i].level).collect();
    for k in level_jumps(&levels) {
        let i = heads[k];
        push(
            &mut out,
            "R6",
            locs[i].clone(),
            scan.paras[i].n,
            format!(
                "heading level jumps from {} to {} at '{}'",
                levels[k - 1],
                levels[k],
                clip(&scan.paras[i].text, 40)
            ),
        );
    }

    // R7: keterangan tanpa objek, objek tanpa keterangan. Sebelum heading pertama dianggap sampul.
    let first_heading_pos = scan
        .elems
        .iter()
        .position(|e| matches!(e, Elem::P(i) if scan.paras[*i].level.is_some()))
        .unwrap_or(0);
    let neighbor = |pos: usize, dir: isize| -> Option<Elem> {
        let mut j = pos as isize + dir;
        while j >= 0 && (j as usize) < scan.elems.len() {
            let e = scan.elems[j as usize];
            match e {
                Elem::P(i) if scan.paras[i].text.is_empty() && !scan.paras[i].drawing => {
                    j += dir;
                }
                _ => return Some(e),
            }
        }
        None
    };
    for (pos, e) in scan.elems.iter().enumerate() {
        match *e {
            Elem::P(i) => {
                let p = &scan.paras[i];
                if let Some(c) = &caps[i] {
                    let nb = [neighbor(pos, -1), neighbor(pos, 1)];
                    let ok = nb.iter().flatten().any(|n| match n {
                        Elem::T(_) => c.kind_is_table,
                        Elem::P(k) => !c.kind_is_table && scan.paras[*k].drawing,
                    });
                    if !ok {
                        let what = if c.kind_is_table { "table" } else { "figure" };
                        push(
                            &mut out,
                            "R7",
                            locs[i].clone(),
                            pos_of(p),
                            format!("caption '{}' has no {what} next to it", clip(&p.text, 40)),
                        );
                    }
                } else if p.drawing && pos > first_heading_pos {
                    let nb = [neighbor(pos, -1), neighbor(pos, 1)];
                    let ok = nb.iter().flatten().any(|n| match n {
                        Elem::P(k) => matches!(&caps[*k], Some(c) if !c.kind_is_table),
                        Elem::T(_) => false,
                    });
                    if !ok {
                        push(
                            &mut out,
                            "R7",
                            locs[i].clone(),
                            pos_of(p),
                            "figure has no caption (Gambar N)".into(),
                        );
                    }
                }
            }
            Elem::T(ti) => {
                if pos <= first_heading_pos {
                    continue;
                }
                let t = &scan.tbls[ti];
                let nb = [neighbor(pos, -1), neighbor(pos, 1)];
                let ok = nb.iter().flatten().any(|n| match n {
                    Elem::P(k) => matches!(&caps[*k], Some(c) if c.kind_is_table),
                    Elem::T(_) => false,
                });
                if !ok {
                    push(
                        &mut out,
                        "R7",
                        tbl_loc(t),
                        t.before,
                        format!("table {} has no caption (Tabel N)", ti + 1),
                    );
                }
                // R8: sel kosong (sel gabungan vertikal dan sel bergambar dikecualikan).
                for (r, row) in t.rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        if cell.text.is_empty() && !cell.vmerge_cont && !cell.drawing {
                            push(
                                &mut out,
                                "R8",
                                tbl_loc(t),
                                t.before,
                                format!("table {} row {} column {} is empty", ti + 1, r + 1, c + 1),
                            );
                        }
                    }
                }
            }
        }
    }

    cites(&scan, &locs, &mut out);

    if let Some(p) = &explicit {
        format_rules(path, p, &mut out)?;
    }
    Ok(out)
}

// -------------------------------------------------------------------- R3

fn cites(scan: &Scan, locs: &[String], out: &mut Vec<Finding>) {
    let ref_head = Regex::new(
        r"(?i)^\s*(?:\d+(?:\.\d+)*[.)]?\s+)?(daftar\s+pustaka|daftar\s+referensi|referensi|pustaka|bibliography|references)\s*$",
    )
    .expect("regex");
    let year_re = Regex::new(r"\((\d{4}[a-z]?|t\.t\.|n\.d\.)\)").expect("regex");
    let cite_re = Regex::new(r"\(([^()]{3,240})\)").expect("regex");
    let part_re = Regex::new(
        r"^\s*(?P<a>[A-Z\u00C0-\u00DD][^;,()]*?),\s*(?P<y>\d{4}[a-z]?|t\.t\.)(?:\s*,\s*[^;]+)?\s*$",
    )
    .expect("regex");
    let key_of = |author: &str| -> String {
        let a = author.trim().to_lowercase();
        let cut = [" dan ", " & ", " dkk", " et al", " and "]
            .iter()
            .filter_map(|m| a.find(m))
            .min()
            .unwrap_or(a.len());
        a[..cut].trim().trim_end_matches('.').to_string()
    };

    let Some(head_i) = scan
        .paras
        .iter()
        .position(|p| p.level.is_some() && ref_head.is_match(&p.text))
    else {
        // Tanpa daftar pustaka: laporkan satu kali bila ada sitasi gaya (Nama, 2021).
        let mut n = 0usize;
        let mut first: Option<usize> = None;
        for (i, p) in scan.paras.iter().enumerate() {
            if p.toc {
                continue;
            }
            for m in cite_re.captures_iter(&p.text) {
                if m[1].split(';').all(|s| part_re.is_match(s)) {
                    n += 1;
                    first.get_or_insert(i);
                }
            }
        }
        if let Some(i) = first {
            out.push(Finding {
                rule: "R3",
                loc: locs[i].clone(),
                msg: format!(
                    "{n} in-text citation(s) but no reference list heading (Daftar Pustaka)"
                ),
                pos: scan.paras[i].n,
            });
        }
        return;
    };
    let head_level = scan.paras[head_i].level.unwrap_or(1);
    let mut end = scan.paras.len();
    for (i, p) in scan.paras.iter().enumerate().skip(head_i + 1) {
        if matches!(p.level, Some(l) if l <= head_level) {
            end = i;
            break;
        }
    }
    // Entri: (kunci penulis, tahun, indeks paragraf)
    let mut entries: Vec<(String, String, usize)> = Vec::new();
    let mut unparsed: Vec<usize> = Vec::new();
    for (i, p) in scan.paras.iter().enumerate().take(end).skip(head_i + 1) {
        if p.n == 0 || p.level.is_some() {
            continue;
        }
        match year_re.find(&p.text) {
            Some(m) => {
                let year = p.text[m.start() + 1..m.end() - 1].to_string();
                let lead = &p.text[..m.start()];
                let author = lead.split(',').next().unwrap_or(lead);
                entries.push((key_of(author.trim_end_matches('.')), year, i));
            }
            None => unparsed.push(i),
        }
    }
    if entries.is_empty() {
        return; // bukan gaya APA; tidak ada yang bisa dicocokkan
    }
    for i in unparsed {
        out.push(Finding {
            rule: "R3",
            loc: locs[i].clone(),
            msg: format!(
                "reference entry has no (year): {}",
                clip(&scan.paras[i].text, 40)
            ),
            pos: scan.paras[i].n,
        });
    }
    let mut cited = vec![false; entries.len()];
    for (i, p) in scan.paras.iter().enumerate() {
        if p.toc || (i > head_i && i < end) {
            continue;
        }
        for m in cite_re.captures_iter(&p.text) {
            let parts: Vec<&str> = m[1].split(';').collect();
            if !parts.iter().all(|s| part_re.is_match(s)) {
                continue;
            }
            for part in parts {
                let Some(c) = part_re.captures(part) else {
                    continue;
                };
                let key = key_of(&c["a"]);
                let year = c["y"].to_string();
                let base_year = year
                    .trim_end_matches(|ch: char| ch.is_ascii_lowercase())
                    .to_string();
                let mut found = false;
                for (k, (ek, ey, _)) in entries.iter().enumerate() {
                    let ey_base = ey.trim_end_matches(|ch: char| ch.is_ascii_lowercase());
                    if *ek == key && (*ey == year || (ey_base == base_year && year == base_year)) {
                        cited[k] = true;
                        found = true;
                    }
                }
                if !found {
                    out.push(Finding {
                        rule: "R3",
                        loc: locs[i].clone(),
                        msg: format!(
                            "citation ({}, {}) has no entry in the reference list",
                            c["a"].trim(),
                            year
                        ),
                        pos: p.n,
                    });
                }
            }
        }
    }
    for (k, (key, year, i)) in entries.iter().enumerate() {
        if !cited[k] {
            out.push(Finding {
                rule: "R3",
                loc: locs[*i].clone(),
                msg: format!("reference entry '{key} ({year})' is never cited"),
                pos: scan.paras[*i].n,
            });
        }
    }
}

// -------------------------------------------------------------------- R5

fn format_rules(path: &Path, p: &Profile, out: &mut Vec<Finding>) -> Result<(), KitError> {
    let f = kit_peek::docx::format_facts(path)?;
    let mut push = |msg: String| {
        out.push(Finding {
            rule: "R5",
            loc: "format".into(),
            msg,
            pos: 0,
        })
    };
    if let Some(font) = &f.font {
        if !font.eq_ignore_ascii_case(&p.font.body) {
            push(format!(
                "body font is {font}, profile wants {}",
                p.font.body
            ));
        }
    }
    if let Some(sz) = f.size_pt {
        if (sz - p.font.size).abs() > 0.26 {
            push(format!(
                "body size is {sz} pt, profile wants {} pt",
                p.font.size
            ));
        }
    }
    if let Some(l) = f.line {
        if (l - p.para.spacing).abs() > 0.06 {
            push(format!(
                "line spacing is {l}, profile wants {}",
                p.para.spacing
            ));
        }
    }
    if let Some([l, t, r, b]) = f.margins_cm {
        let m = p.page.margin_cm;
        for (name, have, want) in [
            ("left", l, m.left),
            ("top", t, m.top),
            ("right", r, m.right),
            ("bottom", b, m.bottom),
        ] {
            if (have - want).abs() > 0.16 {
                push(format!(
                    "{name} margin is {have} cm, profile wants {want} cm"
                ));
            }
        }
    }
    if let Some(page) = &f.page {
        let want = match p.page.size {
            PageSize::A4 => Some("A4"),
            PageSize::A5 => Some("A5"),
            PageSize::Letter => Some("Letter"),
            PageSize::Legal => None,
        };
        if let Some(w) = want {
            if !page.eq_ignore_ascii_case(w) {
                push(format!("page size is {page}, profile wants {w}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    const STYLES: &str = r#"<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/></w:style><w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/></w:style><w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="caption"/></w:style></w:styles>"#;

    fn mk(name: &str, body: &str, margin_twips: u32) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("kit-check-{}-{name}.docx", std::process::id()));
        let doc = format!(
            r#"<?xml version="1.0"?><w:document xmlns:w="w" xmlns:wp="wp"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="{m}" w:right="{m}" w:bottom="{m}" w:left="{m}"/></w:sectPr></w:body></w:document>"#,
            m = margin_twips
        );
        let f = fs::File::create(&path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = SimpleFileOptions::default();
        z.start_file("word/document.xml", o).unwrap();
        z.write_all(doc.as_bytes()).unwrap();
        z.start_file("word/styles.xml", o).unwrap();
        z.write_all(STYLES.as_bytes()).unwrap();
        z.finish().unwrap();
        path
    }

    fn p(style: &str, text: &str) -> String {
        let st = if style.is_empty() {
            String::new()
        } else {
            format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>")
        };
        format!("<w:p>{st}<w:r><w:t>{text}</w:t></w:r></w:p>")
    }

    fn draw() -> String {
        "<w:p><w:r><w:drawing><wp:inline/></w:drawing></w:r></w:p>".into()
    }

    fn tbl(rows: &[&[&str]]) -> String {
        let mut s = String::from("<w:tbl>");
        for r in rows {
            s.push_str("<w:tr>");
            for c in *r {
                if c.is_empty() {
                    s.push_str("<w:tc><w:p/></w:tc>");
                } else {
                    s.push_str(&format!("<w:tc>{}</w:tc>", p("", c)));
                }
            }
            s.push_str("</w:tr>");
        }
        s.push_str("</w:tbl>");
        s
    }

    fn run(name: &str, body: &str) -> Vec<Finding> {
        run_with(name, body, 1134, &Options::default())
    }

    fn run_with(name: &str, body: &str, margin: u32, opts: &Options) -> Vec<Finding> {
        let path = mk(name, body, margin);
        let mut f = check(&path, name, opts, None).unwrap();
        let _ = fs::remove_file(&path);
        f.sort_by(|a, b| (a.pos, a.rule).cmp(&(b.pos, b.rule)));
        f
    }

    fn rules(f: &[Finding]) -> Vec<&str> {
        f.iter().map(|x| x.rule).collect()
    }

    #[test]
    fn clean_document_has_no_findings() {
        let body = [
            p("Heading1", "Pendahuluan"),
            p("", "Lihat Tabel 1 dan Gambar 1."),
            p("Caption", "Tabel 1. Hasil"),
            tbl(&[&["A", "B"], &["1", "2"]]),
            draw(),
            p("Caption", "Gambar 1. Peta"),
            p("Heading2", "Rinci"),
        ]
        .concat();
        let f = run("clean", &body);
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn r1_missing_bookmark_and_unknown_mention() {
        let body = [
            p("Heading1", "Bab"),
            "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> REF _Ref999 \\h </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>Tabel 1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>".to_string(),
            p("", "Seperti pada Tabel 7 dijelaskan."),
        ]
        .concat();
        let f = run("r1", &body);
        let r1: Vec<&Finding> = f.iter().filter(|x| x.rule == "R1").collect();
        assert_eq!(r1.len(), 3, "{f:?}");
        assert!(r1
            .iter()
            .any(|x| x.msg.contains("missing bookmark '_Ref999'")));
        assert!(r1.iter().any(|x| x.msg.contains("Tabel 7")));
        assert!(r1.iter().any(|x| x.msg.contains("Tabel 1")));
        assert!(r1.iter().any(|x| x.loc.contains("sec 1")), "{r1:?}");
    }

    #[test]
    fn r2_gaps_and_duplicates() {
        let body = [
            p("Heading1", "Bab"),
            p("Caption", "Tabel 1. A"),
            tbl(&[&["x"], &["1"]]),
            p("Caption", "Tabel 3. B"),
            tbl(&[&["x"], &["1"]]),
            draw(),
            p("Caption", "Gambar 1. C"),
            draw(),
            p("Caption", "Gambar 1. D"),
        ]
        .concat();
        let f = run("r2", &body);
        let r2: Vec<&Finding> = f.iter().filter(|x| x.rule == "R2").collect();
        assert_eq!(r2.len(), 2, "{f:?}");
        assert!(r2[0].msg.contains("expected Tabel 2"));
        assert!(r2[1].msg.contains("more than once"));
    }

    #[test]
    fn r4_r6_r8_and_r7_objects() {
        let body = [
            p("Heading1", "Bab"),
            p("", "Isi TODO nanti"),
            p("Heading3", "Loncat"),
            tbl(&[&["A", "B"], &["1", ""]]),
            draw(),
            p("Caption", "Gambar 9. Tanpa gambar di dekatnya"),
        ]
        .concat();
        let f = run("misc", &body);
        let mut rs = rules(&f);
        rs.sort();
        assert!(
            rs.contains(&"R4") && rs.contains(&"R6") && rs.contains(&"R8"),
            "{f:?}"
        );
        // hanya tabel yang tanpa keterangan; gambar + "Gambar 9" berpasangan (nomornya salah, itu R2)
        assert_eq!(f.iter().filter(|x| x.rule == "R7").count(), 1, "{f:?}");
        assert!(
            f.iter()
                .any(|x| x.rule == "R2" && x.msg.contains("expected Gambar 1")),
            "{f:?}"
        );
        let r6 = f.iter().find(|x| x.rule == "R6").unwrap();
        assert!(r6.msg.contains("from 1 to 3"), "{}", r6.msg);
    }

    #[test]
    fn r7_orphan_captions_and_uncaptioned_figure() {
        let body = [
            p("Heading1", "Bab"),
            p("Caption", "Tabel 1. Tidak ada tabelnya"),
            p("", "Teks biasa."),
            draw(),
            p("", "Teks lagi tanpa keterangan."),
            p("Caption", "Gambar 1. Tidak ada gambarnya"),
        ]
        .concat();
        let f = run("r7b", &body);
        let r7: Vec<&Finding> = f.iter().filter(|x| x.rule == "R7").collect();
        assert_eq!(r7.len(), 3, "{f:?}");
        assert!(r7.iter().any(|x| x.msg.contains("has no table next to it")));
        assert!(r7
            .iter()
            .any(|x| x.msg.contains("has no figure next to it")));
        assert!(r7.iter().any(|x| x.msg.contains("figure has no caption")));
    }

    #[test]
    fn front_matter_before_first_heading_is_exempt() {
        let body = [
            tbl(&[&["Nama", ":", "X"]]),
            draw(),
            p("Heading1", "Bab"),
            p("", "Isi."),
        ]
        .concat();
        assert!(run("cover", &body).is_empty());
    }

    #[test]
    fn r3_citations_and_reference_list() {
        let body = [
            p("Heading1", "Pendahuluan"),
            p(
                "",
                "Menurut (Handayani dan Sarwono, 2021, hal. 4) dan (Budi, 2020; Cici, 2019).",
            ),
            p("Heading1", "Daftar Pustaka"),
            p(
                "",
                "Handayani, S., dan Sarwono, J. (2021). Manajemen. Penerbit.",
            ),
            p("", "Budi, A. (2020). Judul. Penerbit."),
            p("", "Zaki, Q. (2018). Tidak dikutip. Penerbit."),
        ]
        .concat();
        let f = run("r3", &body);
        let r3: Vec<&Finding> = f.iter().filter(|x| x.rule == "R3").collect();
        assert_eq!(r3.len(), 2, "{f:?}");
        assert!(r3
            .iter()
            .any(|x| x.msg.contains("(Cici, 2019) has no entry")));
        assert!(r3
            .iter()
            .any(|x| x.msg.contains("zaki (2018)") && x.msg.contains("never cited")));
    }

    #[test]
    fn r3_citations_without_reference_heading() {
        let body = [p("Heading1", "Bab"), p("", "Seperti (Budi, 2020) katakan.")].concat();
        let f = run("r3b", &body);
        assert_eq!(rules(&f), ["R3"], "{f:?}");
        assert!(f[0].msg.contains("no reference list heading"));
    }

    #[test]
    fn r5_compares_against_explicit_profile() {
        let body = [p("Heading1", "Bab"), p("", "Isi.")].concat();
        // margin 2 cm (1134 twips) vs profil bawaan 4/3/3/3 cm
        let opts = Options {
            profile: Some("umum".into()),
            ..Options::default()
        };
        let f = run_with("r5", &body, 1134, &opts);
        let r5: Vec<&Finding> = f.iter().filter(|x| x.rule == "R5").collect();
        assert_eq!(r5.len(), 4, "{f:?}");
        assert!(r5
            .iter()
            .any(|x| x.msg.contains("left margin is 2 cm, profile wants 4 cm")));
        // tanpa --profile, R5 tidak berjalan
        assert!(run_with("r5b", &body, 1134, &Options::default())
            .iter()
            .all(|x| x.rule != "R5"));
    }

    #[test]
    fn unsupported_and_broken_inputs_are_errors() {
        let e = crate::check(Path::new("x.txt"), &Options::default())
            .err()
            .unwrap();
        assert_eq!(e.code, 2);
        let path = std::env::temp_dir().join(format!("kit-check-{}-bad.docx", std::process::id()));
        fs::write(&path, b"not a zip").unwrap();
        let e = crate::check(&path, &Options::default()).err().unwrap();
        assert_eq!(e.code, 2);
        let _ = fs::remove_file(&path);
    }
}
