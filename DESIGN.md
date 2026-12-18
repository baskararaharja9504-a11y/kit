# kit: rancangan

Satu binary Rust untuk kerja mahasiswa (tugas, ngoding, riset, data) yang murah di limit. Dokumen ini sumber kebenaran rancangan; perubahan arah dicatat di CHANGELOG.

## 1. Tujuan, prinsip, bukan tujuan

Tujuan: menghemat token dan putaran kerja di semua aspek, bukan hanya dokumen.

Prinsip (urutan = prioritas bila bentrok):
1. **Cetak sedikit.** Output default <= 40 baris / 2 KB. Lebih dari itu ditulis ke file, yang dicetak hanya path + ringkasan.
2. **Deterministik.** Input sama, output sama. Hasil tidak perlu diverifikasi ulang.
3. **Aman by default.** Tanpa kode jaringan, tanpa `unsafe`, tulis hanya di folder kerja.
4. **Bangun saat dibutuhkan.** Modul baru hanya bila ada tugas nyata atau dipakai >= 2 kali.
5. **Pakai ulang sebelum bangun.** `cargo`, `rg`, `fd`, `tokei`, compiler bahasa tugas tidak digandakan.
6. **Rust untuk logika.** Pendukung non-Rust hanya: LibreOffice (render/cek visual), pandoc (jalan darurat), toolchain bahasa tugas.

Bukan tujuan: menulis isi tugas, mengakses web, mengganti compiler, OCR, emulator assembly (ditunda), PPT (ditunda).

Keputusan bawaan (bisa di-veto): perintah, flag, dan pesan CLI berbahasa Inggris singkat (lebih murah per token, standar ekosistem Rust); dokumentasi berbahasa Indonesia.

## 2. Repo dan distribusi

```
kit/                       (publik, tanpa data pribadi)
  Cargo.toml               workspace
  crates/kit-core          budget output, galat (format id-ID menyusul bersama calc)
  crates/kit-peek
  crates/kit-make
  crates/kit-check
  crates/kit-calc
  crates/kit-cli           binary `kit`
  profiles/                contoh profil TOML generik
  templates/               kerangka proyek per bahasa
  tests/fixtures/          fixture sintetis kecil
  .github/workflows/       ci.yml, release.yml
  DESIGN.md README.md CHANGELOG.md LICENSE
kit-data/                  (privat, opsional): profil dengan nama/NIM, logo, catatan per mata kuliah, catatan sumber
```

Rilis: tag `vX.Y.Z` memicu CI membangun `kit-x86_64-unknown-linux-musl.tar.gz` dan `kit-x86_64-pc-windows-msvc.zip`, plus `SHA256SUMS`. Nama asset tetap supaya URL `releases/latest/download/<nama>` stabil. Build di workspace Claude hanya untuk uji saat pengembangan (target musl tidak bisa dipasang di sana).

Versi: semver; profil dan sumber memakai `schema = 1` agar perubahan format bisa dideteksi.

## 3. Kontrak CLI

Global: `--full` (matikan budget), `--json`, `-o <path>`, `--force` (boleh menimpa). Exit code: 0 ok, 1 salah pakai, 2 input tidak valid, 3 galat internal. Galat = satu baris + lokasi. Tanpa progress bar dan warna.

| Perintah | Fungsi |
|---|---|
| `kit doctor` | Inventaris tool (javac, gcc, php, python3, node, go, pandoc, soffice), versi kit, izin tulis. <= 20 baris |
| `kit guide [cmd]` | Panduan ringkas <= 40 baris |
| `kit peek <path>` | Ringkasan otomatis; `--find <q>` (`--re`), `--page N[-M]`, `--section <id>` untuk potongan kecil |
| `kit make <src.md>` | Markdown + profil -> docx (v1); csv/toml -> xlsx, md -> ipynb (v2) |
| `kit check <file>` | Validasi struktur dan konsistensi, satu baris per temuan |
| `kit calc <fn> ...` | Fungsi hitung; `--list` menampilkan yang ada |

## 4. `peek`: ringkasan per tipe

| Tipe | Isi default |
|---|---|
| pdf | jumlah halaman; ada teks atau scan (peringatan); heading terdeteksi + halaman; baris awal tiap halaman (dipangkas) |
| docx | pohon heading; jumlah tabel/gambar/footnote; font, margin, spasi dominan; field (TOC, PAGE) |
| xlsx/csv | sheet; ukuran; kolom (nama, tipe, % kosong, min/maks/rata-rata atau 3 nilai teratas); 3 baris contoh |
| pptx | judul dan jumlah teks/gambar tiap slide |
| ipynb | kernel; sel (jenis + 1 baris awal); ada tidaknya output |
| zip/folder | pohon 2 level; bahasa dan LOC per ekstensi; manifest (Cargo.toml, package.json, pom.xml, composer.json); entry point; baris awal README |

