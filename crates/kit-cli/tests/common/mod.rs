//! Helper tes: menjalankan binary `kit` dan membangun fixture sintetis (zip, OOXML, PDF).
#![allow(dead_code)]

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// Folder kerja sementara per tes; dihapus saat dibuang.
pub struct Work(PathBuf);

impl Work {
    pub fn new(name: &str) -> Work {
        let dir = std::env::temp_dir().join(format!("kit-peek-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir work");
        Work(dir)
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    /// Jalankan `kit` dengan folder kerja ini sebagai working directory.
    pub fn kit(&self, args: &[&str]) -> Run {
        let o = Command::new(env!("CARGO_BIN_EXE_kit"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run kit");
        Run(o)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Run(pub Output);

impl Run {
    pub fn code(&self) -> i32 {
        self.0.status.code().unwrap_or(-1)
    }
    pub fn out(&self) -> String {
        String::from_utf8_lossy(&self.0.stdout).into_owned()
    }
    pub fn err(&self) -> String {
        String::from_utf8_lossy(&self.0.stderr).into_owned()
    }
    /// Keluaran sukses (exit 0), selain itu tes gagal dengan pesan galat.
    pub fn ok(&self) -> String {
        assert_eq!(self.code(), 0, "stderr: {}", self.err());
        self.out()
    }
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// Keluaran harus muat anggaran: <= 40 baris dan <= 2 KB.
pub fn assert_budget(s: &str) {
    assert!(s.lines().count() <= 40, "too many lines:\n{s}");
    assert!(s.len() <= 2048, "too many bytes ({}):\n{s}", s.len());
}

/// Bandingkan dengan `tests/golden/<name>.txt` (tanpa baris pertama). `KIT_BLESS=1` menulis ulang.
pub fn golden(name: &str, actual: &str) {
    let body: String = actual.lines().skip(1).map(|l| format!("{l}\n")).collect();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(format!("{name}.txt"));
    if std::env::var_os("KIT_BLESS").is_some() {
        fs::write(&path, &body).expect("write golden");
        return;
    }
    let want = fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing golden {}; run with KIT_BLESS=1", path.display()));
    assert_eq!(body, want, "golden {name} differs (KIT_BLESS=1 to update)");
}

// ------------------------------------------------------------------ zip

pub fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut z = ZipWriter::new(File::create(path).expect("create zip"));
    let opt = SimpleFileOptions::default();
    for (name, data) in files {
        z.start_file(*name, opt).expect("start_file");
        z.write_all(data).expect("write");
    }
    z.finish().expect("finish");
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

const CT_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#;

fn rels(items: &[(&str, &str, &str)]) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for (id, ty, target) in items {
        s.push_str(&format!(
            r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{ty}" Target="{target}"/>"#
        ));
    }
    s.push_str("</Relationships>");
    s
}

// ----------------------------------------------------------------- docx

pub enum Block<'a> {
    H(u8, &'a str),
    P(&'a str),
    Table,
}

pub fn docx(path: &Path, title: Option<&str>, blocks: &[Block]) {
    let mut body = String::new();
    for b in blocks {
        match b {
            Block::H(n, t) => body.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Heading{n}"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#,
                esc(t)
            )),
            Block::P(t) => body.push_str(&format!(
                r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                esc(t)
            )),
            Block::Table => body.push_str(
                r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            ),
        }
    }
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1417" w:bottom="1417" w:left="1417" w:header="708" w:footer="708"/></w:sectPr></w:body></w:document>"#
    );
    let mut styles = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    );
    for n in 1..=3 {
        styles.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr></w:style>"#,
            n - 1
        ));
    }
    styles.push_str("</w:styles>");
    let core = title.map(|t| {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
            esc(t)
        )
    });
    let content_types = format!(
        r#"{CT_HEAD}<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#
    );
    let root = rels(&[("rId1", "officeDocument", "word/document.xml")]);
    let doc_rels = rels(&[("rId1", "styles", "styles.xml")]);
    let mut files: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ];
    if let Some(c) = &core {
        files.push(("docProps/core.xml", c.as_bytes()));
    }
    write_zip(path, &files);
}

