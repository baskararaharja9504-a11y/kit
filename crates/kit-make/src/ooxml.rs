//! Potongan WordprocessingML: pembangun properti (urutan elemen mengikuti skema, karena Word
//! menolak urutan yang salah), gaya, penomoran, dan bagian statis paket.

use crate::profile::{cm_to_twips, pt_to_half, HeadingNumbering, NumFmt, Profile};

pub const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

pub const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Indent (twip) nomor judul per tingkat, dipakai di penomoran dan gaya.
pub const HEAD_IND: [u32; 4] = [567, 709, 851, 992];

/// Escape teks dan atribut XML; karakter kontrol yang dilarang XML 1.0 dibuang.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => o.push(c),
        }
    }
    o
}

#[derive(Default, Clone)]
pub struct PPr {
    pub style: Option<String>,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub num: Option<(u32, u32)>,
    pub bottom_border: bool,
    pub shd: Option<String>,
    pub tabs: Option<String>,
    pub spacing: Option<String>,
    pub ind: Option<String>,
    pub jc: Option<String>,
    pub outline: Option<u8>,
    pub sect: Option<String>,
}

impl PPr {
    pub fn style(s: &str) -> Self {
        Self {
            style: Some(s.to_string()),
            ..Self::default()
        }
    }
}

/// `<w:pPr>` dengan anak dalam urutan skema.
pub fn ppr(p: &PPr) -> String {
    let mut s = String::new();
    if let Some(st) = &p.style {
        s.push_str(&format!("<w:pStyle w:val=\"{}\"/>", esc(st)));
    }
    if p.keep_next {
        s.push_str("<w:keepNext/>");
    }
    if p.keep_lines {
        s.push_str("<w:keepLines/>");
    }
    if let Some((ilvl, id)) = p.num {
        s.push_str(&format!(
            "<w:numPr><w:ilvl w:val=\"{ilvl}\"/><w:numId w:val=\"{id}\"/></w:numPr>"
        ));
    }
    if p.bottom_border {
        s.push_str(
            "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>",
        );
    }
    if let Some(fill) = &p.shd {
        s.push_str(&format!(
            "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>"
        ));
    }
    if let Some(t) = &p.tabs {
        s.push_str(&format!("<w:tabs>{t}</w:tabs>"));
    }
    if let Some(x) = &p.spacing {
        s.push_str(x);
    }
    if let Some(x) = &p.ind {
        s.push_str(x);
    }
    if let Some(j) = &p.jc {
        s.push_str(&format!("<w:jc w:val=\"{j}\"/>"));
    }
    if let Some(l) = p.outline {
        s.push_str(&format!("<w:outlineLvl w:val=\"{l}\"/>"));
    }
    if let Some(x) = &p.sect {
        s.push_str(x);
    }
    if s.is_empty() {
        String::new()
    } else {
        format!("<w:pPr>{s}</w:pPr>")
    }
}

pub fn spacing(before: Option<u32>, after: Option<u32>, line: Option<u32>) -> String {
    let mut a = String::new();
    if let Some(b) = before {
        a.push_str(&format!(" w:before=\"{b}\""));
    }
    if let Some(x) = after {
        a.push_str(&format!(" w:after=\"{x}\""));
    }
    if let Some(l) = line {
        a.push_str(&format!(" w:line=\"{l}\" w:lineRule=\"auto\""));
    }
    format!("<w:spacing{a}/>")
}

pub fn ind(left: u32, hanging: u32, first_line: u32, right: u32) -> String {
    let mut a = format!(" w:left=\"{left}\"");
    if right > 0 {
        a.push_str(&format!(" w:right=\"{right}\""));
    }
    if hanging > 0 {
        a.push_str(&format!(" w:hanging=\"{hanging}\""));
    } else {
        a.push_str(&format!(" w:firstLine=\"{first_line}\""));
    }
    format!("<w:ind{a}/>")
}

#[derive(Default, Clone)]
pub struct RPr {
    pub style: Option<String>,
    pub font: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub caps: bool,
    pub strike: bool,
    pub color: Option<String>,
    pub size_half: Option<u32>,
    pub underline: bool,
}

/// `<w:rPr>` dengan anak dalam urutan skema; kosong bila tidak ada properti.
pub fn rpr(r: &RPr) -> String {
    let mut s = String::new();
    if let Some(st) = &r.style {
        s.push_str(&format!("<w:rStyle w:val=\"{}\"/>", esc(st)));
    }
    if let Some(f) = &r.font {
        let f = esc(f);
        s.push_str(&format!(
            "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/>"
        ));
    }
    if r.bold {
        s.push_str("<w:b/><w:bCs/>");
    }
    if r.italic {
        s.push_str("<w:i/><w:iCs/>");
    }
    if r.caps {
        s.push_str("<w:caps/>");
    }
    if r.strike {
        s.push_str("<w:strike/>");
    }
    if let Some(c) = &r.color {
        s.push_str(&format!("<w:color w:val=\"{c}\"/>"));
    }
    if let Some(z) = r.size_half {
        s.push_str(&format!("<w:sz w:val=\"{z}\"/><w:szCs w:val=\"{z}\"/>"));
    }
    if r.underline {
        s.push_str("<w:u w:val=\"single\"/>");
    }
    if s.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{s}</w:rPr>")
    }
}

