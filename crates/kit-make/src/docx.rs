//! Model dokumen -> paket docx (OOXML ditulis langsung; tanpa pustaka docx).

use crate::bib::Bib;
use crate::images::{ImageMap, Img};
use crate::model::*;
use crate::ooxml::*;
use crate::profile::{
    cm_to_twips, pt_to_half, Align, Borders, CaptionPos, CaptionStyle, CoverLayout,
    HeadingNumbering, Profile,
};
use crate::resolve::Target;
use kit_core::error::KitError;
use std::collections::HashMap;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

pub struct Input<'a> {
    pub doc: &'a Doc,
    pub prof: &'a Profile,
    pub bib: &'a Bib,
    pub used: &'a [String],
    pub targets: &'a HashMap<(RefKind, String), Target>,
    pub images: &'a ImageMap,
    pub logo: Option<&'a Img>,
}

#[derive(Default, Clone, Copy)]
struct Fmt {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: bool,
}

/// Blok kode dengan baris sebanyak ini atau kurang tidak dipecah antar halaman.
const KEEP_TOGETHER_MAX: usize = 30;

struct W<'a> {
    inp: &'a Input<'a>,
    rels: Vec<(String, &'static str, String, bool)>,
    media: Vec<(String, Vec<u8>)>,
    media_rid: HashMap<String, String>,
    link_rid: HashMap<String, String>,
    next_rid: u32,
    docpr: u32,
    bm_id: u32,
    ordered: Vec<(u32, u64, u32)>,
    next_num: u32,
    has_toc: bool,
}

const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_LINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const FOOTER_RID: &str = "rId4";

pub fn render(inp: &Input) -> Result<Vec<u8>, KitError> {
    let mut w = W {
        inp,
        rels: Vec::new(),
        media: Vec::new(),
        media_rid: HashMap::new(),
        link_rid: HashMap::new(),
        next_rid: 10,
        docpr: 0,
        bm_id: 0,
        ordered: Vec::new(),
        next_num: 10,
        has_toc: false,
    };
    let body = w.body();
    let document = format!("{XML_DECL}<w:document {NS}><w:body>{body}</w:body></w:document>");

    let mut doc_rels = String::from(XML_DECL);
    doc_rels.push_str(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    doc_rels.push_str("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>");
    doc_rels.push_str("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>");
    doc_rels.push_str("<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>");
    doc_rels.push_str("<Relationship Id=\"rId4\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>");
    for (id, ty, target, ext) in &w.rels {
        doc_rels.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{ty}\" Target=\"{}\"{}/>",
            esc(target),
            if *ext { " TargetMode=\"External\"" } else { "" }
        ));
    }
    doc_rels.push_str("</Relationships>");

    let png = w.media.iter().any(|(n, _)| n.ends_with(".png"));
    let jpeg = w.media.iter().any(|(n, _)| n.ends_with(".jpeg"));
    let mut parts: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".into(),
            content_types(png, jpeg).into_bytes(),
        ),
        ("_rels/.rels".into(), root_rels().into_bytes()),
        ("word/document.xml".into(), document.into_bytes()),
        ("word/_rels/document.xml.rels".into(), doc_rels.into_bytes()),
        ("word/styles.xml".into(), styles_xml(inp.prof).into_bytes()),
        (
            "word/numbering.xml".into(),
            numbering_xml(&w.ordered).into_bytes(),
        ),
        (
            "word/settings.xml".into(),
            settings_xml(w.has_toc).into_bytes(),
        ),
        ("word/footer1.xml".into(), footer_xml().into_bytes()),
        (
            "docProps/core.xml".into(),
            core_xml(&inp.doc.front.title, &inp.doc.front.author).into_bytes(),
        ),
    ];
    for (name, bytes) in w.media {
        parts.push((format!("word/media/{name}"), bytes));
    }

    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default());
    for (name, bytes) in parts {
        zw.start_file(name, opts)
            .map_err(|e| KitError::internal(format!("zip write: {e}")))?;
        zw.write_all(&bytes)
            .map_err(|e| KitError::internal(format!("zip write: {e}")))?;
    }
    let cur = zw
        .finish()
        .map_err(|e| KitError::internal(format!("zip finish: {e}")))?;
    Ok(cur.into_inner())
}

