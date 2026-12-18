//! Tes end-to-end `kit make` dan `kit check`. Semua berkas sumber sintetis.

mod common;
use common::*;
use std::fs;

/// PNG 1x1 yang sah.
const PNG: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

const SUMBER: &str = r#"[handayani2021]
tipe = "buku"
penulis = ["Handayani, S.", "Sarwono, J."]
tahun = 2021
judul = "Manajemen Strategis"
penerbit = "Penerbit Contoh"
"#;

const GOOD: &str = r#"+++
title = "Laporan Contoh"
author = "Penulis Sintetis"
course = "Mata Kuliah Contoh"
date = "Desember 2026"
+++

# Pendahuluan

Teks pembuka merujuk @tab:hasil, @fig:peta dan @sec:metode [@handayani2021, hal. 4].

## Latar Belakang

- butir satu
- butir dua

# Metode {#sec:metode}

| Nama | Nilai |
|------|------:|
| A    |     1 |
| B    |     2 |

: Hasil uji {#tab:hasil}

![Peta lokasi](peta.png){#fig:peta width=60%}

# Penutup

Selesai.
"#;

fn project(w: &Work, md: &str) {
    fs::write(w.path("lap.md"), md).unwrap();
    fs::write(w.path("sumber.toml"), SUMBER).unwrap();
    fs::write(w.path("peta.png"), PNG).unwrap();
}

#[test]
fn make_then_check_is_clean_on_docx_and_markdown() {
    let w = Work::new("mc-clean");
    project(&w, GOOD);
    let o = w.kit(&["make", "lap.md"]).ok();
    assert_budget(&o);
    assert!(o.contains("lap.docx"), "{o}");
    let bytes = fs::read(w.path("lap.docx")).unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let c = w.kit(&["check", "lap.docx"]).ok();
    assert!(c.starts_with("check  lap.docx  ok"), "{c}");
    let c = w.kit(&["check", "lap.md"]).ok();
    assert!(c.starts_with("check  lap.md  ok"), "{c}");
    let c = w.kit(&["check", "lap.docx", "--profile", "umum"]).ok();
    assert!(c.contains("ok"), "{c}");
}

#[test]
fn peek_reads_back_what_make_wrote() {
    let w = Work::new("mc-peek");
    project(&w, GOOD);
    w.kit(&["make", "lap.md"]).ok();
    let p = w.kit(&["peek", "lap.docx"]).ok();
    for t in [
        "Pendahuluan",
        "Latar Belakang",
        "Metode",
        "Penutup",
        "Daftar Pustaka",
    ] {
        assert!(p.contains(t), "peek lacks {t}:\n{p}");
    }
    let f = w.kit(&["peek", "lap.docx", "--find", "Handayani"]).ok();
    assert!(f.contains("para"), "{f}");
}

#[test]
fn same_input_gives_identical_bytes() {
    let w = Work::new("mc-det");
    project(&w, GOOD);
    w.kit(&["make", "lap.md", "-o", "a.docx"]).ok();
    w.kit(&["make", "lap.md", "-o", "b.docx"]).ok();
    assert_eq!(
        fs::read(w.path("a.docx")).unwrap(),
        fs::read(w.path("b.docx")).unwrap()
    );
}

#[test]
fn make_refuses_overwrite_without_force() {
    let w = Work::new("mc-force");
    project(&w, GOOD);
    w.kit(&["make", "lap.md"]).ok();
    let before = fs::read(w.path("lap.docx")).unwrap();
    let r = w.kit(&["make", "lap.md"]);
    assert_eq!(r.code(), 1, "{}", r.err());
    assert!(r.err().contains("--force"), "{}", r.err());
    assert_eq!(before, fs::read(w.path("lap.docx")).unwrap());
    w.kit(&["make", "lap.md", "--force"]).ok();
    assert!(!w.dir().join("lap.docx.kit-tmp").exists());
}

#[test]
fn make_output_must_be_docx_and_source_must_exist() {
    let w = Work::new("mc-usage");
    project(&w, GOOD);
    assert_eq!(w.kit(&["make", "lap.md", "-o", "out.txt"]).code(), 1);
    assert_eq!(w.kit(&["make", "tidak-ada.md"]).code(), 2);
    assert_eq!(w.kit(&["make", "lap.md", "--profile", "nope"]).code(), 2);
    assert!(!w.path("lap.docx").exists());
}

#[test]
fn make_blocking_errors_exit_2_with_one_line_and_write_nothing() {
    let w = Work::new("mc-fatal");
    let md = "# Bab\n\nLihat @tab:hilang dan [@tidakada].\n\n![x](../luar.png){#fig:x}\n";
    project(&w, md);
    let r = w.kit(&["make", "lap.md"]);
    assert_eq!(r.code(), 2);
    let e = r.err();
    assert_eq!(e.trim().lines().count(), 1, "{e}");
    assert!(e.contains("lap.md:3 R1"), "{e}");
    assert!(e.contains("kit check lap.md"), "{e}");
    assert!(!w.path("lap.docx").exists());
}

#[test]
fn images_outside_the_source_folder_are_rejected() {
    let w = Work::new("mc-img");
    project(&w, "# Bab\n\n![x](../luar.png){#fig:x}\n");
    fs::write(w.dir().join("../luar.png"), PNG).ok();
    let r = w.kit(&["make", "lap.md"]);
    assert_eq!(r.code(), 2, "{}", r.out());
    assert!(r.err().contains("M1"), "{}", r.err());
    let _ = fs::remove_file(w.dir().join("../luar.png"));
}

#[test]
fn check_markdown_reports_seeded_problems() {
    let w = Work::new("mc-bad");
    let md = "# Pendahuluan\n\nIsi TODO di sini, lihat @tab:hilang.\n\n### Loncat\n\n| A | B |\n|---|---|\n| 1 |   |\n";
    project(&w, md);
    let r = w.kit(&["check", "lap.md"]);
    assert_eq!(r.code(), 2, "{}", r.err());
    let o = r.out();
    assert_budget(&o);
    let first = o.lines().next().unwrap();
    for rule in ["R1:1", "R3:1", "R4:1", "R6:1", "R7:1", "R8:1"] {
        assert!(first.contains(rule), "{first}");
    }
    assert!(o.contains("lap.md:3"), "{o}");
    assert!(o.contains("sumber.toml:handayani2021"), "{o}");
    golden("check_md_bad", &o);
}

#[test]
fn check_docx_reports_problems_that_make_only_warns_about() {
    let w = Work::new("mc-docx");
    let md = "# Bab\n\nSisa TODO.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nAkhir.\n";
    project(&w, md);
    w.kit(&["make", "lap.md"]).ok();
    let r = w.kit(&["check", "lap.docx"]);
    assert_eq!(r.code(), 2);
    let o = r.out();
    assert!(o.contains("R4") && o.contains("R7"), "{o}");
    assert!(o.contains("(sec 1)"), "{o}");
    golden("check_docx_bad", &o);
}

#[test]
fn check_profile_flags_format_drift() {
    let w = Work::new("mc-prof");
    project(&w, GOOD);
    w.kit(&["make", "lap.md"]).ok();
    let prof = "schema = 1\n[page]\nmargin_cm = { left = 2.0, top = 2.0, right = 2.0, bottom = 2.0 }\n[font]\nsize = 11\n";
    fs::write(w.path("lain.toml"), prof).unwrap();
    let r = w.kit(&["check", "lap.docx", "--profile", "lain.toml"]);
    assert_eq!(r.code(), 2);
    let o = r.out();
    assert!(o.contains("R5"), "{o}");
    assert!(o.contains("left margin is 4 cm, profile wants 2 cm"), "{o}");
    assert!(o.contains("size is 12 pt, profile wants 11 pt"), "{o}");
}

#[test]
fn check_facts_flags_inconsistent_numbers() {
    let w = Work::new("mc-facts");
    let md = "# Bab\n\nModal awal sebesar Rp6.217.500 dipakai.\n\nDi bagian lain modal awal Rp6.127.500 tertulis.\n";
    project(&w, md);
    fs::write(
        w.path("facts.toml"),
        "schema = 1\n[[fakta]]\nnama = \"modal awal\"\nnilai = \"Rp6.217.500\"\n",
    )
    .unwrap();
    let r = w.kit(&["check", "lap.md", "--facts", "facts.toml"]);
    assert_eq!(r.code(), 2);
    let o = r.out();
    assert!(o.contains("R9") && o.contains("Rp6.127.500"), "{o}");
    assert!(!o.contains("lap.md:3  "), "line 3 is correct:\n{o}");
    // tanpa berkas fakta, R9 tidak berjalan
    assert!(w.kit(&["check", "lap.md"]).out().contains("R3"));
    assert!(!w.kit(&["check", "lap.md"]).out().contains("R9"));
}

#[test]
fn check_json_and_unsupported_input() {
    let w = Work::new("mc-json");
    project(&w, "# Bab\n\nTODO\n");
    let r = w.kit(&["check", "lap.md", "--json"]);
    assert_eq!(r.code(), 2);
    let v: serde_json::Value = serde_json::from_str(&r.out()).expect("json");
    assert_eq!(v["ok"], false);
    let rules: Vec<&str> = v["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["rule"].as_str().unwrap())
        .collect();
    assert!(rules.contains(&"R3") && rules.contains(&"R4"), "{rules:?}");
    fs::write(w.path("x.txt"), "x").unwrap();
    assert_eq!(w.kit(&["check", "x.txt"]).code(), 2);
    fs::write(w.path("rusak.docx"), "bukan zip").unwrap();
    assert_eq!(w.kit(&["check", "rusak.docx"]).code(), 2);
    assert_eq!(w.kit(&["check", "tidak-ada.docx"]).code(), 2);
}

#[test]
fn check_many_findings_stay_within_budget() {
    let w = Work::new("mc-many");
    let mut md = String::from("# Bab\n\n");
    for i in 0..80 {
        md.push_str(&format!("Paragraf {i} masih TODO.\n\n"));
    }
    project(&w, &md);
    let r = w.kit(&["check", "lap.md"]);
    assert_eq!(r.code(), 2);
    let o = r.out();
    assert_budget(&o);
    assert!(o.contains(".kit-out"), "{o}");
    let full = w.kit(&["check", "lap.md", "--full"]);
    assert_eq!(full.code(), 2);
    assert!(full.out().lines().count() > 40);
}

#[test]
fn guide_covers_make_and_check() {
    let w = Work::new("mc-guide");
    let main = w.kit(&["guide"]).ok();
    assert!(main.contains("make") && main.contains("check"), "{main}");
    assert_budget(&main);
    let mk = w.kit(&["guide", "make"]).ok();
    assert_budget(&mk);
    for t in [
        "+++",
        "{#tab:id}",
        "@fig:id",
        "[@key]",
        "--profile",
        "--force",
        "sumber.toml",
    ] {
        assert!(mk.contains(t), "guide make lacks {t}:\n{mk}");
    }
    let ck = w.kit(&["guide", "check"]).ok();
    assert_budget(&ck);
    for r in [
        "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "--facts",
    ] {
        assert!(ck.contains(r), "guide check lacks {r}:\n{ck}");
    }
}

// ---------------------------------------------------------------- bentuk OOXML

const RICH: &str = r#"+++
title = "Laporan Lengkap"
author = "Penulis Sintetis"
course = "Mata Kuliah"
date = "Desember 2026"
[cover]
kelompok = "Contoh"
+++

# Bab Satu {#sec:satu}

Paragraf dengan **tebal**, *miring*, ~~coret~~, `kode`, [tautan](https://example.org) dan @sec:dua.

> Kutipan blok.

1. langkah satu
2. langkah dua
   - bersarang

```rust
fn main() {}
```

| Kiri | Tengah | Kanan |
|:-----|:------:|------:|
| a    | b      | c     |

: Tabel selaras {#tab:sel}

<!-- pagebreak -->

## Bagian {#sec:dua}

![Gambar](peta.png){#fig:g width=50%}

Lihat @tab:sel dan @fig:g [@handayani2021].

# Lampiran {.unnumbered}

Selesai.
"#;

fn read_part(docx: &std::path::Path, name: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(fs::File::open(docx).unwrap()).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut s = String::new();
    std::io::Read::read_to_string(&mut f, &mut s).unwrap();
    Some(s)
}

fn part_names(docx: &std::path::Path) -> Vec<String> {
    let mut z = zip::ZipArchive::new(fs::File::open(docx).unwrap()).unwrap();
    (0..z.len())
        .map(|i| z.by_index(i).unwrap().name().unwrap().to_string())
        .collect()
}

/// Pecah XML menjadi (nama lokal, kind, kedalaman); gagal bila tag tidak seimbang.
fn tags(xml: &str) -> Vec<(String, char, usize)> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let b = xml.as_bytes();
    let mut i = 0;
    while let Some(p) = xml[i..].find('<') {
        let s = i + p;
        let e = s + xml[s..].find('>').expect("unterminated tag");
        let inner = &xml[s + 1..e];
        i = e + 1;
        if inner.starts_with('?') || inner.starts_with('!') {
            continue;
        }
        let local = |t: &str| -> String {
            let n = t
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap();
            n.rsplit(':').next().unwrap().to_string()
        };
        if let Some(close) = inner.strip_prefix('/') {
            let name = local(close);
            assert_eq!(
                stack.pop().as_deref(),
                Some(name.as_str()),
                "unbalanced </{name}>"
            );
            out.push((name, 'e', stack.len()));
        } else if inner.ends_with('/') {
            out.push((local(inner), 'o', stack.len()));
        } else {
            let name = local(inner);
            out.push((name.clone(), 's', stack.len()));
            stack.push(name);
        }
    }
    let _ = b;
    assert!(stack.is_empty(), "unclosed tags: {stack:?}");
    out
}

const PPR: &[&str] = &[
    "pStyle",
    "keepNext",
    "keepLines",
    "pageBreakBefore",
    "framePr",
    "widowControl",
    "numPr",
    "suppressLineNumbers",
    "pBdr",
    "shd",
    "tabs",
    "suppressAutoHyphens",
    "kinsoku",
    "wordWrap",
    "overflowPunct",
    "topLinePunct",
    "autoSpaceDE",
    "autoSpaceDN",
    "bidi",
    "adjustRightInd",
    "snapToGrid",
    "spacing",
    "ind",
    "contextualSpacing",
    "mirrorIndents",
    "suppressOverlap",
    "jc",
    "textDirection",
    "textAlignment",
    "textboxTightWrap",
    "outlineLvl",
    "divId",
    "cnfStyle",
    "rPr",
    "sectPr",
    "pPrChange",
];
const RPR: &[&str] = &[
    "rStyle",
    "rFonts",
    "b",
    "bCs",
    "i",
    "iCs",
    "caps",
    "smallCaps",
    "strike",
    "dstrike",
    "outline",
    "shadow",
    "emboss",
    "imprint",
    "noProof",
    "snapToGrid",
    "vanish",
    "webHidden",
    "color",
    "spacing",
    "w",
    "kern",
    "position",
    "sz",
    "szCs",
    "highlight",
    "u",
    "effect",
    "bdr",
    "shd",
    "fitText",
    "vertAlign",
    "rtl",
    "cs",
    "em",
    "lang",
    "eastAsianLayout",
    "specVanish",
    "oMath",
];
const SECT: &[&str] = &[
    "headerReference",
    "footerReference",
    "footnotePr",
    "endnotePr",
    "type",
    "pgSz",
    "pgMar",
    "paperSrc",
    "pgBorders",
    "lnNumType",
    "pgNumType",
    "cols",
    "formProt",
    "vAlign",
    "noEndnote",
    "titlePg",
    "textDirection",
    "bidi",
    "rtlGutter",
    "docGrid",
];
const TBLPR: &[&str] = &[
    "tblStyle",
    "tblpPr",
    "tblOverlap",
    "bidiVisual",
    "tblStyleRowBandSize",
    "tblStyleColBandSize",
    "tblW",
    "jc",
    "tblCellSpacing",
    "tblInd",
    "tblBorders",
    "shd",
    "tblLayout",
    "tblCellMar",
    "tblLook",
];
const TCPR: &[&str] = &[
    "cnfStyle",
    "tcW",
    "gridSpan",
    "hMerge",
    "vMerge",
    "tcBorders",
    "shd",
    "noWrap",
    "tcMar",
    "textDirection",
    "tcFitText",
    "vAlign",
    "hideMark",
];
const STYLE: &[&str] = &[
    "name",
    "aliases",
    "basedOn",
    "next",
    "link",
    "autoRedefine",
    "hidden",
    "uiPriority",
    "semiHidden",
    "unhideWhenUsed",
    "qFormat",
    "locked",
    "personal",
    "personalCompose",
    "personalReply",
    "rsid",
    "pPr",
    "rPr",
    "tblPr",
    "trPr",
    "tcPr",
    "tblStylePr",
];

/// Anak langsung setiap `parent` harus muncul menurut urutan skema.
fn assert_child_order(part: &str, xml: &str, parent: &str, order: &[&str]) -> usize {
    let t = tags(xml);
    let mut n = 0;
    for (i, (name, kind, depth)) in t.iter().enumerate() {
        if name != parent || *kind == 'e' {
            continue;
        }
        if *kind == 'o' {
            continue;
        }
        n += 1;
        let mut last: Option<usize> = None;
        for (cn, ck, cd) in &t[i + 1..] {
            if *cd <= *depth {
                break;
            }
            if *cd != depth + 1 || *ck == 'e' {
                continue;
            }
            let idx = order
                .iter()
                .position(|o| o == cn)
                .unwrap_or_else(|| panic!("{part}: <{cn}> not allowed in <{parent}>"));
            if let Some(l) = last {
                assert!(idx >= l, "{part}: <{cn}> out of order in <{parent}>");
            }
            last = Some(idx);
        }
    }
    n
}

#[test]
fn generated_parts_are_balanced_ordered_and_linked() {
    let w = Work::new("mc-shape");
    project(&w, RICH);
    w.kit(&["make", "lap.md"]).ok();
    let docx = w.path("lap.docx");
    let names = part_names(&docx);
    for need in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/styles.xml",
        "word/numbering.xml",
        "word/settings.xml",
        "word/_rels/document.xml.rels",
        "docProps/core.xml",
    ] {
        assert!(
            names.iter().any(|n| n == need),
            "missing part {need}: {names:?}"
        );
    }
    let xml_parts: Vec<&String> = names
        .iter()
        .filter(|n| n.ends_with(".xml") || n.ends_with(".rels"))
        .collect();
    let mut seen: std::collections::HashMap<&str, usize> = Default::default();
    for n in xml_parts {
        let x = read_part(&docx, n).unwrap();
        let _ = tags(&x); // seimbang
        for (parent, order) in [
            ("pPr", PPR),
            ("rPr", RPR),
            ("sectPr", SECT),
            ("tblPr", TBLPR),
            ("tcPr", TCPR),
            ("style", STYLE),
        ] {
            *seen.entry(parent).or_default() += assert_child_order(n, &x, parent, order);
        }
    }
    for parent in ["pPr", "rPr", "sectPr", "tblPr", "tcPr", "style"] {
        assert!(
            seen.get(parent).copied().unwrap_or(0) > 0,
            "no <{parent}> examined: {seen:?}"
        );
    }
    // Setiap target relasi ada, dan setiap bagian punya tipe konten.
    let rels = read_part(&docx, "word/_rels/document.xml.rels").unwrap();
    for part in rels.split("Target=\"").skip(1) {
        let target = part.split('"').next().unwrap();
        if target.starts_with("http") || target.starts_with("mailto") {
            continue;
        }
        let full = format!("word/{target}");
        assert!(names.contains(&full), "relationship target missing: {full}");
    }
    let ct = read_part(&docx, "[Content_Types].xml").unwrap();
    assert!(ct.contains("/word/document.xml"), "{ct}");
    assert!(ct.contains("png"), "{ct}");
    // Bookmark unik dan setiap REF punya target.
    let doc = read_part(&docx, "word/document.xml").unwrap();
    let marks: Vec<&str> = doc
        .split("<w:bookmarkStart ")
        .skip(1)
        .filter_map(|s| s.split("w:name=\"").nth(1)?.split('"').next())
        .collect();
    let uniq: std::collections::HashSet<&&str> = marks.iter().collect();
    assert_eq!(marks.len(), uniq.len(), "duplicate bookmarks: {marks:?}");
    for r in doc.split(" REF ").skip(1) {
        let target = r.split_whitespace().next().unwrap();
        assert!(marks.contains(&target), "REF to unknown bookmark {target}");
    }
    // Dokumen kaya ini tetap bersih di `check`.
    let c = w.kit(&["check", "lap.docx"]);
    assert_eq!(c.code(), 0, "{}", c.out());
    let c = w.kit(&["check", "lap.md"]);
    assert_eq!(c.code(), 0, "{}", c.out());
}

#[test]
fn short_code_blocks_stay_together_and_long_ones_flow() {
    let w = Work::new("mc-code");
    let long: String = (0..50).map(|i| format!("linea {i}\n")).collect();
    let md = format!("# Bab\n\n```\nA\n /\nB\n```\n\n```\n{long}```\n");
    project(&w, &md);
    w.kit(&["make", "lap.md"]).ok();
    let doc = read_part(&w.path("lap.docx"), "word/document.xml").unwrap();
    let flags: Vec<bool> = doc
        .split("<w:p>")
        .filter(|p| p.contains("w:pStyle w:val=\"Code\""))
        .map(|p| p.contains("<w:keepNext/>"))
        .collect();
    assert_eq!(flags.len(), 3 + 50, "{flags:?}");
    assert_eq!(
        &flags[..3],
        &[true, true, false],
        "short block: keep together"
    );
    assert!(
        flags[3..].iter().all(|k| !k),
        "long block must not chain keepNext"
    );
}