/// `<w:sectPr>` untuk satu bagian. `footer_rid` kosong = tanpa nomor halaman (sampul).
pub fn sect_pr(p: &Profile, footer_rid: Option<&str>, fmt: Option<NumFmt>) -> String {
    let (w, h) = p.page.size.twips();
    let m = p.page.margin_cm;
    let (top, right, bottom, left) = (
        cm_to_twips(m.top),
        cm_to_twips(m.right),
        cm_to_twips(m.bottom),
        cm_to_twips(m.left),
    );
    let foot = 708.min(bottom / 2);
    let head = 708.min(top / 2);
    let mut s = String::from("<w:sectPr>");
    if let Some(r) = footer_rid {
        s.push_str(&format!(
            "<w:footerReference w:type=\"default\" r:id=\"{r}\"/>"
        ));
    }
    s.push_str(&format!(
        "<w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"{top}\" w:right=\"{right}\" w:bottom=\"{bottom}\" w:left=\"{left}\" w:header=\"{head}\" w:footer=\"{foot}\" w:gutter=\"0\"/>"
    ));
    if let Some(f) = fmt {
        s.push_str(&format!(
            "<w:pgNumType w:fmt=\"{}\" w:start=\"1\"/>",
            f.val()
        ));
    }
    s.push_str("</w:sectPr>");
    s
}

fn style(
    id: &str,
    name: &str,
    based: Option<&str>,
    next: Option<&str>,
    ppr_xml: &str,
    rpr_xml: &str,
) -> String {
    let mut s =
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>");
    if let Some(b) = based {
        s.push_str(&format!("<w:basedOn w:val=\"{b}\"/>"));
    }
    if let Some(n) = next {
        s.push_str(&format!("<w:next w:val=\"{n}\"/>"));
    }
    s.push_str("<w:qFormat/>");
    s.push_str(ppr_xml);
    s.push_str(rpr_xml);
    s.push_str("</w:style>");
    s
}

/// Garis tabel (satu nilai dipakai untuk semua sisi yang aktif).
pub fn line_spacing(p: &Profile) -> u32 {
    (p.para.spacing * 240.0).round() as u32
}

