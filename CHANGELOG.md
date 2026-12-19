# Changelog

## 0.6.0

`kit calc`: hitungan kecil dengan satu pintu `kit calc <ns.fn> <args>` (tanpa argumen menampilkan daftar). Murni Rust di crate baru `kit-calc` (hanya `serde_json`); tanpa berkas dan tanpa jaringan.

- `stats`: `desc` (n, jumlah, rata-rata, median, modus, min/maks, kuartil, varians dan simpangan baku populasi dan sampel), `corr`, `reg`.
- `subnet`: `info`, `vlsm`, `split` (IPv4; /31 dan /32 memakai seluruh blok).
- `base`: `conv` (basis 2..36, pecahan), `table`, `twos` (komplemen dua dengan langkah), `untwos`.
- `modular`: `gcd` (langkah Euclid dan Bezout), `inv`, `pow`, `crt` (modulus tidak saling prima boleh), `isprime`, `factor`, `totient`. Bilangan bulat sampai 64 bit.
- `fin`: `bep`, `hpp`, `margin`, `price`, `payback`, `npv`, `irr`, `roi`; keluaran rupiah id-ID.
- `score`: `wsum` (gaya EFAS/IFAS), `saw`, `ahp` (bobot prioritas, lambda maks, CI, CR).
- Format: masukan desimal dengan `.` atau `,` tanpa pemisah ribuan; keluaran statistik dan keuangan id-ID (`1.234,5`, `Rp6.217.500`, `16,8%`); `--json` memberi angka mesin. Dua daftar dipisah argumen `/`; matriks satu argumen dengan baris dipisah `;`. Kuartil mengikuti `QUARTILE.INC` Excel.
- `kit guide calc`, 15 tes unit dan 7 tes end-to-end (kode keluar, JSON, angka negatif, batas output). Semua angka uji dihitung manual lebih dulu (mis. NPV Rp243,43, IRR 23,38%, 4^13 mod 497 = 445, CRT 23 mod 105, AHP 0,6483/0,2297/0,1220).

Batasan yang diketahui:

- IRR hanya melaporkan akar pertama yang ditemukan pada -99% sampai 1000%.
- `modular` terbatas 64 bit; `subnet` hanya IPv4; AHP sampai 10 kriteria.
- Tanda minus di depan angka desimal berkoma (`-1,5`) dibaca sebagai opsi oleh parser argumen; tulis `-1.5` atau taruh `--` sebelum angka.

## 0.5.0

`kit nb2pdf`: notebook (.ipynb) ke PDF bergaya "print" Colab, dibangun untuk proyek akhir Data Mining (print langsung dari Colab memotong kode panjang dan tidak memuat bagian akhir notebook).

- `kit nb2pdf <file.ipynb> [-o out.pdf|out.html] [--title T] [--url U] [--stamp TEXT|now] [--tz H] [--chrome PATH] [--timeout SEC] [--force]`. Tampilan yang sama dengan print Colab (Legal 612x1008 pt, kartu sel berborder abu, kode hitam polos, panah heading, header berisi tanggal dan judul, footer berisi URL dan nomor halaman `n/N`), tetapi baris kode dan output yang panjang di-wrap dengan indent menggantung, jadi tidak ada yang terpotong. Gambar PNG/JPEG ditanam pada ukuran aslinya.
- Alur: ipynb -> HTML deterministik -> Chrome/Chromium/Edge yang terpasang, dipanggil sebagai program luar lewat command line (`--headless=new --print-to-pdf`). Browser dicari lewat `--chrome`, env `KIT_CHROME`, PATH, lalu lokasi umum Windows/macOS. `-o x.html` hanya menulis HTML dan tidak butuh browser.
- Perubahan rancangan (bisa di-veto): prinsip 6 di DESIGN.md kini mengizinkan Chrome/Chromium/Edge sebagai pendukung non-Rust, khusus `nb2pdf`. Tidak ada crate DevTools: `kit` tetap tanpa kode jaringan dan gerbang CI "no network crates" tetap lulus. Halaman cetak memblokir script dan jaringan lewat Content-Security-Policy; profil sementara browser ada di `.kit-out/` dan dihapus.
- Pencocokan dengan satu print Colab nyata: posisi header, footer, dan isi selisih di bawah 1 pt; sekitar 96% baris teks identik (sisanya beda pemenggalan karena font). Sel terakhir dirender tanpa panah heading, mengikuti print Colab itu. Rincian dan alasan teknis (`zoom`, margin `@page` yang dibulatkan per piksel, border diganti `box-shadow`) ada di DESIGN.md bagian 7c.
- Font: Google Sans Text dan Consolas bila ada; bila tidak, DM Sans dan Anonymous Pro dengan `size-adjust` yang dikalibrasi ke lebar teks yang sama; bila tidak, Roboto/Arial dengan pemenggalan baris yang dapat berbeda.
- Crate baru `kit-nb` (dependensi: `serde_json`, `pulldown-cmark` dengan fitur `html`), `kit guide nb2pdf`, 16 tes unit, 8 tes end-to-end (HTML, JSON, aturan timpa, galat, dan browser palsu untuk kontrak pemanggilan, galat browser, keluaran bukan PDF, dan batas waktu).

Batasan yang diketahui:

- Tanpa warna sintaks (print Colab juga monokrom); output interaktif (widget, plotly) tidak dirender; hanya kertas Legal.
- PDF tidak identik per byte karena Chrome menulis tanggal pembuatan; HTML-nya deterministik.
- Diuji di Linux dengan Chrome 158; Windows dan macOS belum diuji.

## 0.4.0