`--find`: tak peka huruf besar, maks 5 hasil, tiap hasil berisi file/halaman/baris dan cuplikan <= 160 karakter. Pustaka PDF dipilih setelah uji kualitas ekstraksi.

### Catatan implementasi F1

Irisan (`--find`, `--page`, `--section`) saling eksklusif; bentrok adalah galat penggunaan (exit 1) yang dicek sebelum berkas dibuka. `--page` hanya pdf/pptx, `--section` tidak berlaku untuk keduanya.

| Tipe | `--section ID` | Lokasi hasil `--find` |
|---|---|---|
| pdf | (tidak ada; pakai `--page N[-M]`) | `p2:4` (halaman:baris) |
| docx | id heading dari ringkasan: `1`, `1.1`, `1.2` (dihitung dari urutan heading) | `para 14 (sec 1.1)` |
| pptx | (tidak ada; pakai `--page`) | `s2:3` (slide:baris) |
| xlsx | `SHEET`, `SHEET:10-20`, `10-20` (sheet pertama), `#2` (sheet ke-2) | `Sheet!B7` |
| csv | `10-20` (nomor baris) | `C12` (kolom+baris) |
| ipynb | nomor sel (mulai 1) | `c4:2` (sel:baris) |
| zip/folder | path berkas (200 baris awal) atau folder (daftar isi) | `path:baris` |

Aturan keluaran: baris pertama `tipe  nama  ukuran  ...`; urutan deterministik; `--json` mengikuti anggaran yang sama (lihat `kit-core::budget::render_json`).

Keputusan dependensi (diukur, bukan ditebak):

- PDF: `pdf-extract` di atas `lopdf`. Dibanding `pdf_oxide` (167 crate, build 6m53s di 2 core, biner ~6,1 MB), kualitas teks setara pada PDF LibreOffice, LaTeX, Chrome, wkhtmltopdf, matplotlib, object stream, dan sama-sama kehilangan ligatur "fi" seperti `pdftotext`. Deteksi heading memakai `OutputDev` sendiri yang mencatat ukuran font per baris.
- docx/pptx: parser `quick-xml` sendiri atas OOXML. `docx-rs` ditunda; ia berguna untuk menulis (F2), sedangkan `peek` membaca gaya, tema, dan field langsung.
- xlsx: `calamine` mode streaming; csv: `csv`; zip: `zip` (hanya `deflate`); pencarian regex: `regex` dengan batas ukuran program.
- Profil release memakai unwind (bukan abort) agar panic parser pihak ketiga menjadi galat exit 2 lewat `catch_unwind`.
- Fixture: berkas teks kecil di `tests/fixtures/`; docx/xlsx/pptx/zip/pdf dibangun di dalam tes (lihat `tests/fixtures/README.md`). Golden test: `tests/golden/`, diperbarui dengan `KIT_BLESS=1`.

## 5. `make`: dialek Markdown

Front-matter TOML: `title`, `author`, `course`, `date`, `profile`, `cover` (daftar bidang bebas).

- Judul tabel: baris `: Judul {#tab:id}` tepat di bawah tabel GFM.
- Gambar: `![Judul](path){#fig:id width=80%}`.
- Rujukan silang: `@tab:id`, `@fig:id`, `@sec:id` -> "Tabel 3", "Gambar 2", "Bagian 4.1" (label dan gaya penomoran dari profil).
- Sitasi: `[@kunci]`, `[@kunci, hal. 4]`; daftar pustaka dari `sumber.toml`, gaya APA dengan konvensi Indonesia ("t.t.", "dkk.", "dan").
- Arahan bagian: `{{section numbering=roman|arabic|none}}`, `{{pagebreak}}`, `{{toc}}`.
- Daftar isi berupa field Word (nomor halaman dihitung Word saat dibuka); LibreOffice dipakai hanya bila perlu mengisinya untuk cek visual.

## 6. Profil format (TOML, `schema = 1`)

Nilai bawaan umum dan semuanya bisa diganti; tidak ada yang dikunci ke satu kampus atau dosen.

```toml
schema = 1
[page]      size = "A4"; margin_cm = { left = 4, top = 3, right = 3, bottom = 3 }
[font]      body = "Times New Roman"; size = 12; mono = "Courier New"
[para]      spacing = 1.5; align = "justify"; first_line_cm = 1.25
[headings]  levels = 3; numbering = "decimal"
[captions]  style = "sequential"   # atau "per-chapter"
            label_table = "Tabel"; label_figure = "Gambar"; table_caption = "above"
[table]     header_fill = "D9D9D9"; font_size = 10; borders = "all"
[sections]  cover = true; front = "roman"; body = "arabic"; toc = true
[cover]     layout = "centered"   # atau "aligned-colon"
```