impl<'a> W<'a> {
    fn rid(&mut self) -> String {
        self.next_rid += 1;
        format!("rId{}", self.next_rid)
    }

    fn add_media(&mut self, key: &str, img: &Img) -> String {
        if let Some(r) = self.media_rid.get(key) {
            return r.clone();
        }
        let n = self.media.len() + 1;
        let name = format!("image{n}.{}", img.ext);
        let rid = self.rid();
        self.rels
            .push((rid.clone(), REL_IMAGE, format!("media/{name}"), false));
        self.media.push((name, img.bytes.clone()));
        self.media_rid.insert(key.to_string(), rid.clone());
        rid
    }

    fn add_link(&mut self, url: &str) -> String {
        if let Some(r) = self.link_rid.get(url) {
            return r.clone();
        }
        let rid = self.rid();
        self.rels
            .push((rid.clone(), REL_LINK, url.to_string(), true));
        self.link_rid.insert(url.to_string(), rid.clone());
        rid
    }

    // ---------------------------------------------------------------- run dan inline

    fn run(&self, text: &str, f: Fmt) -> String {
        if text.is_empty() {
            return String::new();
        }
        let p = self.inp.prof;
        let rp = rpr(&RPr {
            style: f.link.then(|| "Hyperlink".to_string()),
            font: f.code.then(|| p.font.mono.clone()),
            bold: f.bold,
            italic: f.italic,
            strike: f.strike,
            size_half: f.code.then(|| pt_to_half(p.font.mono_pt())),
            ..RPr::default()
        });
        let mut s = String::new();
        let mut buf = String::new();
        let flush = |buf: &mut String, s: &mut String| {
            if !buf.is_empty() {
                s.push_str(&format!(
                    "<w:r>{rp}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    esc(buf)
                ));
                buf.clear();
            }
        };
        for c in text.chars() {
            match c {
                '\t' => {
                    flush(&mut buf, &mut s);
                    s.push_str(&format!("<w:r>{rp}<w:tab/></w:r>"));
                }
                '\n' | '\r' => {
                    flush(&mut buf, &mut s);
                    if c == '\n' {
                        s.push_str(&format!("<w:r>{rp}<w:br/></w:r>"));
                    }
                }
                c => buf.push(c),
            }
        }
        flush(&mut buf, &mut s);
        s
    }

    fn field(&self, instr: &str, cached: &str, f: Fmt) -> String {
        format!(
            "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>",
            esc(instr),
            self.run(cached, f)
        )
    }