// ----------------------------------------------------------------- xlsx

pub enum Cell<'a> {
    S(&'a str),
    N(f64),
}

/// Satu sheet: baris demi baris; teks lewat sharedStrings agar jalur itu ikut teruji.
pub fn xlsx(path: &Path, sheets: &[(&str, Vec<Vec<Cell>>)]) {
    xlsx_with(path, sheets, true);
}

/// `dimension=false` meniru penulis yang tidak mengisi `<dimension>`.
pub fn xlsx_with(path: &Path, sheets: &[(&str, Vec<Vec<Cell>>)], dimension: bool) {
    let mut shared: Vec<String> = Vec::new();
    let mut sheet_xml: Vec<String> = Vec::new();
    for (_, rows) in sheets {
        let mut x = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        );
        if dimension {
            let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let last = char::from(b'A' + (cols - 1) as u8);
            x.push_str(&format!(
                r#"<dimension ref="A1:{last}{}"/>"#,
                rows.len().max(1)
            ));
        }
        x.push_str("<sheetData>");
        for (r, row) in rows.iter().enumerate() {
            x.push_str(&format!(r#"<row r="{}">"#, r + 1));
            for (c, cell) in row.iter().enumerate() {
                let col = char::from(b'A' + c as u8);
                let at = format!("{col}{}", r + 1);
                match cell {
                    Cell::S(s) => {
                        let idx = shared.iter().position(|x| x == s).unwrap_or_else(|| {
                            shared.push((*s).to_string());
                            shared.len() - 1
                        });
                        x.push_str(&format!(r#"<c r="{at}" t="s"><v>{idx}</v></c>"#));
                    }
                    Cell::N(n) => x.push_str(&format!(r#"<c r="{at}"><v>{n}</v></c>"#)),
                }
            }
            x.push_str("</row>");
        }
        x.push_str("</sheetData></worksheet>");
        sheet_xml.push(x);
    }
    let mut sst = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="{0}" uniqueCount="{0}">"#,
        shared.len()
    );
    for s in &shared {
        sst.push_str(&format!("<si><t>{}</t></si>", esc(s)));
    }
    sst.push_str("</sst>");

    let mut wb = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    let mut wb_rels = vec![(
        "rIdSS".to_string(),
        "sharedStrings",
        "sharedStrings.xml".to_string(),
    )];
    let mut ct = format!(
        r#"{CT_HEAD}<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#
    );
    for (i, (name, _)) in sheets.iter().enumerate() {
        wb.push_str(&format!(
            r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
            esc(name),
            i + 1,
            i + 1
        ));
        wb_rels.push((
            format!("rId{}", i + 1),
            "worksheet",
            format!("worksheets/sheet{}.xml", i + 1),
        ));
        ct.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
            i + 1
        ));
    }
    wb.push_str("</sheets></workbook>");
    ct.push_str("</Types>");
    let wb_rel_items: Vec<(&str, &str, &str)> = wb_rels
        .iter()
        .map(|(a, b, c)| (a.as_str(), *b, c.as_str()))
        .collect();
    let wb_rels_xml = rels(&wb_rel_items);
    let root = rels(&[("rId1", "officeDocument", "xl/workbook.xml")]);

    let names: Vec<String> = (1..=sheets.len())
        .map(|i| format!("xl/worksheets/sheet{i}.xml"))
        .collect();
    let mut files: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", wb.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels_xml.as_bytes()),
        ("xl/sharedStrings.xml", sst.as_bytes()),
    ];
    for (n, x) in names.iter().zip(&sheet_xml) {
        files.push((n.as_str(), x.as_bytes()));
    }
    write_zip(path, &files);
}

// ----------------------------------------------------------------- pptx

/// Tiap slide: (judul, isi teks lain).
pub fn pptx(path: &Path, slides: &[(&str, &[&str])]) {
    let mut pres = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst>"#,
    );
    let mut pres_rels: Vec<(String, String)> = Vec::new();
    let mut slide_xml: Vec<String> = Vec::new();
    for (i, (title, body)) in slides.iter().enumerate() {
        pres.push_str(&format!(
            r#"<p:sldId id="{}" r:id="rId{}"/>"#,
            256 + i,
            i + 1
        ));
        pres_rels.push((
            format!("rId{}", i + 1),
            format!("slides/slide{}.xml", i + 1),
        ));
        let mut x = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>"#,
            esc(title)
        );
        for line in *body {
            x.push_str(&format!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Body"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>"#,
                esc(line)
            ));
        }
        x.push_str("</p:spTree></p:cSld></p:sld>");
        slide_xml.push(x);
    }
    pres.push_str("</p:sldIdLst></p:presentation>");
    let items: Vec<(&str, &str, &str)> = pres_rels
        .iter()
        .map(|(a, b)| (a.as_str(), "slide", b.as_str()))
        .collect();
    let pres_rels_xml = rels(&items);
    let root = rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]);
    let ct = format!(r#"{CT_HEAD}</Types>"#);
    let names: Vec<String> = (1..=slides.len())
        .map(|i| format!("ppt/slides/slide{i}.xml"))
        .collect();
    let mut files: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("ppt/presentation.xml", pres.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", pres_rels_xml.as_bytes()),
    ];
    for (n, x) in names.iter().zip(&slide_xml) {
        files.push((n.as_str(), x.as_bytes()));
    }
    write_zip(path, &files);
}

