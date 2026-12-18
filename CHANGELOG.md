# Changelog

## 0.2.1

Perbaikan dari uji `kit peek` pada berkas tugas nyata (notebook Colab, PDF cetaknya, dua xlsx):

- PDF: teks font monospace dari Chrome/Skia (misalnya kode pada cetak Colab) tidak lagi dipecah menjadi huruf-huruf bersepasi, sehingga `--find` dan `--page` pada kode berfungsi. Penyebabnya bug `pdf-extract` 0.12: array `/W` bentuk rentang `c_first c_last w` dibaca salah dan lebar glyph jatuh ke `/DW 0`. `kit` kini menormalkan array itu ke bentuk daftar sebelum ekstraksi (dengan batas ukuran).
- PDF: ukuran teks isi kini ukuran terbesar di antara kelas yang memuat >= 25% karakter, bukan kelas terbesar saja. PDF dengan dua kelas teks isi (kode kecil dan markdown sedang) tidak lagi menghasilkan ratusan "heading" palsu (179 menjadi 18 pada PDF contoh).
- xlsx/csv: `--section 10-20` menampilkan sel hingga 200 karakter per sel (sebelumnya 24), karena irisan diminta eksplisit. Ringkasan tetap memangkas sel contoh.
- Tes regresi: fixture `tests/fixtures/mono-code.pdf` (sintetis) dan tiga tes uji-ujung baru.

## 0.2.0 (F1)

- `kit peek <path>`: ringkasan otomatis pdf, docx, xlsx, csv, pptx, ipynb, zip, dan folder; <= 40 baris / 2 KB, kelebihan ke `.kit-out/`. Irisan: `--find Q [--re]` (maks 5 hasil + lokasi), `--page N[-M]` (pdf, pptx), `--section ID` (docx, xlsx/csv, ipynb, zip/folder). `--json` selalu JSON valid; bila melebihi anggaran, keluaran berupa `{"truncated":true,"file":...}` dan isi penuh ada di file.
- `kit guide peek`; `kit guide` mencantumkan `peek`.
- `kit-core`: `budget::render_json`, modul `text` (pemangkasan, ukuran manusiawi).
- Keamanan input: batas berkas 256 MB, bagian terdekompresi 64 MB, 100 ribu entri zip, rasio kompresi > 200 ditandai dan isinya tidak dibaca, nama zip-slip diabaikan dengan peringatan, symlink tidak diikuti, parser yang panic menjadi galat exit 2.
- Pustaka PDF: `pdf-extract` (di atas `lopdf`), dipilih lewat uji pada PDF LibreOffice, LaTeX, Chrome, wkhtmltopdf, matplotlib, object stream, terenkripsi, terpotong, dan palsu. Kualitas teks setara `pdf_oxide` dan `pdftotext`; `pdf_oxide` ditolak karena 167 crate, build 6 menit 53 detik di 2 core, dan biner ~6,1 MB (lawan: 72 crate, 39 detik, ~2,1 MB).
- Perubahan build: `panic = "abort"` dihapus dari profil release agar panic parser pihak ketiga pada berkas rusak dapat ditangkap dan dilaporkan sebagai galat, bukan menghentikan proses. Biner kini ~5,3 MB.
- Tes: 28 tes uji-ujung (`crates/kit-cli/tests/peek.rs`) dengan fixture yang dibangun di dalam tes, 8 golden test (`tests/golden/`), 33 tes unit `kit-peek`, tes anggaran, JSON, determinisme, zip-slip, rasio kompresi, PDF terenkripsi/terpotong/palsu. Uji ketahanan manual: 520 percobaan (berkas terpotong dan dirusak acak, mode ringkasan, find, section, page), tidak ada yang exit selain 0, 1, atau 2.

Batasan yang diketahui:

- Tanpa OCR: PDF hasil pindai hanya diberi peringatan.
- Ligatur (misalnya "fi") hilang pada sebagian PDF LaTeX; `pdftotext` juga begitu.
- Deteksi heading PDF bersifat heuristik (ukuran font + pola penomoran). Nama penulis dan tanggal di sampul LaTeX bisa ikut terdeteksi.
- `lopdf` tidak punya batas ukuran hasil dekompresi aliran di dalam PDF; hanya batas ukuran berkas 256 MB yang berlaku.
- Statistik xlsx/csv dari 200 ribu baris pertama; csv lebih besar dilaporkan sebagai `N+ rows` dengan perkiraan jumlah baris berkas.
- Dimensi sheet xlsx tidak ditampilkan bila berkas tidak mendeklarasikannya.
- Build musl dan Windows baru terbukti di CI rilis (target tidak terpasang di sesi pengembangan).

## 0.1.0

- Kerangka workspace: `kit-core` (budget output, galat satu baris) dan `kit-cli`.
- `kit doctor`: inventaris tool dan lingkungan, maksimal 20 baris, opsi `--json`.
- `kit guide`: panduan ringkas, maksimal 40 baris.
- Format id-ID ditunda dan ditambahkan bersama `calc`.
- CI: fmt, clippy, test, pemeriksaan tanpa crate jaringan. Rilis: Linux musl dan Windows msvc beserta `SHA256SUMS`.
