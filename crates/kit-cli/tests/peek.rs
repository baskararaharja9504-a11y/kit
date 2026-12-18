//! Tes uji-ujung `kit peek` untuk semua tipe di DESIGN.md bagian 4, memakai fixture sintetis.

mod common;

use common::*;
use std::fs;
use std::path::PathBuf;

fn body(n: usize, page: usize) -> (f32, String) {
    (
        11.0,
        format!("Isi paragraf {n} halaman {page} membahas bandwidth dan latensi jaringan."),
    )
}

/// PDF 3 halaman dengan judul 20pt, bab 16pt, subbab 14pt, badan 11pt.
fn report_pdf(w: &Work) -> PathBuf {
    let path = w.path("report.pdf");
    let mut p1: Vec<(f32, String)> = vec![
        (20.0, "Laporan Uji Peek".into()),
        (16.0, "1 Pendahuluan".into()),
    ];
    p1.extend((1..=6).map(|n| body(n, 1)));
    p1.push((14.0, "1.1 Latar Belakang".into()));
    p1.extend((7..=10).map(|n| body(n, 1)));
    let mut p2: Vec<(f32, String)> = vec![(16.0, "2 Metode".into())];
    p2.extend((1..=10).map(|n| body(n, 2)));
    let mut p3: Vec<(f32, String)> = vec![(16.0, "3 Hasil".into())];
    p3.extend((1..=5).map(|n| body(n, 3)));
    p3.push((
        11.0,
        "Nilai jitter tertinggi tercatat pada malam hari.".into(),
    ));
    p3.extend((7..=10).map(|n| body(n, 3)));
    let pages: Vec<PdfPage> = [&p1, &p2, &p3]
        .iter()
        .map(|p| PdfPage {
            lines: p.iter().map(|(s, t)| (*s, t.as_str())).collect(),
            image: false,
        })
        .collect();
    pdf(&path, Some("Laporan Uji Peek"), &pages);
    path
}

// ------------------------------------------------------------------ pdf

#[test]
fn pdf_summary_detects_headings_within_budget() {
    let w = Work::new("pdf-summary");
    report_pdf(&w);
    let out = w.kit(&["peek", "report.pdf"]).ok();
    assert_budget(&out);
    assert!(out.starts_with("pdf  report.pdf"), "{out}");
    assert!(out.contains("3 pages, text"), "{out}");
    for h in [
        "Laporan Uji Peek",
        "1 Pendahuluan",
        "1.1 Latar Belakang",
        "2 Metode",
        "3 Hasil",
    ] {
        assert!(out.contains(h), "missing heading {h}:\n{out}");
    }
    assert!(out.contains("p3  3 Hasil"), "{out}");
    golden("pdf_report", &out);
}

#[test]
fn pdf_scan_is_flagged_not_failed() {
    let w = Work::new("pdf-scan");
    pdf(
        &w.path("scan.pdf"),
        None,
        &[PdfPage {
            lines: vec![],
            image: true,
        }],
    );
    let out = w.kit(&["peek", "scan.pdf"]).ok();
    assert!(out.contains("1 page, scan"), "{out}");
    assert!(out.contains("OCR"), "{out}");
    golden("pdf_scan", &out);
}