pub fn styles_xml(p: &Profile) -> String {
    let body_half = pt_to_half(p.font.size);
    let line = line_spacing(p);
    let after = (p.para.space_after_pt * 20.0).round() as u32;
    let first = cm_to_twips(p.para.first_line_cm);
    let small = pt_to_half((p.font.size - 1.0).max(8.0));
    let font = esc(&p.font.body);
    let linked = p.headings.numbering == HeadingNumbering::Decimal;

    let mut s = String::from(XML_DECL);
    s.push_str(&format!("<w:styles {NS}>"));
    s.push_str(&format!(
        "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:eastAsia=\"{font}\" w:cs=\"{font}\"/><w:sz w:val=\"{body_half}\"/><w:szCs w:val=\"{body_half}\"/><w:lang w:val=\"id-ID\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>"
    ));
    s.push_str("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/>");
    s.push_str(&ppr(&PPr {
        spacing: Some(spacing(None, Some(after), Some(line))),
        ind: Some(ind(0, 0, first, 0)),
        jc: Some(p.para.align.val().into()),
        ..PPr::default()
    }));
    s.push_str("</w:style>");
    s.push_str("<w:style w:type=\"character\" w:default=\"1\" w:styleId=\"DefaultParagraphFont\"><w:name w:val=\"Default Paragraph Font\"/><w:uiPriority w:val=\"1\"/><w:semiHidden/><w:unhideWhenUsed/></w:style>");
    s.push_str("<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>");
    s.push_str("<w:style w:type=\"numbering\" w:default=\"1\" w:styleId=\"NoList\"><w:name w:val=\"No List\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/><w:unhideWhenUsed/></w:style>");

    for lvl in 1..=4u8 {
        let i = usize::from(lvl) - 1;
        let numbered = linked && lvl <= p.headings.levels;
        let before = if lvl == 1 { 360 } else { 240 };
        let pp = PPr {
            keep_next: true,
            keep_lines: true,
            num: numbered.then_some((u32::from(lvl) - 1, 1)),
            spacing: Some(spacing(Some(before), Some(120), Some(line))),
            ind: Some(if numbered {
                ind(HEAD_IND[i], HEAD_IND[i], 0, 0)
            } else {
                ind(0, 0, 0, 0)
            }),
            jc: Some("left".into()),
            outline: Some(lvl - 1),
            ..PPr::default()
        };
        let rp = RPr {
            bold: true,
            italic: lvl == 4,
            caps: lvl == 1 && p.headings.h1_caps,
            size_half: Some(pt_to_half(p.headings.size_pt(lvl, p.font.size))),
            ..RPr::default()
        };
        s.push_str(&style(
            &format!("Heading{lvl}"),
            &format!("heading {lvl}"),
            Some("Normal"),
            Some("Normal"),
            &ppr(&pp),
            &rpr(&rp),
        ));
    }

    let single = spacing(None, None, Some(240));
    s.push_str(&style(
        "Caption",
        "caption",
        Some("Normal"),
        Some("Normal"),
        &ppr(&PPr {
            keep_lines: true,
            spacing: Some(spacing(Some(120), Some(120), Some(240))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        &rpr(&RPr {
            size_half: Some(small),
            ..RPr::default()
        }),
    ));
    s.push_str(&style(
        "Figure",
        "Figure",
        Some("Normal"),
        Some("Caption"),
        &ppr(&PPr {
            spacing: Some(spacing(Some(120), Some(60), Some(240))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        "",
    ));
    s.push_str(&style(
        "Code",
        "Code",
        Some("Normal"),
        None,
        &ppr(&PPr {
            shd: Some("F2F2F2".into()),
            spacing: Some(single.clone()),
            ind: Some(ind(284, 0, 0, 0)),
            jc: Some("left".into()),
            ..PPr::default()
        }),
        &rpr(&RPr {
            font: Some(p.font.mono.clone()),
            size_half: Some(pt_to_half(p.font.mono_pt())),
            ..RPr::default()
        }),
    ));
    s.push_str(&style(
        "Quote",
        "Quote",
        Some("Normal"),
        None,
        &ppr(&PPr {
            ind: Some(ind(709, 0, 0, 709)),
            ..PPr::default()
        }),
        &rpr(&RPr {
            italic: true,
            ..RPr::default()
        }),
    ));
    s.push_str(&style(
        "ListParagraph",
        "List Paragraph",
        Some("Normal"),
        None,
        &ppr(&PPr {
            ind: Some(ind(567, 340, 0, 0)),
            jc: Some(p.para.align.val().into()),
            ..PPr::default()
        }),
        "",
    ));
    s.push_str(&style(
        "TableText",
        "Table Text",
        Some("Normal"),
        None,
        &ppr(&PPr {
            spacing: Some(spacing(Some(40), Some(40), Some(240))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("left".into()),
            ..PPr::default()
        }),
        &rpr(&RPr {
            size_half: Some(pt_to_half(p.table.font_size)),
            ..RPr::default()
        }),
    ));
    s.push_str(&style(
        "Bibliography",
        "Bibliography",
        Some("Normal"),
        None,
        &ppr(&PPr {
            spacing: Some(spacing(None, Some(120), Some(line))),
            ind: Some(ind(709, 709, 0, 0)),
            jc: Some("left".into()),
            ..PPr::default()
        }),
        "",
    ));
    s.push_str(&style(
        "Footer",
        "footer",
        Some("Normal"),
        None,
        &ppr(&PPr {
            spacing: Some(single.clone()),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        "",
    ));
    s.push_str(&style(
        "CoverTitle",
        "Cover Title",
        Some("Normal"),
        Some("CoverText"),
        &ppr(&PPr {
            spacing: Some(spacing(Some(240), Some(240), Some(360))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        &rpr(&RPr {
            bold: true,
            caps: true,
            size_half: Some(pt_to_half(p.font.size + 4.0)),
            ..RPr::default()
        }),
    ));
    s.push_str(&style(
        "CoverText",
        "Cover Text",
        Some("Normal"),
        None,
        &ppr(&PPr {
            spacing: Some(spacing(None, Some(60), Some(300))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        "",
    ));
    s.push_str(&style(
        "TOCHeading",
        "TOC Heading",
        Some("Normal"),
        Some("Normal"),
        &ppr(&PPr {
            keep_next: true,
            spacing: Some(spacing(None, Some(240), Some(line))),
            ind: Some(ind(0, 0, 0, 0)),
            jc: Some("center".into()),
            ..PPr::default()
        }),
        &rpr(&RPr {
            bold: true,
            size_half: Some(pt_to_half(p.headings.size_pt(1, p.font.size))),
            ..RPr::default()
        }),
    ));
    let text_w = p.text_width_twips();
    for lvl in 1..=4u32 {
        s.push_str(&style(
            &format!("TOC{lvl}"),
            &format!("toc {lvl}"),
            Some("Normal"),
            None,
            &ppr(&PPr {
                tabs: Some(format!(
                    "<w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{text_w}\"/>"
                )),
                spacing: Some(spacing(None, Some(60), Some(240))),
                ind: Some(ind((lvl - 1) * 284, 0, 0, 0)),
                jc: Some("left".into()),
                ..PPr::default()
            }),
            "",
        ));
    }
    s.push_str(&format!(
        "<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:basedOn w:val=\"DefaultParagraphFont\"/><w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/>{}</w:style>",
        rpr(&RPr {
            color: Some("0563C1".into()),
            underline: true,
            ..RPr::default()
        })
    ));
    s.push_str("</w:styles>");
    s
}

/// numId tetap: 1 judul bernomor, 2 butir. Daftar bernomor mulai dari 10.
pub fn numbering_xml(ordered: &[(u32, u64, u32)]) -> String {
    let mut s = String::from(XML_DECL);
    s.push_str(&format!("<w:numbering {NS}>"));
    // 0: judul bertingkat
    s.push_str("<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"multilevel\"/>");
    for (l, hind) in HEAD_IND.iter().enumerate().take(4) {
        let text: Vec<String> = (1..=l + 1).map(|n| format!("%{n}")).collect();
        s.push_str(&format!(
            "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:pStyle w:val=\"Heading{}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr>{}</w:pPr></w:lvl>",
            l + 1,
            text.join("."),
            ind(*hind, *hind, 0, 0)
        ));
    }
    s.push_str("</w:abstractNum>");
    // 1: butir
    s.push_str(
        "<w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>",
    );
    for l in 0..4u32 {
        let ch = if l % 2 == 0 { "\u{2022}" } else { "\u{2013}" };
        s.push_str(&format!(
            "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{ch}\"/><w:lvlJc w:val=\"left\"/><w:pPr>{}</w:pPr></w:lvl>",
            ind(list_left(l), 340, 0, 0)
        ));
    }
    s.push_str("</w:abstractNum>");
    // 2: bernomor
    s.push_str(
        "<w:abstractNum w:abstractNumId=\"2\"><w:multiLevelType w:val=\"hybridMultilevel\"/>",
    );
    for (l, fmt) in ["decimal", "lowerLetter", "lowerRoman", "decimal"]
        .iter()
        .enumerate()
    {
        s.push_str(&format!(
            "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{fmt}\"/><w:lvlText w:val=\"%{}.\"/><w:lvlJc w:val=\"left\"/><w:pPr>{}</w:pPr></w:lvl>",
            l + 1,
            ind(list_left(l as u32), 340, 0, 0)
        ));
    }
    s.push_str("</w:abstractNum>");
    s.push_str("<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>");
    s.push_str("<w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num>");
    for (id, start, ilvl) in ordered {
        s.push_str(&format!(
            "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"2\"/><w:lvlOverride w:ilvl=\"{ilvl}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride></w:num>"
        ));
    }
    s.push_str("</w:numbering>");
    s
}

/// Indent kiri butir daftar pada tingkat `l`.
pub fn list_left(l: u32) -> u32 {
    567 * (l + 1)
}

pub fn settings_xml(update_fields: bool) -> String {
    let mut s = String::from(XML_DECL);
    s.push_str(&format!(
        "<w:settings {NS}><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"709\"/><w:characterSpacingControl w:val=\"doNotCompress\"/>"
    ));
    if update_fields {
        s.push_str("<w:updateFields w:val=\"true\"/>");
    }
    s.push_str("<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>");
    s
}

pub fn footer_xml() -> String {
    format!(
        "{XML_DECL}<w:ftr {NS}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>"
    )
}

pub fn core_xml(title: &str, author: &str) -> String {
    format!(
        "{XML_DECL}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        esc(title),
        esc(author)
    )
}

pub fn root_rels() -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"
    )
}

pub fn content_types(png: bool, jpeg: bool) -> String {
    let mut s = format!(
        "{XML_DECL}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>"
    );
    if png {
        s.push_str("<Default Extension=\"png\" ContentType=\"image/png\"/>");
    }
    if jpeg {
        s.push_str("<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>");
    }
    let ov = |part: &str, ct: &str| {
        format!("<Override PartName=\"{part}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{ct}+xml\"/>")
    };
    s.push_str(&ov("/word/document.xml", "document.main"));
    s.push_str(&ov("/word/styles.xml", "styles"));
    s.push_str(&ov("/word/numbering.xml", "numbering"));
    s.push_str(&ov("/word/settings.xml", "settings"));
    s.push_str(&ov("/word/footer1.xml", "footer"));
    s.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>");
    s
}
