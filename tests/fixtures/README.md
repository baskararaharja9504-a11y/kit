# Fixture tes

Semua fixture sintetis dan kecil. Tidak ada materi dosen, jurnal, atau data pribadi.

| Berkas | Isi | Dibuat oleh |
|---|---|---|
| `nilai.csv` | csv bertitik koma, kolom berawalan nol, sel kosong, tanggal | ditulis tangan |
| `notebook.ipynb` | notebook nbformat 4 dengan satu sel beroutput | ditulis tangan |
| `mono-code.pdf` | PDF cetak Chrome dengan font Liberation Mono (CID TrueType, `/DW 0`, `/W` bentuk rentang); uji regresi spasi per huruf | `google-chrome --headless --no-sandbox --no-pdf-header-footer --print-to-pdf=mono-code.pdf file://$PWD/mono-code.html` (sumber: `mono-code.html`) |
| `encrypted.pdf` | PDF satu halaman, AES-256, password pengguna `rahasia` | `qpdf` dari `plain.pdf` buatan builder tes (lihat bagian bawah) |

Fixture lain (docx, xlsx, pptx, zip, pdf) **dibangun di dalam tes** oleh
`crates/kit-cli/tests/common/mod.rs`, sehingga tidak ada berkas biner di repo selain
`encrypted.pdf` dan tidak ada alat luar (Word, LibreOffice, pandoc) yang dibutuhkan.

## Golden test

`tests/golden/*.txt` berisi keluaran ringkasan (tanpa baris pertama yang memuat ukuran berkas).
Setelah mengubah format keluaran dengan sengaja, perbarui dengan:

    KIT_BLESS=1 cargo test -p kit-cli --test peek

lalu periksa `git diff tests/golden` sebelum commit.

## Membuat ulang `encrypted.pdf`

    KIT_FIXTURE_OUT=/tmp cargo test -p kit-cli --test peek -- --ignored
    qpdf --encrypt rahasia rahasia 256 -- /tmp/plain.pdf tests/fixtures/encrypted.pdf

(qpdf menolak RC4/128-bit; AES-256 dipakai.) Password hanya untuk fixture, tidak sensitif.