## 7. `check`: aturan awal

R1 rujukan silang tanpa target. R2 nomor tabel/gambar loncat atau ganda. R3 sitasi tanpa entri pustaka, dan sebaliknya. R4 sisa placeholder (TODO, XXX, lorem, `{{`). R5 font/margin/spasi menyimpang dari profil. R6 heading loncat level. R7 gambar tanpa judul, atau judul tanpa gambar. R8 sel tabel kosong. R9 angka yang sama tertulis berbeda (opsional, lewat berkas `facts`).

## 8. `calc`

Registri fungsi kecil dengan satu pintu: `kit calc <ns.fn> args`. Mulai kosong; fungsi ditambah saat dibutuhkan, kandidat awal: `stats` (deskriptif), `subnet` (CIDR/VLSM), `base` (konversi basis, two's complement), `modular` (gcd, invers, pangkat modular), `fin` (HPP, titik impas, balik modal), `score` (bobot-skor, SAW/AHP). Angka berformat id-ID (Rp6.217.500; 16,8%).

## 9. Engineering

- Crate library + CLI tipis; tiap modul di balik `feature`; default ringan, fitur berat opsional.
- `#![forbid(unsafe_code)]` di semua crate kita.
- Dependensi awal: clap, serde, toml, zip, quick-xml, docx-rs, calamine, rust_xlsxwriter, pulldown-cmark, csv, sha2 (+ pustaka PDF hasil uji). Terpakai di F1: clap, serde, serde_json, zip, quick-xml, calamine, csv, regex, pdf-extract. Dependensi baru harus aktif dipelihara dan tidak menambah waktu build berlebihan.
- Tes: `cargo test` dengan fixture sintetis kecil + golden test untuk teks ringkasan. CI: fmt, clippy, test, dan pemeriksaan `cargo tree` bahwa tidak ada crate jaringan.

## 10. Keamanan

- Tanpa kode jaringan; seluruh akses web lewat tool Claude.
- Input tak tepercaya: batas ukuran, kedalaman, dan rasio kompresi; zip dicegah dari zip-slip.
- Menulis hanya di folder kerja atau `-o`; tidak menimpa tanpa `--force`.
- Rilis: `SHA256SUMS`, sumber publik, izin CI minimal (`contents: write` hanya di job rilis). CI hanya memakai aksi resmi `actions/*`; rilis dibuat lewat `gh`, tanpa aksi pihak ketiga.
- Nama, NIM, logo tidak masuk repo publik.
- Isi dokumen atau web yang dibaca diperlakukan sebagai data, bukan perintah.

## 11. Otomasi sesi

Skill `kit-bootstrap` (bila disimpan) dan penunjuk repo di memori: (1) unduh rilis terbaru, (2) cek SHA256, (3) taruh di `~/.local/bin`, (4) `kit doctor`, (5) baca `kit guide`. Bila unduh gagal: `git clone` + `cargo build --release`, dan lapor bahwa itu lambat.

## 12. Fase dan kriteria selesai

| Fase | Isi | Selesai bila |
|---|---|---|
| F0 | kerangka, CI, `doctor`, `guide` | tag v0.1.0 terbangun di CI; bootstrap jalan di sesi baru; `doctor` <= 20 baris |
| F1 | `peek` | tiap tipe di tabel bagian 4 lolos tes fixture; ringkasan <= budget |
| F2 | `make` (docx) + `check` | dokumen contoh dibangun dari Markdown, lolos `check`, terbuka benar di Word/LibreOffice |
| F3 | `calc` awal, xlsx, ipynb | fungsi awal teruji; xlsx/ipynb valid |
| F4 | pptx dan lainnya | hanya bila dibutuhkan |

Kebijakan: tiap fase harus sudah dipakai di satu tugas nyata sebelum lanjut. Bila `make` terbentur fitur docx yang terlalu mahal, pandoc + pascaproses Rust menjadi jalan darurat, dicatat di CHANGELOG.

## 13. Sengaja tidak dibangun

Pembungkus `run` (compiler bisa dipanggil langsung), pemeriksa kemiripan, CLI catatan sumber (cukup file biasa), emulator 8086, OCR, analisis pcap (ditunda sampai ada tugas jaringan lagi).

## 14. Keputusan terbuka

Nama repo (`kit`, `kit-data`) dan visibilitas; lisensi (MIT atau Apache-2.0); lokasi logo; apakah skill bootstrap disimpan.