// ------------------------------------------------------------------ pdf

pub struct PdfPage<'a> {
    /// (ukuran font, teks) dari atas ke bawah.
    pub lines: Vec<(f32, &'a str)>,
    /// Halaman berisi satu gambar (tanpa teks) seperti hasil pindai.
    pub image: bool,
}

fn pdf_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

/// PDF minimal tetapi sah: font Helvetica, xref dihitung dengan benar.
pub fn pdf_bytes(title: Option<&str>, pages: &[PdfPage]) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = Vec::new();
    // 1 katalog, 2 daftar halaman, 3 font, 4 info, lalu pasangan (halaman, isi) [+ gambar]
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 5 + i * 3))
        .collect();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objs.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
    );
    objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objs.push(match title {
        Some(t) => format!("<< /Title ({}) >>", pdf_escape(t)).into_bytes(),
        None => b"<< >>".to_vec(),
    });
    for (i, p) in pages.iter().enumerate() {
        let page_id = 5 + i * 3;
        let content_id = page_id + 1;
        let image_id = page_id + 2;
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {content_id} 0 R \
                 /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 {image_id} 0 R >> >> >>"
            )
            .into_bytes(),
        );
        let mut c = String::new();
        let mut y = 780.0f32;
        for (size, text) in &p.lines {
            if *size > 13.0 {
                y -= 14.0;
            }
            c.push_str(&format!(
                "BT /F1 {size} Tf 72 {y} Td ({}) Tj ET\n",
                pdf_escape(text)
            ));
            y -= size * 1.7;
        }
        if p.image {
            c.push_str("q 450 0 0 600 72 100 cm /Im1 Do Q\n");
        }
        objs.push(format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()).into_bytes());
        objs.push(
            b"<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray \
              /BitsPerComponent 8 /Length 1 >>\nstream\n\xff\nendstream"
                .to_vec(),
        );
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

pub fn pdf(path: &Path, title: Option<&str>, pages: &[PdfPage]) {
    fs::write(path, pdf_bytes(title, pages)).expect("write pdf");
}

pub fn text_page<'a>(lines: &[(f32, &'a str)]) -> PdfPage<'a> {
    PdfPage {
        lines: lines.to_vec(),
        image: false,
    }
}
