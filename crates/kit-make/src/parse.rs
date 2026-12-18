//! Markdown (dialek kit, DESIGN.md bagian 5) -> model dokumen.

use crate::model::*;
use crate::profile::Align;
use kit_core::error::KitError;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag};
use regex::Regex;
use serde::Deserialize;
use std::ops::Range;
use std::sync::OnceLock;

/// Batas ukuran sumber Markdown.
pub const MAX_SRC: usize = 8 << 20;

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawFront {
    title: Option<String>,
    author: Option<String>,
    course: Option<String>,
    date: Option<String>,
    profile: Option<String>,
    sumber: Option<String>,
    cover: Option<toml::Table>,
}

/// Pisahkan front-matter TOML (`+++ ... +++`) dari isi. Mengembalikan (front, isi, jumlah baris front).
pub fn split_front(src: &str) -> Result<(Front, &str, u32), KitError> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let Some(rest) = src
        .strip_prefix("+++\r\n")
        .or_else(|| src.strip_prefix("+++\n"))
    else {
        return Ok((Front::default(), src, 0));
    };
    let mut off = 0usize;
    let mut found = None;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "+++" {
            found = Some((off, off + line.len()));
            break;
        }
        off += line.len();
    }
    let Some((end, after)) = found else {
        return Err(KitError::input(
            "front matter starts with +++ but is never closed",
        ));
    };
    let toml_text = &rest[..end];
    let nlines = u32::try_from(toml_text.matches('\n').count() + 2).unwrap_or(u32::MAX);
    let raw: RawFront = toml::from_str(toml_text).map_err(|e| {
        let line = e.span().map_or(1, |s| {
            toml_text[..s.start.min(toml_text.len())]
                .matches('\n')
                .count()
                + 2
        });
        KitError::input(format!("front matter line {line}: {}", e.message()))
    })?;
    let mut cover = Vec::new();
    if let Some(t) = raw.cover {
        for (k, v) in t {
            let s = match v {
                toml::Value::String(s) => s,
                toml::Value::Integer(i) => i.to_string(),
                toml::Value::Float(f) => f.to_string(),
                _ => {
                    return Err(KitError::input(format!(
                        "front matter: cover.{k} must be a string"
                    )))
                }
            };
            cover.push((k, s));
        }
    }
    let front = Front {
        title: raw.title.unwrap_or_default(),
        author: raw.author.unwrap_or_default(),
        course: raw.course.unwrap_or_default(),
        date: raw.date.unwrap_or_default(),
        profile: raw.profile,
        sumber: raw.sumber,
        cover,
    };
    Ok((front, &rest[after..], nlines))
}

pub struct Parsed {
    pub doc: Doc,
    pub diags: Vec<Diag>,
}

pub fn parse(src: &str) -> Result<Parsed, KitError> {
    if src.len() > MAX_SRC {
        return Err(KitError::input(format!(
            "source too large: {} bytes (max {MAX_SRC})",
            src.len()
        )));
    }
    let (front, body, fm_lines) = split_front(src)?;
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    let evs: Vec<(Event, Range<usize>)> = Parser::new_ext(body, opts).into_offset_iter().collect();
    let mut line_starts = vec![0usize];
    for (i, b) in body.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    let mut p = P {
        evs,
        pos: 0,
        line_starts,
        base: fm_lines,
        diags: Vec::new(),
    };
    let blocks = p.blocks();
    Ok(Parsed {
        doc: Doc {
            front,
            blocks,
            body_start_line: fm_lines + 1,
        },
        diags: p.diags,
    })
}

struct P<'a> {
    evs: Vec<(Event<'a>, Range<usize>)>,
    pos: usize,
    line_starts: Vec<usize>,
    base: u32,
    diags: Vec<Diag>,
}

fn re_attr_tail() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s*\{([^{}]*)\}\s*$").expect("regex"))
}

fn re_text_marks() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\[(@[^\[\]]+)\]|(^|[^\w@])@((?:tab|fig|sec):[A-Za-z0-9_-]+)").expect("regex")
    })
}

fn re_cite_item() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^@([A-Za-z0-9_][A-Za-z0-9_:.\-]*)(?:\s*,\s*(.+))?$").expect("regex")
    })
}

impl<'a> P<'a> {
    fn line_at(&self, off: usize) -> u32 {
        let idx = match self.line_starts.binary_search(&off) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        self.base + u32::try_from(idx).unwrap_or(u32::MAX) + 1
    }

