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
6. **Rust untuk logika.** Pendukung non-Rust hanya: LibreOffice (render/cek visual), pandoc (jalan darurat), toolchain bahasa tugas, dan (khusus `nb2pdf`, opsional) Chrome/Chromium/Edge yang sudah terpasang, dipanggil sebagai program luar lewat command line (keputusan bawaan sejak 0.5.0, bisa di-veto).

Bukan tujuan: menulis isi tugas, mengakses web, mengganti compiler, OCR, emulator assembly (ditunda), PPT (ditunda).

Keputusan bawaan (bisa di-veto): perintah, flag, dan pesan CLI berbahasa Inggris singkat (lebih murah per token, standar ekosistem Rust); dokumentasi berbahasa Indonesia.

## 2. Repo dan distribusi

```
kit/                       (publik, tanpa data pribadi)
  Cargo.toml               workspace
  crates/kit-core          budget output, galat
  crates/kit-peek
  crates/kit-make
  crates/kit-check
  crates/kit-net
  crates/kit-nb
  crates/kit-calc          hitungan kecil dan format id-ID (bagian 8)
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
| `kit net <capture>` | Statistik pcap/pcapng/CSV Wireshark (bagian 7b) |
| `kit nb2pdf <file.ipynb>` | Notebook ke PDF bergaya print Colab tanpa kode terpotong; butuh Chrome/Chromium/Edge, kecuali `-o x.html` (bagian 7c) |
| `kit calc [ns.fn] ...` | Hitungan kecil: stats, subnet, base, modular, fin, score; tanpa argumen menampilkan daftar (bagian 8) |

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

CommonMark + tabel GFM + beberapa tambahan. Front matter berupa TOML di antara dua baris `+++` (kunci: `title`, `author`, `course`, `date`, `profile`, `sumber`, dan tabel `[cover]` berisi bidang bebas; kunci lain ditolak).

- Judul tabel: baris `: Judul {#tab:id}` tepat di bawah tabel GFM.
- Gambar: `![Judul](path){#fig:id width=80%}`. Judul = teks alt (alt kosong = tanpa judul). Hanya PNG/JPEG, harus di dalam folder sumber, maksimal 20 MB per gambar dan 100 MB total; URL jarak jauh ditolak.
- Rujukan silang: `@tab:id`, `@fig:id`, `@sec:id` -> "Tabel 3", "Gambar 2", "Bagian 4.1" (label dari profil). Menjadi field `REF` ke bookmark `_Ref1000NN`, jadi tetap hidup bila dokumen diedit di Word.
- Atribut heading: `# Judul {#sec:id .unnumbered}`.
- Sitasi: `[@kunci]`, `[@kunci, hal. 4]`, `[@a; @b]`. Daftar pustaka dari `sumber.toml` (tipe `buku|jurnal|web|laporan`; bidang `penulis[]`, `tahun`, `judul`, `penerbit`, `jurnal`, `volume`, `nomor`, `halaman`, `doi`, `url`, `situs`, `edisi`), gaya APA dengan konvensi Indonesia ("t.t.", "dkk." untuk >= 3 penulis, "dan" bukan "&", sufiks a/b untuk penulis dan tahun yang sama). Bila ada sitasi dan tidak ada penanda, "Daftar Pustaka" (heading tanpa nomor) ditambahkan di akhir.
- Arahan: `<!-- pagebreak -->` dan `<!-- pustaka -->` (letak daftar pustaka). Bagian dokumen tidak diatur lewat arahan: sampul (tanpa nomor halaman), bagian awal (daftar isi + blok sebelum heading bernomor pertama, angka romawi), isi (angka arab, mulai dari 1) mengikuti `[sections]` pada profil.
- Daftar isi berupa field Word dengan baris judul sudah terisi tetapi tanpa nomor halaman; `w:updateFields` membuat Word menawarkan pembaruan sekali saat dibuka. Nomor halaman tidak dihitung `kit` (tidak ada mesin tata letak).
- Keluaran deterministik: urutan bagian zip, cap waktu tetap, dan penomoran bookmark tetap, sehingga masukan sama menghasilkan byte sama. Ditulis lewat `.docx.kit-tmp` lalu di-rename; tidak menimpa tanpa `--force`.
- Galat yang menghentikan (exit 2, satu baris, tidak ada berkas ditulis): R1 rujukan tanpa target, R2 id ganda, R3 kunci sitasi tidak ada, M1 masalah gambar/logo, M2 sintaks (atribut gambar rusak, sitasi rusak, gambar tidak sendirian dalam paragraf). Sisanya (misalnya judul tabel tanpa tabel, heading lebih dari level 4) berupa peringatan `warn:`; `kit check` melaporkan semuanya.

## 6. Profil format (TOML, `schema = 1`)

Nilai bawaan umum dan semuanya bisa diganti; tidak ada yang dikunci ke satu kampus atau dosen. Profil bawaan `umum` ada di `profiles/umum.toml` (disematkan ke biner; tes memastikan isinya sama dengan nilai bawaan kode). Kunci tidak dikenal ditolak. `--profile` relatif terhadap cwd; `profile` di front matter relatif terhadap folder sumber.

```toml
schema = 1
[page]      size = "A4"; margin_cm = { left = 4, top = 3, right = 3, bottom = 3 }
[font]      body = "Times New Roman"; size = 12; mono = "Courier New"; mono_size = 10
[para]      spacing = 1.5; align = "justify"; first_line_cm = 1.25; space_after_pt = 0
[headings]  levels = 3; numbering = "decimal"; h1_caps = false
[captions]  style = "sequential"   # atau "per-chapter"
            label_table = "Tabel"; label_figure = "Gambar"; label_section = "Bagian"
            table_caption = "above"; sep = "."
[table]     header_fill = "D9D9D9"; font_size = 10; borders = "all"   # all|horizontal|none
[sections]  cover = true; front = "roman"; body = "arabic"; toc = true; toc_title = "Daftar Isi"
[cover]     layout = "centered"   # atau "aligned-colon"; byline; logo; logo_width_cm
```

## 7. `check`: aturan

R1 rujukan silang tanpa target (docx: field `REF` tanpa bookmark, dan sebutan "Tabel N"/"Gambar N" tanpa keterangan bernomor itu). R2 nomor tabel/gambar loncat atau ganda (md: juga id ganda). R3 sitasi tanpa entri pustaka, dan sebaliknya (md: `sumber.toml`; docx: teks gaya APA). R4 sisa placeholder (TODO, XXX, FIXME, lorem, ipsum, `{{`). R5 font/ukuran/spasi/margin/ukuran halaman menyimpang dari profil. R6 heading loncat level. R7 gambar atau tabel tanpa judul, atau judul tanpa objek. R8 sel tabel kosong. R9 angka yang sama tertulis berbeda (opsional, lewat berkas `facts`).

Perilaku:

- Menerima `.docx` dan sumber `.md`; hanya membaca. Keluaran: baris ringkasan `check  NAME  N finding(s)  R1:2 R4:1` (atau `check  NAME  ok  (docx|md)`), lalu satu baris per temuan `RULE  lokasi  pesan`. Lokasi md `NAME.md:BARIS`; lokasi docx `para N (sec X)` seperti `peek --find`.
- Exit 0 bila bersih, exit 2 bila ada temuan atau masukan tidak valid (supaya skrip dan CI bisa menggagalkan langkah).
- R5 hanya berjalan bila `--profile` diberikan (tanpa profil, tidak ada standar yang bisa dibandingkan). Margin dibandingkan dengan toleransi 0,16 cm karena `peek` membulatkan ke 0,1 cm. Format dibaca dari paragraf dominan menurut jumlah karakter, dengan gaya bawaan paragraf (Normal) sebagai sumber bila paragraf tidak punya `pStyle`.
- Pada docx, semua yang ada sebelum heading pertama dianggap sampul: tidak diperiksa untuk R7/R8.
- R3 pada docx dilewati bila tidak ada entri daftar pustaka yang terbaca sebagai APA; pada md, entri `sumber.toml` yang tidak pernah dikutip dilaporkan.
- R9: `facts.toml` berisi `schema = 1` dan `[[fakta]]` (`nama`, `nilai`, `dekat` = regex). Angka sejenis (Rp, persen, atau polos) dalam 80 karakter setelah `dekat` harus sama dengan `nilai`.
- Anggaran keluaran sama dengan perintah lain (<= 40 baris / 2 KB, sisanya ke `.kit-out/`); `--json` mengembalikan `{kind,name,ok,findings[]}`.

### Catatan implementasi F2

- docx ditulis tangan sebagai OOXML (tanpa crate docx): urutan elemen anak mengikuti skema, dan tes uji-ujung memeriksa keseimbangan tag, urutan `pPr/rPr/sectPr/tblPr/tcPr/style`, target relasi, bookmark unik, serta setiap `REF` punya target. Dokumen contoh dibuka dan dirender di LibreOffice.
- Dependensi baru: `toml` (profil, front matter, `sumber.toml`, `facts`) dan `pulldown-cmark` (tanpa fitur bawaan).
- `kit-make` menyediakan `analyze` (parse + resolve tanpa menulis) yang dipakai ulang `kit-check` untuk sumber `.md`, sehingga `make` dan `check` tidak pernah berbeda pendapat.
- `kit-peek` mendapat `docx::format_facts` untuk R5, dan perbaikan: paragraf tanpa `pStyle` memakai gaya paragraf bawaan dokumen, bukan `docDefaults` (sebelumnya spasi 1,5 terbaca 1,0 pada dokumen buatan `make`).

## 7b. `net`: statistik capture jaringan

Dipicu tugas laporan Wireshark (capture pcapng 4,6 GB). Alasan modul sendiri: berkas sebesar itu tidak bisa dimuat ke konteks, dan angka laporan (paket, byte, Mbps, conversation, detik anomali) harus bisa dihitung ulang tanpa membuka Wireshark.

- Satu lintasan streaming; pembaca pcap/pcapng sendiri (std saja), dekode Ethernet/VLAN/SLL, IPv4, IPv6 (header ekstensi), TCP, UDP. Tidak ada dissector aplikasi: TLS, QUIC, DNS, dan flag Expert Wireshark sengaja tidak dihitung.
- Byte = panjang frame asli (kolom Length Wireshark), bukan panjang tersimpan. Panjang total IP nol (offload TSO/LSO) dipulihkan dari panjang frame.
- Waktu per detik relatif terhadap paket pertama, indeks mulai 0. Simpangan baku populasi; ambang mu - 2 sigma pada jendela eksplisit atau fase aktif (detik pertama sampai terakhir di atas `--active` Mbps).
- `--local` diperlukan untuk arah per detik dan ACK murni keluar (menghindari lintasan kedua pada berkas besar). Tanpa itu, alamat tersibuk disarankan di catatan.
- Batas memori: tiap himpunan conversation/endpoint dibatasi 4 juta entri, tabel talker 1 juta, deret per detik 2^21 detik; bila terlampaui, hasil diberi catatan "batas bawah".
- Berkas rusak atau terpotong: hasil parsial dengan catatan, bukan galat; hanya magic yang salah atau berkas yang tidak bisa dibuka yang gagal (exit 2).
- Ekspor CSV Wireshark didukung untuk statistik ukuran dan laju; tanpa MAC, port, flag. Bila nomor paket terakhir tidak sama dengan jumlah baris, ada catatan ekspor parsial.

## 7c. `nb2pdf`: notebook ke PDF

Dipicu tugas proyek akhir Data Mining: "Print" PDF langsung dari Colab memotong baris kode panjang di tepi kanan, dan pada notebook itu bagian akhir (dua subbagian terakhir Kesimpulan) tidak ikut tercetak. Modul ini membuat PDF dengan tampilan yang sama (Legal, kartu sel, kode hitam polos, header/footer, panah heading) tetapi baris panjang di-wrap, sehingga semua kode dan output ada di halaman.

- Alur: ipynb -> satu halaman HTML buatan sendiri (`kit-nb`, deterministik) -> Chrome/Chromium/Edge terpasang lewat `--headless=new --print-to-pdf` -> PDF. Browser dicari lewat `--chrome`, env `KIT_CHROME`, PATH, lalu lokasi umum Windows/macOS. `-o x.html` hanya menulis HTML.
- Tanpa crate protokol DevTools (`headless_chrome` dan sejenisnya): ia membawa klien WebSocket/HTTP, melanggar prinsip 3 dan gerbang CI "no network crates". Kode `kit` hanya memakai `std::process::Command`; browser dijalankan dengan `--disable-background-networking` dan profil sementara di `.kit-out/`, dihapus sesudahnya. `--no-sandbox` hanya ditambahkan bila `kit` berjalan sebagai root.
- Header/footer memakai margin box CSS (`@top-left`, `@top-center`, `@bottom-left`, `@bottom-right`, `counter(page)`), bukan templat CDP. Skala 2/3 (1 px = 0,5 pt seperti print Colab) lewat `zoom` pada `html`. `zoom` ikut mengecilkan `@page` (margin dan font margin box), jadi nilai di `@page` ditulis dibagi 2/3; margin `@page` dibulatkan per piksel CSS, jadi nilainya dicari dengan mengukur, bukan dihitung. Border kartu diganti `box-shadow` + padding: dengan `zoom`, border 1 px dibulatkan ke 1 px fisik dan menumpuk menjadi selisih pemecahan halaman.
- Dicocokkan dengan satu print Colab nyata (Edge, Skia/PDF m159): kertas 612x1008 pt, tanggal x=24 pt dan judul x=246 pt pada y=15,3 pt, URL x=24 pt dan nomor halaman rata kanan di x=588 pt pada y=984,3 pt, isi mulai x=60,5 pt; selisih posisi di bawah 1 pt. Sekitar 96% baris teks identik; sisanya beda pemenggalan karena font.
- Font: Google Sans Text dan Consolas bila terpasang, bila tidak DM Sans dan Anonymous Pro dengan `size-adjust` yang dikalibrasi ke lebar teks yang sama, bila tidak Roboto/Arial (pemenggalan baris dapat berbeda). Dipilih lewat `@font-face` dengan `local()`.
- Sel terakhir notebook dirender tanpa panah heading, mengikuti print Colab yang diamati (sel terakhir tercetak tanpa panah dan terpotong). Isinya tetap utuh.
- Aman: halaman cetak punya Content-Security-Policy `default-src 'none'; img-src data:; style-src 'unsafe-inline'`, jadi script dan jaringan dari output HTML notebook diblokir. Gambar PNG/JPEG disematkan base64; teks diberi escape.
- Batas yang diketahui: tanpa warna sintaks (print Colab juga monokrom); output interaktif (widget, plotly) tidak dirender; PDF tidak identik per byte karena Chrome menulis tanggal pembuatan; hanya kertas Legal; diuji di Linux dengan Chrome 158, Windows/macOS belum.

## 8. `calc`

Satu pintu: `kit calc <ns.fn> <args>`. Tanpa argumen: daftar namespace; `kit calc <ns>`: pemakaian satu namespace; `kit guide calc`: ringkasan dengan contoh. Murni Rust di crate `kit-calc` (hanya `serde_json`), tanpa berkas dan tanpa jaringan. Fungsi baru ditambah saat tugas nyata membutuhkannya.

| Namespace | Fungsi (v0.6.0) | Contoh matkul |
|---|---|---|
| `stats` | `desc`, `corr`, `reg` | statistika, data mining |
| `subnet` | `info`, `vlsm`, `split` (IPv4) | manajemen jaringan |
| `base` | `conv` (basis 2..36, pecahan), `table`, `twos`, `untwos` | organisasi komputer, assembly |
| `modular` | `gcd` (langkah Euclid, Bezout), `inv`, `pow`, `crt`, `isprime`, `factor`, `totient` | matematika diskrit, kriptografi |
| `fin` | `bep`, `hpp`, `margin`, `price`, `payback`, `npv`, `irr`, `roi` | kewirausahaan |
| `score` | `wsum` (EFAS/IFAS), `saw`, `ahp` | manajemen strategis |

Keputusan bawaan (bisa di-veto):

- Masukan angka: desimal `.` atau `,`, tanpa pemisah ribuan; `6.217.500` ditolak (tulis `6217500`) karena `1.500` ambigu. Keluaran statistik dan keuangan memakai id-ID (`1.234,5`, `Rp6.217.500`, `16,8%`); bilangan bulat di `base`, `subnet`, `modular` berupa digit polos agar aman disalin. `--json` memberi angka mesin tanpa format.
- Kuartil mengikuti `QUARTILE.INC` Excel (interpolasi linier R-7); varians dan simpangan baku dilaporkan untuk populasi dan sampel. Dua daftar dipisah satu argumen `/` (`stats.corr 1 2 3 / 2 4 7`).
- Bilangan bulat `modular` dibatasi 64 bit agar semua hitungan antara muat di 128 bit; uji prima memakai Miller-Rabin deterministik, faktorisasi memakai pembagian kecil lalu Pollard rho.
- `subnet`: IPv4 saja; /31 dan /32 memakai seluruh blok (RFC 3021); VLSM mengalokasikan dari permintaan terbesar dan mempertahankan nomor permintaan menurut urutan masukan.
- `fin.irr`: memindai -99% sampai 1000% dengan langkah 0,5% lalu membagi dua pada perubahan tanda pertama; arus kas dengan banyak akar hanya melaporkan satu. `fin.npv` menerima suku bunga dalam persen. Keluaran uang selalu rupiah.
- `score.saw` dan `score.ahp`: matriks satu argumen, baris dipisah `;`, sel dipisah spasi, pecahan `1/3` boleh. AHP memakai power iteration dan tabel random index Saaty (n sampai 10); CR di bawah 0,1 dianggap konsisten.

## 9. Engineering

- Crate library + CLI tipis; tiap modul di balik `feature`; default ringan, fitur berat opsional.
- `#![forbid(unsafe_code)]` di semua crate kita.
- Dependensi awal: clap, serde, toml, zip, quick-xml, docx-rs, calamine, rust_xlsxwriter, pulldown-cmark, csv, sha2 (+ pustaka PDF hasil uji). Terpakai di F1: clap, serde, serde_json, zip, quick-xml, calamine, csv, regex, pdf-extract. Dependensi baru harus aktif dipelihara dan tidak menambah waktu build berlebihan.
- Tes: `cargo test` dengan fixture sintetis kecil + golden test untuk teks ringkasan. CI: fmt, clippy, test, dan pemeriksaan `cargo tree` bahwa tidak ada crate jaringan.

## 10. Keamanan

- Tanpa kode jaringan; seluruh akses web lewat tool Claude. Browser untuk `nb2pdf` hanya dijalankan sebagai program luar pada berkas lokal, dengan script dan jaringan diblokir di halaman cetak (bagian 7c).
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
| F2 | `make` (docx) + `check` | dokumen contoh dibangun dari Markdown, lolos `check`, terbuka benar di Word/LibreOffice (v0.3.0; menunggu satu tugas nyata) |
| F3 | `calc`, xlsx, ipynb | `calc` selesai di v0.6.0 (fungsi teruji); xlsx menunggu tugas nyata; ipynb sudah lewat `peek` dan `nb2pdf` |
| F4 | pptx dan lainnya | hanya bila dibutuhkan |

Kebijakan: tiap fase harus sudah dipakai di satu tugas nyata sebelum lanjut. Bila `make` terbentur fitur docx yang terlalu mahal, pandoc + pascaproses Rust menjadi jalan darurat, dicatat di CHANGELOG.

## 13. Sengaja tidak dibangun

Pembungkus `run` (compiler bisa dipanggil langsung), pemeriksa kemiripan, CLI catatan sumber (cukup file biasa), emulator 8086, OCR. Analisis pcap sudah dibangun sebagai `net` (bagian 7b); dissector penuh tetap tidak.

## 14. Keputusan terbuka

Nama repo (`kit`, `kit-data`) dan visibilitas; lisensi (MIT atau Apache-2.0); lokasi logo; apakah skill bootstrap disimpan.

## 15. Tertunda (dicatat 2026-12-19, status v0.6.0)

Daftar lanjutan yang dipilih pemilik pada 19 Des 2026; urutannya belum ditetapkan. Kebijakan
bagian 12 tetap berlaku: tidak ada modul dibangun tanpa tugas nyata yang memerlukannya.

- **`xlsx`** (F3): belum dimulai. Menunggu tugas nyata yang butuh membuat atau mengubah berkas
  Excel; membaca xlsx sudah lewat `peek`, dan `make` sudah bisa csv/toml ke xlsx (v2).
- **Perbaiki modul yang ada**: dipilih, belum dimulai, rincian belum ditetapkan. Calon: `nb2pdf`,
  `peek`, `make`, `check`. Titik awal adalah "Batas yang diketahui" pada bagian `nb2pdf` (paginasi
  dan font pernah disebut) dan temuan dari pemakaian nyata; jangan mengerjakan perbaikan yang
  belum ditunjuk oleh pemakaian atau permintaan.
- **Modul untuk tugas yang sedang berjalan**: dibangun hanya bila ada tugas nyata; tanyakan satu hal
  bila kebutuhannya belum jelas.
