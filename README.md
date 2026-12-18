# kit

Toolkit Rust untuk kerja mahasiswa (tugas, ngoding, riset, data) dengan satu prinsip utama: **output sedikit, hasil deterministik, hemat limit**. Rancangan lengkap ada di [DESIGN.md](DESIGN.md).

## Status

v0.2 (F1): kerangka, `kit doctor`, `kit guide`, `kit peek` (pdf, docx, xlsx, csv, pptx, ipynb, zip, folder). Modul lain (`make`, `check`, `calc`) dibangun saat tugas nyata membutuhkannya.

```sh
kit peek laporan.pdf                 # ringkasan <= 40 baris
kit peek data.xlsx --section '#2'    # sheet kedua
kit peek tugas.zip --find 'TODO'     # maks 5 hasil + lokasi
kit guide peek                       # semua opsi dan id seksi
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