    fn cur_line(&self) -> u32 {
        self.evs
            .get(self.pos)
            .map_or(self.base + 1, |(_, r)| self.line_at(r.start))
    }

    fn peek(&self) -> Option<&Event<'a>> {
        self.evs.get(self.pos).map(|(e, _)| e)
    }

    fn bump(&mut self) -> Option<Event<'a>> {
        let e = self.evs.get(self.pos).map(|(e, _)| e.clone());
        self.pos += 1;
        e
    }

    /// Lewati sampai (dan termasuk) `End` yang sepadan dengan `Start` yang baru dibuka.
    fn skip_to_end(&mut self) {
        let mut depth = 1usize;
        while let Some(e) = self.bump() {
            match e {
                Event::Start(_) => depth += 1,
                Event::End(_) => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    fn is_inline_start(e: &Event) -> bool {
        match e {
            Event::Text(_)
            | Event::Code(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::InlineMath(_) => true,
            Event::Start(t) => matches!(
                t,
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            ),
            _ => false,
        }
    }

    /// Blok-blok sampai `End` (tidak dikonsumsi) atau akhir masukan.
    fn blocks(&mut self) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        loop {
            let line = self.cur_line();
            let Some(ev) = self.peek().cloned() else {
                break;
            };
            match ev {
                Event::End(_) => break,
                ref e if Self::is_inline_start(e) => {
                    let inl = self.inlines();
                    self.push_para(&mut out, inl, line);
                }
                Event::Rule => {
                    self.pos += 1;
                    out.push(Node {
                        line,
                        block: Block::Rule,
                    });
                }
                Event::Start(tag) => {
                    self.pos += 1;
                    match tag {
                        Tag::Paragraph => {
                            let inl = self.inlines();
                            self.expect_end();
                            self.push_para(&mut out, inl, line);
                        }
                        Tag::Heading {
                            level,
                            id,
                            classes,
                            attrs: _,
                        } => {
                            let inl = self.inlines();
                            self.expect_end();
                            let lv = heading_level(level);
                            let mut lvl = lv;
                            if lv > 4 {
                                lvl = 4;
                                self.diags.push(Diag::soft(
                                    "M2",
                                    line,
                                    format!("heading level {lv} is rendered as level 4"),
                                ));
                            }
                            let numbered = !classes
                                .iter()
                                .any(|c| matches!(&**c, "unnumbered" | "unnumbered-heading"));
                            out.push(Node {
                                line,
                                block: Block::Heading(Heading {
                                    level: lvl,
                                    text: self.finish(inl, line),
                                    id: id.map(|s| s.to_string()),
                                    numbered,
                                    number: String::new(),
                                    bookmark: None,
                                }),
                            });
                        }
                        Tag::BlockQuote(_) => {
                            let inner = self.blocks();
                            self.expect_end();
                            out.push(Node {
                                line,
                                block: Block::Quote(inner),
                            });
                        }
                        Tag::CodeBlock(kind) => {
                            let lang = match kind {
                                CodeBlockKind::Fenced(info) => info
                                    .split_whitespace()
                                    .next()
                                    .unwrap_or_default()
                                    .to_string(),
                                CodeBlockKind::Indented => String::new(),
                            };
                            let mut text = String::new();
                            while let Some(Event::Text(t)) = self.peek().cloned() {
                                text.push_str(&t);
                                self.pos += 1;
                            }
                            self.expect_end();
                            out.push(Node {
                                line,
                                block: Block::Code { lang, text },
                            });
                        }
                        Tag::List(start) => {
                            let mut items = Vec::new();
                            while matches!(self.peek(), Some(Event::Start(Tag::Item))) {
                                self.pos += 1;
                                items.push(self.blocks());
                                self.expect_end();
                            }
                            self.expect_end();
                            out.push(Node {
                                line,
                                block: Block::List {
                                    ordered: start.is_some(),
                                    start: start.unwrap_or(1),
                                    items,
                                },
                            });
                        }
                        Tag::Table(aligns) => {
                            let t = self.table(&aligns, line);
                            out.push(Node {
                                line,
                                block: Block::Table(t),
                            });
                        }
                        Tag::HtmlBlock => {
                            let mut html = String::new();
                            while let Some(Event::Html(h)) = self.peek().cloned() {
                                html.push_str(&h);
                                self.pos += 1;
                            }
                            self.expect_end();
                            if let Some(b) = html_directive(&html) {
                                out.push(Node { line, block: b });
                            }
                        }
                        _ => {
                            // Tag blok yang tidak didukung (definisi, metadata): lewati isinya.
                            self.skip_to_end();
                        }
                    }
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
        out
    }

    fn expect_end(&mut self) {
        if matches!(self.peek(), Some(Event::End(_))) {
            self.pos += 1;
        }
    }

    /// Deretan inline sampai `End` atau awal blok. Teks bersebelahan digabung.
    fn inlines(&mut self) -> Vec<Inline> {
        let mut out: Vec<Inline> = Vec::new();
        while let Some(ev) = self.peek().cloned() {
            if !Self::is_inline_start(&ev) {
                break;
            }
            self.pos += 1;
            match ev {
                Event::Text(t) => push_text(&mut out, &t),
                Event::Code(c) => out.push(Inline::Code(c.to_string())),
                Event::SoftBreak => push_text(&mut out, " "),
                Event::HardBreak => out.push(Inline::Break),
                Event::InlineHtml(_) | Event::FootnoteReference(_) | Event::InlineMath(_) => {}
                Event::Start(Tag::Emphasis) => {
                    let v = self.inlines();
                    self.expect_end();
                    out.push(Inline::Italic(v));
                }
                Event::Start(Tag::Strong) => {
                    let v = self.inlines();
                    self.expect_end();
                    out.push(Inline::Bold(v));
                }
                Event::Start(Tag::Strikethrough) => {
                    let v = self.inlines();
                    self.expect_end();
                    out.push(Inline::Strike(v));
                }
                Event::Start(Tag::Link { dest_url, .. }) => {
                    let v = self.inlines();
                    self.expect_end();
                    out.push(Inline::Link {
                        url: dest_url.to_string(),
                        text: v,
                    });
                }
                Event::Start(Tag::Image { dest_url, .. }) => {
                    let v = self.inlines();
                    self.expect_end();
                    out.push(Inline::Image {
                        url: dest_url.to_string(),
                        alt: v,
                    });
                }
                _ => {}
            }
        }
        out
    }

    /// Terapkan pemindaian rujukan/sitasi ke semua `Text` (rekursif).
    fn finish(&mut self, inl: Vec<Inline>, line: u32) -> Vec<Inline> {
        let mut out = Vec::new();
        for i in inl {
            match i {
                Inline::Text(t) => self.split_text(&t, line, &mut out),
                Inline::Bold(v) => out.push(Inline::Bold(self.finish(v, line))),
                Inline::Italic(v) => out.push(Inline::Italic(self.finish(v, line))),
                Inline::Strike(v) => out.push(Inline::Strike(self.finish(v, line))),
                Inline::Link { url, text } => out.push(Inline::Link {
                    url,
                    text: self.finish(text, line),
                }),
                Inline::Image { url, alt } => out.push(Inline::Image {
                    url,
                    alt: self.finish(alt, line),
                }),
                other => out.push(other),
            }
        }
        out
    }

    fn split_text(&mut self, t: &str, line: u32, out: &mut Vec<Inline>) {
        let mut last = 0usize;
        for c in re_text_marks().captures_iter(t) {
            let whole = c.get(0).expect("match");
            if let Some(cite) = c.get(1) {
                let mut items = Vec::new();
                let mut ok = true;
                for part in cite.as_str().split(';') {
                    match re_cite_item().captures(part.trim()) {
                        Some(m) => items.push(CiteItem {
                            key: m[1].to_string(),
                            loc: m.get(2).map(|x| x.as_str().trim().to_string()),
                        }),
                        None => ok = false,
                    }
                }
                if !ok || items.is_empty() {
                    self.diags.push(Diag::fatal(
                        "M2",
                        line,
                        format!("bad citation syntax: [{}]", cite.as_str()),
                    ));
                    continue;
                }
                push_str(out, &t[last..whole.start()]);
                out.push(Inline::Cite { items, line });
                last = whole.end();
            } else if let (Some(pre), Some(r)) = (c.get(2), c.get(3)) {
                push_str(out, &t[last..pre.end()]);
                let (k, id) = r.as_str().split_once(':').expect("kind:id");
                let kind = match k {
                    "tab" => RefKind::Tab,
                    "fig" => RefKind::Fig,
                    _ => RefKind::Sec,
                };
                out.push(Inline::Ref {
                    kind,
                    id: id.to_string(),
                    line,
                });
                last = whole.end();
            }
        }
        push_str(out, &t[last..]);
    }

    fn push_para(&mut self, out: &mut Vec<Node>, inl: Vec<Inline>, line: u32) {
        // Gambar mandiri: `![Judul](path){#fig:id width=80%}`
        if let Some(Inline::Image { url, alt }) = inl.first() {
            let rest = &inl[1..];
            let tail = match rest {
                [] => Some(String::new()),
                [Inline::Text(t)] if t.trim_start().starts_with('{') => Some(t.trim().to_string()),
                _ => None,
            };
            if let Some(tail) = tail {
                let alt_inl = self.finish(alt.clone(), line);
                let fig = self.figure(url, alt_inl, &tail, line);
                out.push(Node {
                    line,
                    block: Block::Figure(fig),
                });
                return;
            }
        }
        if inl.iter().any(|i| matches!(i, Inline::Image { .. })) {
            self.diags.push(Diag::fatal(
                "M2",
                line,
                "image must be alone in its paragraph: ![Title](path){#fig:id}",
            ));
        }
        // Judul tabel yang jatuh sebagai paragraf: ": Judul {#tab:id}"
        if let Some(Inline::Text(first)) = inl.first() {
            if let Some(stripped) = first.strip_prefix(": ") {
                if let Some(Node {
                    block: Block::Table(t),
                    ..
                }) = out.last_mut()
                {
                    if t.caption.is_none() {
                        let mut v = inl.clone();
                        v[0] = Inline::Text(stripped.to_string());
                        let cap = self.caption_from(v, line);
                        if let Some(Node {
                            block: Block::Table(t),
                            ..
                        }) = out.last_mut()
                        {
                            t.caption = Some(cap);
                        }
                        return;
                    }
                }
                if first.contains("{#tab:") {
                    self.diags.push(Diag::soft(
                        "R7",
                        line,
                        "table caption without a table directly above",
                    ));
                }
            }
        }
        let fin = self.finish(inl, line);
        out.push(Node {
            line,
            block: Block::Para(fin),
        });
    }

    /// Bentuk `Caption` dari inline mentah (ekor `{#tab:id}` dilepas).
    fn caption_from(&mut self, mut inl: Vec<Inline>, line: u32) -> Caption {
        let mut id = None;
        if let Some(Inline::Text(last)) = inl.last_mut() {
            if let Some(m) = re_attr_tail().captures(last) {
                let attrs = m[1].to_string();
                let cut = m.get(0).expect("m").start();
                let mut ok = true;
                for tok in attrs.split_whitespace() {
                    if let Some(v) = tok.strip_prefix("#tab:") {
                        id = Some(v.to_string());
                    } else {
                        ok = false;
                    }
                }
                if ok && id.is_some() {
                    last.truncate(cut);
                } else if !ok {
                    id = None;
                    self.diags.push(Diag::fatal(
                        "M2",
                        line,
                        format!("bad table caption attributes: {{{attrs}}}"),
                    ));
                }
            }
        }
        if matches!(inl.last(), Some(Inline::Text(t)) if t.is_empty()) {
            inl.pop();
        }
        Caption::new(self.finish(inl, line), id, line)
    }

    fn figure(&mut self, url: &str, alt: Vec<Inline>, tail: &str, line: u32) -> Figure {
        let mut id = None;
        let mut width = None;
        if !tail.is_empty() {
            let inner = tail
                .trim()
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
                .unwrap_or("");
            for tok in inner.split_whitespace() {
                if let Some(v) = tok.strip_prefix("#fig:") {
                    id = Some(v.to_string());
                } else if let Some(v) = tok.strip_prefix("width=") {
                    match v.strip_suffix('%').and_then(|n| n.parse::<u32>().ok()) {
                        Some(n) if (1..=100).contains(&n) => width = Some(n),
                        _ => self.diags.push(Diag::fatal(
                            "M2",
                            line,
                            format!("bad width '{v}' (use width=80%)"),
                        )),
                    }
                } else {
                    self.diags.push(Diag::fatal(
                        "M2",
                        line,
                        format!("unknown figure attribute '{tok}'"),
                    ));
                }
            }
        }
        let has_title = !plain(&alt).trim().is_empty();
        let alt_text = plain(&alt);
        Figure {
            path: url.to_string(),
            alt: alt_text,
            caption: has_title.then(|| Caption::new(alt, id.clone(), line)),
            id,
            width_pct: width,
        }
    }

    fn table(&mut self, aligns: &[Alignment], line: u32) -> Table {
        let aligns: Vec<Option<Align>> = aligns
            .iter()
            .map(|a| match a {
                Alignment::None => None,
                Alignment::Left => Some(Align::Left),
                Alignment::Center => Some(Align::Center),
                Alignment::Right => Some(Align::Right),
            })
            .collect();
        let mut head: Vec<Vec<Inline>> = Vec::new();
        let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
        let mut row_lines: Vec<u32> = Vec::new();
        while let Some(ev) = self.peek().cloned() {
            match ev {
                Event::Start(Tag::TableHead) => {
                    self.pos += 1;
                    head = self.cells(line);
                    self.expect_end();
                }
                Event::Start(Tag::TableRow) => {
                    let l = self.cur_line();
                    self.pos += 1;
                    rows.push(self.cells(l));
                    row_lines.push(l);
                    self.expect_end();
                }
                Event::End(_) => {
                    self.pos += 1;
                    break;
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
        // Baris terakhir ": Judul {#tab:id}" yang tertelan sebagai baris tabel.
        let mut caption = None;
        if let Some(last) = rows.last() {
            let first_is_cap = matches!(last.first().and_then(|c| c.first()),
                Some(Inline::Text(t)) if t.starts_with(':'));
            let others_empty = last.iter().skip(1).all(|c| plain(c).trim().is_empty());
            if first_is_cap && others_empty {
                let mut cell = last[0].clone();
                if let Some(Inline::Text(t)) = cell.first_mut() {
                    *t = t.trim_start_matches(':').trim_start().to_string();
                }
                let l = row_lines.last().copied().unwrap_or(line);
                rows.pop();
                caption = Some(self.caption_from(cell, l));
            }
        }
        let width = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
        head.resize(width, Vec::new());
        for r in &mut rows {
            r.resize(width, Vec::new());
        }
        let mut aligns = aligns;
        aligns.resize(width, None);
        Table {
            aligns,
            head,
            rows,
            caption,
        }
    }

    fn cells(&mut self, line: u32) -> Vec<Vec<Inline>> {
        let mut cells = Vec::new();
        while let Some(Event::Start(Tag::TableCell)) = self.peek() {
            self.pos += 1;
            let inl = self.inlines();
            self.expect_end();
            cells.push(self.finish(inl, line));
        }
        cells
    }
}

fn heading_level(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn push_text(out: &mut Vec<Inline>, t: &str) {
    if let Some(Inline::Text(last)) = out.last_mut() {
        last.push_str(t);
    } else {
        out.push(Inline::Text(t.to_string()));
    }
}

fn push_str(out: &mut Vec<Inline>, t: &str) {
    if !t.is_empty() {
        push_text(out, t);
    }
}

fn html_directive(html: &str) -> Option<Block> {
    static R: OnceLock<Regex> = OnceLock::new();
    let r =
        R.get_or_init(|| Regex::new(r"^\s*<!--\s*(pagebreak|pustaka)\s*-->\s*$").expect("regex"));
    r.captures(html).map(|c| match &c[1] {
        "pagebreak" => Block::PageBreak,
        _ => Block::Bibliography,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(src: &str) -> Vec<Block> {
        parse(src)
            .unwrap()
            .doc
            .blocks
            .into_iter()
            .map(|n| n.block)
            .collect()
    }

    #[test]
    fn front_matter_is_split_and_counts_lines() {
        let src = "+++\ntitle = \"Judul\"\nauthor = \"A\"\n[cover]\nNama = \"X\"\n+++\n# Bab\n";
        let p = parse(src).unwrap();
        assert_eq!(p.doc.front.title, "Judul");
        assert_eq!(
            p.doc.front.cover,
            vec![("Nama".to_string(), "X".to_string())]
        );
        assert_eq!(p.doc.blocks[0].line, 7);
    }

    #[test]
    fn unknown_front_key_is_an_input_error() {
        let e = parse("+++\njudul = \"x\"\n+++\n").err().unwrap();
        assert_eq!(e.code, 2);
        assert!(e.msg.contains("front matter line 2"), "{}", e.msg);
    }

    #[test]
    fn unclosed_front_matter_is_an_error() {
        assert!(parse("+++\ntitle = \"x\"\n").is_err());
    }

    #[test]
    fn heading_attrs_and_unnumbered() {
        let b = blocks("# Pendahuluan {#sec:intro}\n\n# Pengantar {.unnumbered}\n");
        match (&b[0], &b[1]) {
            (Block::Heading(a), Block::Heading(c)) => {
                assert_eq!(a.id.as_deref(), Some("sec:intro"));
                assert!(a.numbered);
                assert!(!c.numbered);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn refs_and_cites_are_split_out_of_text() {
        let b = blocks("Lihat @tab:a dan (@fig:b), juga [@kunci, hal. 4; @lain].\n");
        let Block::Para(v) = &b[0] else { panic!() };
        let kinds: Vec<&str> = v
            .iter()
            .map(|i| match i {
                Inline::Text(_) => "t",
                Inline::Ref { .. } => "r",
                Inline::Cite { .. } => "c",
                _ => "?",
            })
            .collect();
        assert_eq!(kinds, ["t", "r", "t", "r", "t", "c", "t"], "{v:?}");
        let Inline::Cite { items, .. } = &v[5] else {
            panic!()
        };
        assert_eq!(items[0].key, "kunci");
        assert_eq!(items[0].loc.as_deref(), Some("hal. 4"));
        assert_eq!(items[1].key, "lain");
    }

    #[test]
    fn email_is_not_a_ref() {
        let b = blocks("kontak a@tab:x.id saja\n");
        let Block::Para(v) = &b[0] else { panic!() };
        assert_eq!(v.len(), 1, "{v:?}");
    }

    #[test]
    fn table_caption_below_table() {
        let src = "| A | B |\n|---|:-:|\n| 1 | 2 |\n\n: Hasil **uji** {#tab:hasil}\n";
        let b = blocks(src);
        let Block::Table(t) = &b[0] else {
            panic!("{b:?}")
        };
        let cap = t.caption.as_ref().expect("caption");
        assert_eq!(cap.id.as_deref(), Some("hasil"));
        assert_eq!(plain(&cap.title), "Hasil uji");
        assert_eq!(t.aligns, vec![None, Some(Align::Center)]);
        assert_eq!(t.rows.len(), 1);
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn table_caption_glued_to_table_rows() {
        let src = "| A | B |\n|---|---|\n| 1 | 2 |\n: Judul rapat {#tab:r}\n";
        let b = blocks(src);
        let Block::Table(t) = &b[0] else {
            panic!("{b:?}")
        };
        let cap = t.caption.as_ref().expect("caption");
        assert_eq!(cap.id.as_deref(), Some("r"));
        assert_eq!(t.rows.len(), 1);
    }

    #[test]
    fn figure_with_attrs() {
        let b = blocks("![Arsitektur sistem](img/a.png){#fig:arsitektur width=60%}\n");
        let Block::Figure(f) = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(f.path, "img/a.png");
        assert_eq!(f.id.as_deref(), Some("arsitektur"));
        assert_eq!(f.width_pct, Some(60));
        assert_eq!(
            plain(&f.caption.as_ref().unwrap().title),
            "Arsitektur sistem"
        );
    }

    #[test]
    fn figure_without_title_has_no_caption() {
        let b = blocks("![](a.png)\n");
        let Block::Figure(f) = &b[0] else { panic!() };
        assert!(f.caption.is_none());
    }

    #[test]
    fn bad_figure_attribute_is_fatal() {
        let p = parse("![T](a.png){#fig:x height=3}\n").unwrap();
        assert!(p.diags.iter().any(|d| d.fatal && d.rule == "M2"));
    }

    #[test]
    fn lists_code_quote_and_directives() {
        let b = blocks("- a\n- b\n  1. x\n\n```rust\nfn main() {}\n```\n\n> kutipan\n\n<!-- pagebreak -->\n\n<!-- pustaka -->\n");
        assert!(matches!(&b[0], Block::List { ordered: false, items, .. } if items.len() == 2));
        assert!(
            matches!(&b[1], Block::Code { lang, text } if lang == "rust" && text == "fn main() {}\n")
        );
        assert!(matches!(&b[2], Block::Quote(_)));
        assert!(matches!(&b[3], Block::PageBreak));
        assert!(matches!(&b[4], Block::Bibliography));
    }

    #[test]
    fn ordered_list_start_number() {
        let b = blocks("3. a\n4. b\n");
        assert!(matches!(
            &b[0],
            Block::List {
                ordered: true,
                start: 3,
                ..
            }
        ));
    }
}