`kit net`: statistik capture jaringan, dibangun untuk tugas Wireshark Manajemen Jaringan (capture pcapng 4,6 GB, 2,8 juta paket).

- `kit net <berkas>`: pcap, pcapng (little/big endian, beberapa seksi, `if_tsresol`, paket yang dibuang dari blok statistik antarmuka), dan ekspor CSV Wireshark. Satu lintasan streaming, memori kecil. Keluaran: paket, byte (panjang frame asli), waktu awal/akhir dengan zona `--tz`, durasi, rata-rata paket/detik, byte/paket, Mbps, paket terbuang, porsi IPv4/IPv6/ARP dan TCP/UDP/ICMP, jumlah conversation dan endpoint (Ethernet, IPv4, IPv6, TCP, UDP), talker dan port teratas, hitungan flag TCP (SYN, SYN+ACK, RST, FIN, zero window).
- `--local IP`: pemisahan masuk/keluar (total dan per detik) dan jumlah ACK murni keluar. Tanpa `--local`, alamat tersibuk disebut di catatan.
- Deret per detik (bin 1 detik dari paket pertama, indeks mulai 0): rata-rata, simpangan baku populasi, koefisien variasi, ambang mu - 2 sigma, dan detik di bawah ambang pada jendela `--window A-B` atau fase aktif otomatis (`--active MBPS`, bawaan 10). `--minutes` menambah tabel per menit, `--series FILE` menulis deret per detik ke CSV.
- CSV Wireshark: statistik ukuran dan laju yang sama plus kolom Protocol dan pasangan alamat; ada catatan bila nomor paket terakhir tidak sama dengan jumlah baris (ekspor parsial atau terfilter).
- Tidak dihitung: flag Expert Wireshark, pembagian byte TLS vs TCP, latensi, DNS. Itu butuh dissector penuh.
- Crate baru `kit-net` (tanpa dependensi selain `serde_json`), `kit guide net`, 32 tes unit, 5 tes end-to-end. Contoh `netcli` (tanpa clap) untuk dijalankan langsung di mesin tanpa `kit`.

## 0.3.1

Perbaikan dari pemakaian `kit make` pada tugas nyata pertama (jawaban Matematika Diskrit dengan gambar pohon ASCII):

- `make`: blok kode pendek (<= 30 baris, misalnya diagram pohon) tidak lagi terpecah antar halaman; setiap baris diberi `keepNext` kecuali baris terakhir. Blok lebih panjang tetap mengalir antar halaman. Tes regresi ditambahkan.
- Dipakai juga: profil kustom `--profile FILE` tanpa sampul dan daftar isi (`[sections] cover = false, toc = false`), dan `kit check` pada hasilnya; keduanya bekerja tanpa perubahan.

## 0.3.0 (F2)

- `kit make <file.md>`: Markdown ke `.docx` deterministik. Front matter TOML (`+++`), tabel GFM dengan judul `: Judul {#tab:id}`, gambar `{#fig:id width=..}` (PNG/JPEG), rujukan silang `@tab:/@fig:/@sec:` (field Word), sitasi `[@kunci, hal. 4]` dengan `sumber.toml` bergaya APA Indonesia, daftar isi, sampul, penomoran halaman romawi/arab, daftar bernomor dan butir, kutipan, kode, tautan http/https/mailto, `<!-- pagebreak -->`. Profil format TOML (`profiles/umum.toml`, `--profile NAME|FILE`), tanpa kunci ke kampus atau dosen tertentu. Tidak menimpa tanpa `--force`.
- `kit check <file.docx|file.md>`: aturan R1 sampai R9 (rujukan, penomoran, sitasi dua arah, placeholder, format terhadap profil, loncat heading, judul tabel/gambar, sel kosong, konsistensi angka lewat `--facts`). Exit 2 bila ada temuan; `--json` tersedia.
- `kit guide make` dan `kit guide check`.
- Crate baru `kit-make`, `kit-check`; dependensi baru `toml` dan `pulldown-cmark`.
- Perbaikan `kit peek`: pada docx, paragraf tanpa `pStyle` kini memakai gaya paragraf bawaan (Normal) untuk font, ukuran, dan spasi, bukan `docDefaults`. Sebelumnya dokumen dengan spasi 1,5 pada Normal terbaca 1,0.
- Tes: 15 tes uji-ujung baru (`crates/kit-cli/tests/make_check.rs`, termasuk bentuk OOXML, determinisme, penolakan timpa, galat pemblokir, anggaran keluaran), 32 tes unit `kit-make`, 15 tes unit `kit-check`, dua golden baru. Uji ketahanan manual: 13 masukan aneh (kosong, BOM, CRLF, NUL, front matter rusak, tabel 200 kolom, emoji, HTML mentah, tautan `javascript:`/`file:`) tidak menghasilkan crash; XML semua hasil lolos `xmllint`.

Batasan yang diketahui:

- Daftar isi tidak punya nomor halaman sampai Word memperbarui field (Word menawarkannya sekali saat dibuka); `kit` tidak punya mesin tata letak.
- Gambar hanya PNG/JPEG dari folder sumber; tidak ada gambar jarak jauh, SVG, atau gambar mengambang.
- `check` pada docx membaca teks, bukan tata letak: nomor halaman, tabel yang terpecah antar halaman, dan tampilan visual tidak diperiksa.
- R3 pada docx mengandalkan gaya APA; dokumen dengan gaya sitasi lain dilewati.
- Dokumen hasil `make` sudah dibuka di LibreOffice; pembukaan di Word sendiri belum diuji di sesi pengembangan.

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