    fn inl(&mut self, v: &[Inline], f: Fmt, out: &mut String) {
        for i in v {
            match i {
                Inline::Text(t) => out.push_str(&self.run(t, f)),
                Inline::Bold(x) => self.inl(x, Fmt { bold: true, ..f }, out),
                Inline::Italic(x) => self.inl(x, Fmt { italic: true, ..f }, out),
                Inline::Strike(x) => self.inl(x, Fmt { strike: true, ..f }, out),
                Inline::Code(t) => out.push_str(&self.run(t, Fmt { code: true, ..f })),
                Inline::Break => out.push_str("<w:r><w:br/></w:r>"),
                Inline::Link { url, text } => {
                    let ok = ["http://", "https://", "mailto:"]
                        .iter()
                        .any(|p| url.to_lowercase().starts_with(p));
                    if ok {
                        let rid = self.add_link(url);
                        let mut inner = String::new();
                        self.inl(text, Fmt { link: true, ..f }, &mut inner);
                        out.push_str(&format!(
                            "<w:hyperlink r:id=\"{rid}\">{inner}</w:hyperlink>"
                        ));
                    } else {
                        self.inl(text, f, out);
                    }
                }
                Inline::Cite { items, .. } => {
                    let t = self.inp.bib.cite(items);
                    out.push_str(&self.run(&t, f));
                }
                Inline::Ref { kind, id, .. } => {
                    let key = (*kind, id.clone());
                    match self.inp.targets.get(&key) {
                        Some(t) if *kind == RefKind::Sec && t.numbered => {
                            let word = &self.inp.prof.captions.label_section;
                            out.push_str(&self.run(&format!("{word} "), f));
                            out.push_str(&self.field(
                                &format!("REF {} \\r \\h", t.bookmark),
                                &t.number,
                                f,
                            ));
                        }
                        Some(t) if *kind == RefKind::Sec => {
                            out.push_str(&self.field(
                                &format!("REF {} \\h", t.bookmark),
                                &t.title,
                                f,
                            ));
                        }
                        Some(t) => {
                            out.push_str(&self.field(
                                &format!("REF {} \\h", t.bookmark),
                                &t.label,
                                f,
                            ));
                        }
                        None => out.push_str(&self.run(&format!("@{}:{id}", kind.prefix()), f)),
                    }
                }
                Inline::Image { alt, .. } => self.inl(alt, f, out),
            }
        }
    }

    fn inl_str(&mut self, v: &[Inline], f: Fmt) -> String {
        let mut s = String::new();
        self.inl(v, f, &mut s);
        s
    }

    fn bookmark_wrap(&mut self, name: &Option<String>, inner: String) -> String {
        match name {
            Some(n) => {
                self.bm_id += 1;
                let id = self.bm_id;
                format!(
                    "<w:bookmarkStart w:id=\"{id}\" w:name=\"{n}\"/>{inner}<w:bookmarkEnd w:id=\"{id}\"/>"
                )
            }
            None => inner,
        }
    }

    fn para(&self, p: &PPr, inner: &str) -> String {
        format!("<w:p>{}{inner}</w:p>", ppr(p))
    }

    // ---------------------------------------------------------------- badan

    fn body(&mut self) -> String {
        let inp = self.inp;
        let (doc, prof) = (inp.doc, inp.prof);
        let has_cover = prof.sections.cover
            && (!doc.front.title.is_empty()
                || !doc.front.author.is_empty()
                || !doc.front.cover.is_empty());
        let first_body = doc
            .blocks
            .iter()
            .position(|n| matches!(&n.block, Block::Heading(h) if h.level == 1 && h.numbered));
        let has_headings = doc
            .blocks
            .iter()
            .any(|n| matches!(&n.block, Block::Heading(h) if h.level <= prof.headings.levels));
        let toc_on = prof.sections.toc && has_headings;
        let front_nodes: &[Node] = first_body.map_or(&[], |i| &doc.blocks[..i]);
        let has_front = first_body.is_some() && (toc_on || !front_nodes.is_empty());

        let mut s = String::new();
        if has_cover {
            s.push_str(&self.cover());
            s.push_str(&self.para(
                &PPr {
                    sect: Some(sect_pr(prof, None, None)),
                    ..PPr::default()
                },
                "",
            ));
        }
        if toc_on {
            s.push_str(&self.toc());
        }
        if has_front {
            let i = first_body.unwrap_or(0);
            for n in &doc.blocks[..i] {
                self.block(n, false, &mut s);
            }
            s.push_str(&self.para(
                &PPr {
                    sect: Some(sect_pr(prof, Some(FOOTER_RID), Some(prof.sections.front))),
                    ..PPr::default()
                },
                "",
            ));
            for n in &doc.blocks[i..] {
                self.block(n, false, &mut s);
            }
        } else {
            for n in &doc.blocks {
                self.block(n, false, &mut s);
            }
        }
        s.push_str(&sect_pr(prof, Some(FOOTER_RID), Some(prof.sections.body)));
        s
    }