#[test]
fn pdf_page_slice_and_range_errors() {
    let w = Work::new("pdf-page");
    report_pdf(&w);
    let out = w.kit(&["peek", "report.pdf", "--page", "2"]).ok();
    assert!(out.contains("2 Metode"), "{out}");
    assert!(!out.contains("3 Hasil"), "{out}");
    let two = w.kit(&["peek", "report.pdf", "--page", "2-3"]).ok();
    assert!(two.contains("2 Metode") && two.contains("3 Hasil"), "{two}");
    assert_budget(&two);

    let r = w.kit(&["peek", "report.pdf", "--page", "9"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().contains("out of range"), "{}", r.err());
    assert_eq!(w.kit(&["peek", "report.pdf", "--page", "3-2"]).code(), 1);
    assert_eq!(w.kit(&["peek", "report.pdf", "--page", "x"]).code(), 1);
}

#[test]
fn pdf_find_reports_page_and_line() {
    let w = Work::new("pdf-find");
    report_pdf(&w);
    let out = w.kit(&["peek", "report.pdf", "--find", "JITTER"]).ok();
    assert!(out.contains("1 hit"), "{out}");
    assert!(out.contains("p3:"), "{out}");
    assert!(out.contains("malam hari"), "{out}");
    let re = w
        .kit(&["peek", "report.pdf", "--find", "jit+er", "--re"])
        .ok();
    assert!(re.contains("p3:"), "{re}");
    let none = w
        .kit(&["peek", "report.pdf", "--find", "tidak-ada-di-sini"])
        .ok();
    assert!(none.contains("no match"), "{none}");
    // regex tidak sah adalah galat argumen (exit 1), satu baris, bukan panic
    let bad = w.kit(&["peek", "report.pdf", "--find", "(", "--re"]);
    assert_eq!(bad.code(), 1, "{}", bad.err());
    assert_eq!(bad.err().lines().count(), 1, "{}", bad.err());
    assert!(bad.err().starts_with("error: bad regex: "), "{}", bad.err());
}

/// Regresi: font monospace Chrome/Skia (`/DW 0`, `/W [0 97 600.1]`) membuat `pdf-extract` 0.12
/// menyisipkan spasi di antara tiap huruf, sehingga `--find read_excel` tidak menemukan apa pun.
#[test]
fn pdf_monospace_cid_font_text_is_not_letterspaced() {
    let w = Work::new("pdf-mono");
    fs::copy(fixture("mono-code.pdf"), w.path("mono-code.pdf")).unwrap();
    let hit = w
        .kit(&["peek", "mono-code.pdf", "--find", "read_excel"])
        .ok();
    assert!(hit.contains("1 hit"), "{hit}");
    assert!(
        hit.contains("pd.read_excel(nama_file, sheet_name='contoh')"),
        "{hit}"
    );
    let page = w.kit(&["peek", "mono-code.pdf", "--page", "1"]).ok();
    assert!(
        page.contains("print('Ukuran data:', df_contoh.shape)"),
        "{page}"
    );
    assert!(!page.contains("p r i n t"), "letter-spaced text:\n{page}");
}

/// Regresi: PDF cetak notebook punya dua kelas teks isi (kode kecil, markdown sedang); paragraf
/// markdown tidak boleh dianggap heading.
#[test]
fn pdf_with_two_body_font_classes_lists_only_real_headings() {
    let w = Work::new("pdf-two-body");
    let mut lines: Vec<(f32, String)> = vec![(14.0, "1. Membaca dataset".into())];
    for i in 0..12 {
        lines.push((
            6.5,
            format!("df_{i} = pd.read_excel(nama_file, sheet_name='contoh_{i}')"),
        ));
    }
    for i in 0..8 {
        lines.push((
            8.0,
            format!("Paragraf penjelasan nomor {i} membahas hasil pembacaan data contoh."),
        ));
    }
    lines.push((12.0, "2. Membersihkan data".into()));
    let page = PdfPage {
        lines: lines.iter().map(|(s, t)| (*s, t.as_str())).collect(),
        image: false,
    };
    pdf(&w.path("nb.pdf"), None, &[page]);
    let out = w.kit(&["peek", "nb.pdf"]).ok();
    assert!(out.contains("headings (2):"), "{out}");
    assert!(
        out.contains("1. Membaca dataset") && out.contains("2. Membersihkan data"),
        "{out}"
    );
    assert!(!out.contains("Paragraf penjelasan\n"), "{out}");
}

#[test]
fn pdf_encrypted_truncated_and_fake_exit_2() {
    let w = Work::new("pdf-bad");
    fs::copy(fixture("encrypted.pdf"), w.path("encrypted.pdf")).unwrap();
    let r = w.kit(&["peek", "encrypted.pdf"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().contains("password"), "{}", r.err());

    let good = pdf_bytes(None, &[text_page(&[(11.0, "halo dunia")])]);
    fs::write(w.path("truncated.pdf"), &good[..good.len() / 2]).unwrap();
    let r = w.kit(&["peek", "truncated.pdf"]);
    assert_eq!(r.code(), 2, "{}", r.err());
    assert!(r.err().starts_with("error: "), "{}", r.err());

    fs::write(w.path("fake.pdf"), "ini bukan pdf").unwrap();
    assert_eq!(w.kit(&["peek", "fake.pdf"]).code(), 2);
}

// ----------------------------------------------------------------- docx

fn report_docx(w: &Work) -> PathBuf {
    let path = w.path("report.docx");
    docx(
        &path,
        Some("Laporan Uji Docx"),
        &[
            Block::H(1, "Pendahuluan"),
            Block::P("Paragraf pembuka tentang bandwidth."),
            Block::H(2, "Latar Belakang"),
            Block::P("Teks latar belakang dengan kata jitter di dalamnya."),
            Block::H(2, "Tujuan"),
            Block::P("Tujuan praktikum."),
            Block::H(1, "Metode"),
            Block::Table,
            Block::P("Isi metode."),
            Block::H(1, "Kesimpulan"),
            Block::P("Penutup."),
        ],
    );
    path
}

#[test]
fn docx_summary_has_heading_ids_and_layout() {
    let w = Work::new("docx-summary");
    report_docx(&w);
    let out = w.kit(&["peek", "report.docx"]).ok();
    assert_budget(&out);
    assert!(out.starts_with("docx  report.docx"), "{out}");
    assert!(out.contains("title: Laporan Uji Docx"), "{out}");
    assert!(out.contains("1 Pendahuluan"), "{out}");
    assert!(out.contains("1.1 Latar Belakang"), "{out}");
    assert!(out.contains("1.2 Tujuan"), "{out}");
    assert!(out.contains("2 Metode"), "{out}");
    assert!(out.contains("3 Kesimpulan"), "{out}");
    assert!(out.contains("tables 1"), "{out}");
    assert!(out.contains("Times New Roman"), "{out}");
    assert!(out.contains("A4"), "{out}");
    golden("docx_report", &out);
}

#[test]
fn docx_section_by_heading_id() {
    let w = Work::new("docx-section");
    report_docx(&w);
    let out = w.kit(&["peek", "report.docx", "--section", "1.1"]).ok();
    assert!(out.contains("Latar Belakang"), "{out}");
    assert!(out.contains("kata jitter"), "{out}");
    assert!(!out.contains("Tujuan praktikum"), "{out}");
    let r = w.kit(&["peek", "report.docx", "--section", "9.9"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().contains("try:"), "{}", r.err());
}

#[test]
fn docx_find_reports_paragraph_and_section() {
    let w = Work::new("docx-find");
    report_docx(&w);
    let out = w.kit(&["peek", "report.docx", "--find", "jitter"]).ok();
    assert!(out.contains("1 hit"), "{out}");
    assert!(out.contains("sec 1.1"), "{out}");
}

#[test]
fn docx_many_headings_overflow_to_file_and_full_prints_all() {
    let w = Work::new("docx-big");
    let titles: Vec<String> = (1..=120).map(|i| format!("Bab nomor {i}")).collect();
    let blocks: Vec<Block> = titles.iter().map(|t| Block::H(1, t.as_str())).collect();
    docx(&w.path("big.docx"), None, &blocks);
    let out = w.kit(&["peek", "big.docx"]).ok();
    assert_budget(&out);
    assert!(out.contains(".kit-out/peek-"), "{out}");
    let file = out
        .split_whitespace()
        .find(|t| t.starts_with(".kit-out/peek-"))
        .unwrap()
        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    let full = fs::read_to_string(w.path(file)).expect("overflow file");
    assert!(
        full.contains("Bab nomor 120"),
        "overflow file lacks last heading"
    );
    let all = w.kit(&["peek", "big.docx", "--full"]).ok();
    assert!(all.contains("Bab nomor 120"));
}

// ----------------------------------------------------------------- xlsx

fn sample_xlsx(w: &Work) -> PathBuf {
    let path = w.path("data.xlsx");
    xlsx(
        &path,
        &[
            (
                "Penjualan",
                vec![
                    vec![Cell::S("Produk"), Cell::S("Jumlah"), Cell::S("Harga")],
                    vec![Cell::S("Tenda"), Cell::N(3.0), Cell::N(150000.0)],
                    vec![Cell::S("Carrier"), Cell::N(5.0), Cell::N(120000.0)],
                    vec![Cell::S("Kompor"), Cell::N(2.0), Cell::N(30000.0)],
                ],
            ),
            (
                "Catatan",
                vec![vec![Cell::S("Judul")], vec![Cell::S("Sewa alat outdoor")]],
            ),
        ],
    );
    path
}

#[test]
fn xlsx_summary_lists_sheets_and_columns() {
    let w = Work::new("xlsx-summary");
    sample_xlsx(&w);
    let out = w.kit(&["peek", "data.xlsx"]).ok();
    assert_budget(&out);
    assert!(out.starts_with("xlsx  data.xlsx"), "{out}");
    assert!(
        out.contains("Penjualan") && out.contains("Catatan"),
        "{out}"
    );
    assert!(out.contains("Produk") && out.contains("Jumlah"), "{out}");
    assert!(out.contains("min 2 max 5"), "{out}");
    golden("xlsx_data", &out);
}

#[test]
fn xlsx_without_declared_dimension_shows_no_fake_range() {
    let w = Work::new("xlsx-nodim");
    xlsx_with(
        &w.path("nodim.xlsx"),
        &[(
            "Data",
            vec![
                vec![Cell::S("a"), Cell::S("b")],
                vec![Cell::N(1.0), Cell::N(2.0)],
            ],
        )],
        false,
    );
    let out = w.kit(&["peek", "nodim.xlsx"]).ok();
    assert!(!out.contains("A1:A1"), "{out}");
    assert!(out.contains("sheets: Data\n"), "{out}");
    assert!(out.contains("1 rows x 2 cols"), "{out}");
}

/// Irisan baris yang diminta eksplisit tidak boleh memotong sel panjang seperti pada ringkasan.
#[test]
fn xlsx_section_rows_show_long_cells_in_full() {
    let w = Work::new("xlsx-long");
    let note = "Deadline 23 Desember 2026 Jam 23.59 WIB, proyek disubmit di elearning dengan nama berkas sesuai ketentuan dosen.";
    xlsx(
        &w.path("note.xlsx"),
        &[(
            "Sheet1",
            vec![
                vec![Cell::S("Tema"), Cell::S("Catatan")],
                vec![Cell::S("A"), Cell::S(note)],
            ],
        )],
    );
    let rows = w.kit(&["peek", "note.xlsx", "--section", "2-2"]).ok();
    assert!(rows.contains(note), "long cell truncated:\n{rows}");
    let summary = w.kit(&["peek", "note.xlsx"]).ok();
    assert!(
        !summary.contains(note),
        "summary must keep sample cells short:\n{summary}"
    );
}

#[test]
fn xlsx_section_find_and_errors() {
    let w = Work::new("xlsx-slice");
    sample_xlsx(&w);
    let rows = w
        .kit(&["peek", "data.xlsx", "--section", "Penjualan:2-3"])
        .ok();
    assert!(rows.contains("Tenda") && rows.contains("Carrier"), "{rows}");
    assert!(!rows.contains("Kompor"), "{rows}");
    let by_number = w.kit(&["peek", "data.xlsx", "--section", "#2"]).ok();
    assert!(by_number.contains("Sewa alat outdoor"), "{by_number}");
    let hit = w.kit(&["peek", "data.xlsx", "--find", "kompor"]).ok();
    assert!(hit.contains("Penjualan!A4"), "{hit}");
    assert_eq!(
        w.kit(&["peek", "data.xlsx", "--section", "Tidak"]).code(),
        2
    );
    assert_eq!(
        w.kit(&["peek", "data.xlsx", "--section", "Penjualan:50-60"])
            .code(),
        2
    );
}

// ------------------------------------------------------------------ csv

#[test]
fn csv_summary_keeps_leading_zeros_and_detects_delimiter() {
    let w = Work::new("csv-summary");
    fs::copy(fixture("nilai.csv"), w.path("nilai.csv")).unwrap();
    let out = w.kit(&["peek", "nilai.csv"]).ok();
    assert_budget(&out);
    assert!(out.contains("delim ';'"), "{out}");
    assert!(out.contains("3 rows x 4 cols"), "{out}");
    assert!(out.contains("33% empty"), "{out}");
    assert!(out.contains("001 | Ani | 80.5"), "{out}");
    golden("csv_nilai", &out);
}

#[test]
fn csv_larger_than_scan_cap_reports_honest_row_counts() {
    let w = Work::new("csv-big");
    let mut text = String::from("id,nilai\n");
    for i in 1..=250_000 {
        text.push_str(&format!("{i},{}\n", i % 100));
    }
    fs::write(w.path("big.csv"), text).unwrap();
    let out = w.kit(&["peek", "big.csv"]).ok();
    assert_budget(&out);
    assert!(out.contains("+ rows x 2 cols"), "{out}");
    assert!(out.contains("stats from first 200000 rows"), "{out}");
    assert!(out.contains("~250001 lines in file"), "{out}");
    // irisan baris di luar batas pemindaian tetap bisa dibaca
    let tail = w
        .kit(&["peek", "big.csv", "--section", "249999-250001"])
        .ok();
    assert!(tail.contains("250000"), "{tail}");
}

#[test]
fn csv_section_find_and_range_error() {
    let w = Work::new("csv-slice");
    fs::copy(fixture("nilai.csv"), w.path("nilai.csv")).unwrap();
    let rows = w.kit(&["peek", "nilai.csv", "--section", "2-3"]).ok();
    assert!(
        rows.contains("Ani") && rows.contains("Budi") && !rows.contains("Citra"),
        "{rows}"
    );
    let hit = w.kit(&["peek", "nilai.csv", "--find", "citra"]).ok();
    assert!(hit.contains("B4"), "{hit}");
    let r = w.kit(&["peek", "nilai.csv", "--section", "99-100"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().contains("out of range"), "{}", r.err());
}

// ----------------------------------------------------------------- pptx

#[test]
fn pptx_summary_page_and_find() {
    let w = Work::new("pptx");
    pptx(
        &w.path("deck.pptx"),
        &[
            ("Deck Uji", &["Subjudul"]),
            ("Pengenalan QoS", &["Bandwidth", "Latensi", "Jitter"]),
            ("Penutup", &["Terima kasih"]),
        ],
    );
    let out = w.kit(&["peek", "deck.pptx"]).ok();
    assert_budget(&out);
    assert!(out.contains("3 slides"), "{out}");
    assert!(out.contains("Pengenalan QoS"), "{out}");
    golden("pptx_deck", &out);

    let s2 = w.kit(&["peek", "deck.pptx", "--page", "2"]).ok();
    assert!(
        s2.contains("Latensi") && !s2.contains("Terima kasih"),
        "{s2}"
    );
    let hit = w.kit(&["peek", "deck.pptx", "--find", "jitter"]).ok();
    assert!(hit.contains("s2:"), "{hit}");
    assert_eq!(w.kit(&["peek", "deck.pptx", "--page", "9"]).code(), 2);
    assert_eq!(w.kit(&["peek", "deck.pptx", "--section", "1"]).code(), 1);
}

// ----------------------------------------------------------------- ipynb

#[test]
fn ipynb_summary_section_and_find() {
    let w = Work::new("ipynb");
    fs::copy(fixture("notebook.ipynb"), w.path("nb.ipynb")).unwrap();
    let out = w.kit(&["peek", "nb.ipynb"]).ok();
    assert_budget(&out);
    assert!(out.contains("3 cells"), "{out}");
    assert!(out.contains("python3"), "{out}");
    assert!(out.contains("[out]"), "{out}");
    golden("ipynb_notebook", &out);

    let c2 = w.kit(&["peek", "nb.ipynb", "--section", "2"]).ok();
    assert!(c2.contains("read_excel") && c2.contains("output"), "{c2}");
    let hit = w.kit(&["peek", "nb.ipynb", "--find", "halo"]).ok();
    assert!(hit.contains("c3:"), "{hit}");
    assert_eq!(w.kit(&["peek", "nb.ipynb", "--section", "9"]).code(), 2);

    fs::write(w.path("rusak.ipynb"), "{ bukan json").unwrap();
    assert_eq!(w.kit(&["peek", "rusak.ipynb"]).code(), 2);
}

// ------------------------------------------------------------ zip / dir

fn project_files() -> Vec<(&'static str, &'static [u8])> {
    vec![
        (
            "demo/Cargo.toml",
            b"[package]\nname = \"demo\"\nversion = \"0.1.0\"\n".as_slice(),
        ),
        (
            "demo/src/main.rs",
            b"fn main() {\n    println!(\"hi\");\n}\n".as_slice(),
        ),
        ("demo/README.md", b"# Demo\nproyek contoh\n".as_slice()),
        (
            "demo/node_modules/x/index.js",
            b"module.exports = 1;\n".as_slice(),
        ),
        ("demo/.git/HEAD", b"ref: refs/heads/main\n".as_slice()),
    ]
}

#[test]
fn zip_summary_skips_vendor_dirs_and_reads_manifest() {
    let w = Work::new("zip");
    write_zip(&w.path("demo.zip"), &project_files());
    let out = w.kit(&["peek", "demo.zip"]).ok();
    assert_budget(&out);
    assert!(out.starts_with("zip  demo.zip"), "{out}");
    assert!(out.contains("Rust"), "{out}");
    assert!(
        !out.contains("JavaScript"),
        "node_modules must be skipped:\n{out}"
    );
    assert!(
        out.contains("skipped:") && out.contains("node_modules"),
        "{out}"
    );
    assert!(out.contains("Cargo.toml (demo 0.1.0)"), "{out}");
    assert!(out.contains("src/main.rs"), "{out}");
    assert!(out.contains("proyek contoh"), "{out}");
    golden("zip_demo", &out);

    let file = w
        .kit(&["peek", "demo.zip", "--section", "src/main.rs"])
        .ok();
    assert!(file.contains("println"), "{file}");
    let find = w.kit(&["peek", "demo.zip", "--find", "println"]).ok();
    assert!(find.contains("src/main.rs:2"), "{find}");
    assert_eq!(
        w.kit(&["peek", "demo.zip", "--section", "tidak/ada.rs"])
            .code(),
        2
    );
}

#[test]
fn directory_summary_matches_zip_and_does_not_follow_symlinks() {
    let w = Work::new("dir");
    for (name, data) in project_files() {
        let p = w.path(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc", w.path("demo/etc-link")).unwrap();
    let out = w.kit(&["peek", "demo"]).ok();
    assert_budget(&out);
    assert!(out.starts_with("dir  demo"), "{out}");
    assert!(out.contains("Rust") && !out.contains("JavaScript"), "{out}");
    assert!(!out.contains("passwd"), "{out}");
    let f = w.kit(&["peek", "demo", "--section", "../../etc/passwd"]);
    assert_eq!(f.code(), 2, "path escape must be refused: {}", f.out());
}

#[test]
fn zip_slip_names_are_ignored_and_reported() {
    let w = Work::new("zip-slip");
    write_zip(
        &w.path("evil.zip"),
        &[
            ("ok/main.py", b"print('ok')\n".as_slice()),
            ("../../outside.txt", b"nope".as_slice()),
            ("/abs/path.txt", b"nope".as_slice()),
        ],
    );
    let out = w.kit(&["peek", "evil.zip"]).ok();
    assert!(out.contains("unsafe paths"), "{out}");
    assert!(
        !out.contains("outside.txt") && !out.contains("abs/path"),
        "{out}"
    );
    assert!(!w.dir().parent().unwrap().join("outside.txt").exists());
    let r = w.kit(&["peek", "evil.zip", "--section", "../../outside.txt"]);
    assert_eq!(r.code(), 2);
}

#[test]
fn zip_with_suspicious_ratio_is_flagged_and_not_read() {
    let w = Work::new("zip-bomb");
    let zeros = vec![0u8; 12 << 20];
    write_zip(
        &w.path("bomb.zip"),
        &[
            ("data.txt", zeros.as_slice()),
            ("a.py", b"x = 1\n".as_slice()),
        ],
    );
    let out = w.kit(&["peek", "bomb.zip"]).ok();
    assert!(out.contains("compression ratio"), "{out}");
    assert!(out.contains("not read"), "{out}");
    assert_budget(&out);
}

#[test]
fn broken_zip_exits_2() {
    let w = Work::new("zip-bad");
    fs::write(w.path("x.zip"), "bukan zip").unwrap();
    assert_eq!(w.kit(&["peek", "x.zip"]).code(), 2);
    fs::write(w.path("x.docx"), "bukan docx").unwrap();
    assert_eq!(w.kit(&["peek", "x.docx"]).code(), 2);
    fs::write(w.path("x.xlsx"), "bukan xlsx").unwrap();
    assert_eq!(w.kit(&["peek", "x.xlsx"]).code(), 2);
}

// -------------------------------------------------------- umum: CLI, json

#[test]
fn usage_and_input_errors_have_distinct_exit_codes() {
    let w = Work::new("usage");
    fs::write(w.path("a.txt"), "x").unwrap();
    assert_eq!(w.kit(&["peek"]).code(), 1);
    assert_eq!(w.kit(&["peek", "a.txt", "--re"]).code(), 1);
    let both = w.kit(&["peek", "a.txt", "--find", "x", "--page", "1"]);
    assert_eq!(both.code(), 1);
    assert!(both.err().contains("only one of"), "{}", both.err());
    let r = w.kit(&["peek", "a.txt"]);
    assert_eq!(r.code(), 2);
    assert!(r.err().contains("unsupported file type"), "{}", r.err());
    let missing = w.kit(&["peek", "tidak-ada.pdf"]);
    assert_eq!(missing.code(), 2);
    assert!(missing.err().contains("no such file"), "{}", missing.err());
}

#[test]
fn page_on_docx_and_section_on_pdf_are_usage_errors() {
    let w = Work::new("opts");
    report_docx(&w);
    report_pdf(&w);
    assert_eq!(w.kit(&["peek", "report.docx", "--page", "1"]).code(), 1);
    assert_eq!(w.kit(&["peek", "report.pdf", "--section", "1"]).code(), 1);
}

#[test]
fn json_output_is_valid_and_overflow_json_stays_valid() {
    let w = Work::new("json");
    report_docx(&w);
    let out = w.kit(&["peek", "report.docx", "--json"]).ok();
    let v: serde_json::Value = serde_json::from_str(out.trim()).expect("valid json");
    assert_eq!(v["kind"], "docx");
    assert!(
        v["headings"].as_array().is_some_and(|h| h.len() == 5),
        "{v}"
    );

    let titles: Vec<String> = (1..=120).map(|i| format!("Bab nomor {i}")).collect();
    let blocks: Vec<Block> = titles.iter().map(|t| Block::H(1, t.as_str())).collect();
    docx(&w.path("big.docx"), None, &blocks);
    let big = w.kit(&["peek", "big.docx", "--json"]).ok();
    assert!(
        big.len() <= 2048,
        "json must respect the budget: {} bytes",
        big.len()
    );
    let stub: serde_json::Value = serde_json::from_str(big.trim()).expect("stub is valid json");
    assert_eq!(stub["truncated"], true);
    let file = stub["file"].as_str().unwrap();
    let full: serde_json::Value = serde_json::from_str(&fs::read_to_string(w.path(file)).unwrap())
        .expect("file is valid json");
    assert_eq!(full["headings"].as_array().unwrap().len(), 120);
}

#[test]
fn output_is_deterministic_and_within_budget_is_not_written_to_disk() {
    let w = Work::new("determinism");
    report_pdf(&w);
    report_docx(&w);
    for f in ["report.pdf", "report.docx"] {
        let a = w.kit(&["peek", f]).ok();
        let b = w.kit(&["peek", f]).ok();
        assert_eq!(a, b, "output of {f} must be deterministic");
    }
    assert!(
        !w.path(".kit-out").exists(),
        "small output must not create .kit-out"
    );
}

#[test]
fn peek_never_modifies_the_input() {
    let w = Work::new("readonly");
    report_pdf(&w);
    let before = fs::read(w.path("report.pdf")).unwrap();
    w.kit(&["peek", "report.pdf"]).ok();
    w.kit(&["peek", "report.pdf", "--find", "jitter"]).ok();
    assert_eq!(before, fs::read(w.path("report.pdf")).unwrap());
}

#[test]
fn guide_lists_peek_and_has_peek_topic_within_budget() {
    let w = Work::new("guide");
    let main = w.kit(&["guide"]).ok();
    assert!(main.contains("peek"), "{main}");
    assert_budget(&main);
    let topic = w.kit(&["guide", "peek"]).ok();
    assert_budget(&topic);
    for t in [
        "pdf",
        "docx",
        "xlsx",
        "csv",
        "pptx",
        "ipynb",
        "zip",
        "--find",
        "--page",
        "--section",
    ] {
        assert!(topic.contains(t), "guide peek lacks {t}:\n{topic}");
    }
}

/// Pembangkit `plain.pdf` untuk `tests/fixtures/encrypted.pdf` (lihat tests/fixtures/README.md).
/// Jalankan: `KIT_FIXTURE_OUT=/tmp cargo test -p kit-cli --test peek -- --ignored`
#[test]
#[ignore = "fixture generator, not a test"]
fn generate_plain_pdf_for_encrypted_fixture() {
    let dir = std::env::var_os("KIT_FIXTURE_OUT").expect("set KIT_FIXTURE_OUT");
    let bytes = pdf_bytes(
        Some("Fixture Terenkripsi"),
        &[text_page(&[(11.0, "Halaman satu dokumen terenkripsi.")])],
    );
    fs::write(PathBuf::from(dir).join("plain.pdf"), bytes).unwrap();
}
