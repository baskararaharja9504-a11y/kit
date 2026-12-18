# kit

Toolkit Rust untuk kerja mahasiswa (tugas, ngoding, riset, data) dengan satu prinsip utama: **output sedikit, hasil deterministik, hemat limit**. Rancangan lengkap ada di [DESIGN.md](DESIGN.md).

## Status

v0.4: kerangka, `kit doctor`, `kit guide`, `kit peek` (pdf, docx, xlsx, csv, pptx, ipynb, zip, folder), `kit make` (Markdown ke docx), `kit check` (pemeriksa docx/Markdown) dan `kit net` (statistik capture pcap/pcapng/CSV Wireshark). Modul lain (`calc`) dibangun saat tugas nyata membutuhkannya.

```sh
kit peek laporan.pdf                 # ringkasan <= 40 baris
kit peek data.xlsx --section '#2'    # sheet kedua
kit peek tugas.zip --find 'TODO'     # maks 5 hasil + lokasi
kit guide peek                       # semua opsi dan id seksi
kit make laporan.md                  # laporan.docx: sampul, daftar isi, keterangan, sitasi
kit check laporan.docx --profile umum   # rujukan, penomoran, sitasi, placeholder, format
kit net capture.pcapng --local 192.168.1.15 --minutes   # paket, Mbps, conversation, anomali mu-2sd
kit guide make                       # dialek Markdown dan profil
```

## Pasang (Linux x86_64 / WSL)

```sh
git clone --depth 1 https://github.com/baskararaharja9504-a11y/kit
sh kit/scripts/bootstrap.sh
kit doctor
```

Skrip mengunduh rilis terbaru, memverifikasi SHA-256, dan memasang `kit` ke `~/.local/bin`. Untuk Windows, unduh `kit-x86_64-pc-windows-msvc.zip` dari halaman Releases dan cocokkan dengan `SHA256SUMS`.

## Build dari source

```sh
cargo build --release -p kit-cli      # hasil: target/release/kit
cargo test
```

## Prinsip keamanan

- Tanpa kode jaringan (CI memeriksa pohon dependensi).
- Menulis hanya di folder kerja; tidak menimpa tanpa `--force`.
- Tanpa `unsafe`.
- Data pribadi tidak disimpan di repo ini.

Lisensi: MIT.