    fn cover(&mut self) -> String {
        let inp = self.inp;
        let (front, prof) = (&inp.doc.front, inp.prof);
        let mut s = String::new();
        if let Some(logo) = inp.logo {
            let rid = self.add_media("@logo", logo);
            let w = i64::from(cm_to_twips(prof.cover.logo_width_cm)) * 635;
            let h = w * i64::from(logo.h_px) / i64::from(logo.w_px.max(1));
            let drawing = self.drawing(&rid, w, h, "Logo");
            s.push_str(&self.para(
                &PPr {
                    style: Some("CoverText".into()),
                    spacing: Some(spacing(Some(0), Some(360), Some(240))),
                    ..PPr::default()
                },
                &drawing,
            ));
        }
        if !front.title.is_empty() {
            let r = self.run(&front.title, Fmt::default());
            s.push_str(&self.para(&PPr::style("CoverTitle"), &r));
        }
        if !front.course.is_empty() {
            let r = self.run(
                &front.course,
                Fmt {
                    bold: true,
                    ..Fmt::default()
                },
            );
            s.push_str(&self.para(&PPr::style("CoverText"), &r));
        }
        let mut fields: Vec<(String, String)> = front.cover.clone();
        if fields.is_empty() && !front.author.is_empty() {
            fields.push((String::new(), front.author.clone()));
        }
        if !fields.is_empty() {
            if !prof.cover.byline.is_empty() {
                let r = self.run(&prof.cover.byline, Fmt::default());
                s.push_str(&self.para(
                    &PPr {
                        style: Some("CoverText".into()),
                        spacing: Some(spacing(Some(1200), Some(120), Some(300))),
                        ..PPr::default()
                    },
                    &r,
                ));
            }
            match prof.cover.layout {
                CoverLayout::Centered => {
                    for (k, v) in &fields {
                        let line = if k.is_empty() {
                            v.clone()
                        } else {
                            format!("{k}: {v}")
                        };
                        let r = self.run(&line, Fmt::default());
                        s.push_str(&self.para(&PPr::style("CoverText"), &r));
                    }
                }
                CoverLayout::AlignedColon => s.push_str(&self.cover_table(&fields)),
            }
        }
        if !front.date.is_empty() {
            let r = self.run(&front.date, Fmt::default());
            s.push_str(&self.para(
                &PPr {
                    style: Some("CoverText".into()),
                    spacing: Some(spacing(Some(1200), Some(0), Some(300))),
                    ..PPr::default()
                },
                &r,
            ));
        }
        s
    }

    fn cover_table(&mut self, fields: &[(String, String)]) -> String {
        let mut s = String::from(
            "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:jc w:val=\"center\"/><w:tblLayout w:type=\"autofit\"/><w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w=\"2200\"/><w:gridCol w:w=\"300\"/><w:gridCol w:w=\"4200\"/></w:tblGrid>",
        );
        for (k, v) in fields {
            s.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for (text, w) in [(k.as_str(), 2200), (":", 300), (v.as_str(), 4200)] {
                let r = self.run(text, Fmt::default());
                s.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
                    self.para(
                        &PPr {
                            style: Some("CoverText".into()),
                            jc: Some("left".into()),
                            ..PPr::default()
                        },
                        &r
                    )
                ));
            }
            s.push_str("</w:tr>");
        }
        s.push_str("</w:tbl>");
        s.push_str(&self.para(&PPr::style("CoverText"), ""));
        s
    }

    fn toc(&mut self) -> String {
        let inp = self.inp;
        let prof = inp.prof;
        self.has_toc = true;
        let entries: Vec<(u8, String, String)> = inp
            .doc
            .blocks
            .iter()
            .filter_map(|n| match &n.block {
                Block::Heading(h) if h.level <= prof.headings.levels => {
                    Some((h.level, h.number.clone(), plain(&h.text)))
                }
                _ => None,
            })
            .collect();
        let mut s = String::new();
        let title = self.run(&prof.sections.toc_title, Fmt::default());
        s.push_str(&self.para(&PPr::style("TOCHeading"), &title));
        let n = entries.len();
        for (i, (lvl, num, text)) in entries.iter().enumerate() {
            let mut inner = String::new();
            if i == 0 {
                inner.push_str(&format!(
                    "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-{}\" \\h \\z \\u </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>",
                    prof.headings.levels
                ));
            }
            let label = if num.is_empty() {
                text.clone()
            } else {
                format!("{num}  {text}")
            };
            inner.push_str(&self.run(&label, Fmt::default()));
            if i + 1 == n {
                inner.push_str("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
            }
            s.push_str(&self.para(&PPr::style(&format!("TOC{lvl}")), &inner));
        }
        // Halaman baru setelah daftar isi bila tidak ada bagian depan lain.
        s
    }

    // ---------------------------------------------------------------- blok

    fn block(&mut self, n: &Node, quote: bool, out: &mut String) {
        match &n.block {
            Block::Heading(h) => self.heading(h, out),
            Block::Para(v) => {
                if v.is_empty() {
                    return;
                }
                let inner = self.inl_str(v, Fmt::default());
                let p = if quote {
                    PPr::style("Quote")
                } else {
                    PPr::default()
                };
                out.push_str(&self.para(&p, &inner));
            }
            Block::List {
                ordered,
                start,
                items,
            } => self.list(*ordered, *start, items, 0, out),
            Block::Code { text, .. } => {
                let body = text.strip_suffix('\n').unwrap_or(text);
                let lines: Vec<&str> = body.split('\n').collect();
                // Blok pendek (diagram, potongan kode) dijaga utuh dalam satu halaman;
                // blok panjang dibiarkan mengalir antar halaman.
                let together = lines.len() <= KEEP_TOGETHER_MAX;
                for (i, line) in lines.iter().enumerate() {
                    let line = line.trim_end_matches('\r').replace('\t', "    ");
                    let r = self.run(&line, Fmt::default());
                    out.push_str(&self.para(
                        &PPr {
                            style: Some("Code".into()),
                            keep_lines: true,
                            keep_next: together && i + 1 < lines.len(),
                            ..PPr::default()
                        },
                        &r,
                    ));
                }
                out.push_str(&self.para(&PPr::style("TableText"), ""));
            }
            Block::Quote(inner) => {
                for c in inner {
                    self.block(c, true, out);
                }
            }
            Block::Table(t) => self.table(t, out),
            Block::Figure(f) => self.figure(f, out),
            Block::PageBreak => out.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"),
            Block::Rule => out.push_str(&self.para(
                &PPr {
                    bottom_border: true,
                    spacing: Some(spacing(Some(120), Some(120), Some(240))),
                    ..PPr::default()
                },
                "",
            )),
            Block::Bibliography => {
                let list = self.inp.bib.reference_list(self.inp.used);
                for e in list {
                    let inner = self.inl_str(&e, Fmt::default());
                    out.push_str(&self.para(&PPr::style("Bibliography"), &inner));
                }
            }
        }
    }

    fn heading(&mut self, h: &Heading, out: &mut String) {
        let prof = self.inp.prof;
        let linked =
            prof.headings.numbering == HeadingNumbering::Decimal && h.level <= prof.headings.levels;
        let mut p = PPr::style(&format!("Heading{}", h.level));
        if linked && !h.numbered {
            p.num = Some((0, 0));
            p.ind = Some(ind(0, 0, 0, 0));
        }
        let inner = self.inl_str(&h.text, Fmt::default());
        let inner = self.bookmark_wrap(&h.bookmark, inner);
        out.push_str(&self.para(&p, &inner));
    }

    fn list(
        &mut self,
        ordered: bool,
        start: u64,
        items: &[Vec<Node>],
        level: u32,
        out: &mut String,
    ) {
        let lvl = level.min(3);
        let num_id = if ordered {
            let id = self.next_num;
            self.next_num += 1;
            self.ordered.push((id, start, lvl));
            id
        } else {
            2
        };
        let left = list_left(lvl);
        for item in items {
            let mut first = true;
            for n in item {
                match &n.block {
                    Block::Para(v) => {
                        let inner = self.inl_str(v, Fmt::default());
                        let p = if first {
                            PPr {
                                style: Some("ListParagraph".into()),
                                num: Some((lvl, num_id)),
                                ind: Some(ind(left, 340, 0, 0)),
                                ..PPr::default()
                            }
                        } else {
                            PPr {
                                style: Some("ListParagraph".into()),
                                ind: Some(ind(left, 0, 0, 0)),
                                ..PPr::default()
                            }
                        };
                        out.push_str(&self.para(&p, &inner));
                        first = false;
                    }
                    Block::List {
                        ordered: o,
                        start: s,
                        items: sub,
                    } => {
                        if first {
                            // butir tanpa teks sendiri: beri paragraf kosong bernomor
                            out.push_str(&self.para(
                                &PPr {
                                    style: Some("ListParagraph".into()),
                                    num: Some((lvl, num_id)),
                                    ind: Some(ind(left, 340, 0, 0)),
                                    ..PPr::default()
                                },
                                "",
                            ));
                            first = false;
                        }
                        self.list(*o, *s, sub, level + 1, out);
                    }
                    _ => {
                        self.block(n, false, out);
                        first = false;
                    }
                }
            }
        }
    }

    fn caption_par(&mut self, c: &Caption, kind: RefKind, keep_next: bool) -> String {
        let prof = self.inp.prof;
        let word = if kind == RefKind::Tab {
            &prof.captions.label_table
        } else {
            &prof.captions.label_figure
        };
        let seq_id = word.replace(' ', "_");
        let mut label = self.run(&format!("{word} "), Fmt::default());
        let per_chapter = prof.captions.style == CaptionStyle::PerChapter && c.chapter.is_some();
        if per_chapter {
            label.push_str(&self.run(
                &format!("{}.", c.chapter.as_deref().unwrap_or("")),
                Fmt::default(),
            ));
            label.push_str(&self.field(
                &format!("SEQ {seq_id} \\* ARABIC \\s 1"),
                &c.seq.to_string(),
                Fmt::default(),
            ));
        } else {
            label.push_str(&self.field(
                &format!("SEQ {seq_id} \\* ARABIC"),
                &c.seq.to_string(),
                Fmt::default(),
            ));
        }
        let mut inner = self.bookmark_wrap(&c.bookmark, label);
        let title = plain(&c.title);
        if !title.trim().is_empty() {
            inner.push_str(&self.run(&format!("{} ", prof.captions.sep), Fmt::default()));
            inner.push_str(&self.inl_str(&c.title, Fmt::default()));
        }
        self.para(
            &PPr {
                style: Some("Caption".into()),
                keep_next,
                ..PPr::default()
            },
            &inner,
        )
    }

    fn table(&mut self, t: &Table, out: &mut String) {
        let inp = self.inp;
        let prof = inp.prof;
        let above = prof.captions.table_caption == CaptionPos::Above;
        if let (Some(c), true) = (&t.caption, above) {
            let cp = self.caption_par(c, RefKind::Tab, true);
            out.push_str(&cp);
        }
        let cols = t.head.len().max(1);
        let text_w = prof.text_width_twips();
        let col_w = text_w / u32::try_from(cols).unwrap_or(1);
        let line = match prof.table.borders {
            Borders::All => {
                "<w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/></w:tblBorders>"
            }
            Borders::Horizontal => {
                "<w:tblBorders><w:top w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"auto\"/><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"0\" w:color=\"auto\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/></w:tblBorders>"
            }
            Borders::None => "",
        };
        let mut s = format!(
            "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:jc w:val=\"center\"/>{line}<w:tblLayout w:type=\"autofit\"/><w:tblCellMar><w:top w:w=\"20\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/><w:bottom w:w=\"20\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>"
        );
        for _ in 0..cols {
            s.push_str(&format!("<w:gridCol w:w=\"{col_w}\"/>"));
        }
        s.push_str("</w:tblGrid>");
        let mut rows: Vec<(&Vec<Vec<Inline>>, bool)> = vec![(&t.head, true)];
        rows.extend(t.rows.iter().map(|r| (r, false)));
        for (cells, header) in rows {
            s.push_str("<w:tr><w:trPr><w:cantSplit/>");
            if header {
                s.push_str("<w:tblHeader/>");
            }
            s.push_str("</w:trPr>");
            for (i, cell) in cells.iter().enumerate() {
                let align = t.aligns.get(i).copied().flatten();
                let jc = match align {
                    Some(a) => a,
                    None if header => Align::Center,
                    None => Align::Left,
                };
                let fill = if header && prof.table.header_fill != "auto" {
                    format!(
                        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>",
                        prof.table.header_fill
                    )
                } else {
                    String::new()
                };
                let inner = self.inl_str(
                    cell,
                    Fmt {
                        bold: header,
                        ..Fmt::default()
                    },
                );
                s.push_str(&format!(
                    "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/>{fill}{}</w:tcPr>{}</w:tc>",
                    if header { "<w:vAlign w:val=\"center\"/>" } else { "" },
                    self.para(
                        &PPr {
                            style: Some("TableText".into()),
                            jc: Some(jc.val().into()),
                            ..PPr::default()
                        },
                        &inner
                    )
                ));
            }
            s.push_str("</w:tr>");
        }
        s.push_str("</w:tbl>");
        out.push_str(&s);
        match (&t.caption, above) {
            (Some(c), false) => {
                let cp = self.caption_par(c, RefKind::Tab, false);
                out.push_str(&cp);
            }
            _ => out.push_str(&self.para(&PPr::style("TableText"), "")),
        }
    }

    fn drawing(&mut self, rid: &str, cx: i64, cy: i64, alt: &str) -> String {
        self.docpr += 1;
        let id = self.docpr;
        format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"image{id}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>",
            esc(alt)
        )
    }

    fn figure(&mut self, f: &Figure, out: &mut String) {
        let inp = self.inp;
        let prof = inp.prof;
        let Some(img) = inp.images.get(&f.path) else {
            return;
        };
        let rid = self.add_media(&f.path, img);
        let text_w = i64::from(prof.text_width_twips()) * 635;
        let (_, page_h) = prof.page.size.twips();
        let m = prof.page.margin_cm;
        let max_h = i64::from(
            page_h
                .saturating_sub(cm_to_twips(m.top + m.bottom))
                .saturating_sub(1440),
        ) * 635;
        let natural = i64::from(img.w_px) * 9525;
        let mut w = match f.width_pct {
            Some(p) => text_w * i64::from(p) / 100,
            None => natural.min(text_w),
        };
        let mut h = w * i64::from(img.h_px) / i64::from(img.w_px.max(1));
        if h > max_h {
            w = w * max_h / h.max(1);
            h = max_h;
        }
        let d = self.drawing(&rid, w.max(1), h.max(1), &f.alt);
        out.push_str(&self.para(
            &PPr {
                style: Some("Figure".into()),
                keep_next: f.caption.is_some(),
                ..PPr::default()
            },
            &d,
        ));
        if let Some(c) = &f.caption {
            let cp = self.caption_par(c, RefKind::Fig, false);
            out.push_str(&cp);
        }
    }
}
