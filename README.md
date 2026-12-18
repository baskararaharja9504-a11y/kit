# kit

Toolkit Rust untuk kerja mahasiswa (tugas, ngoding, riset, data) dengan satu prinsip utama: **output sedikit, hasil deterministik, hemat limit**. Rancangan lengkap ada di [DESIGN.md](DESIGN.md).

## Status

v0.1 (F0): kerangka, `kit doctor`, `kit guide`. Modul lain (`peek`, `make`, `check`, `calc`) dibangun saat tugas nyata membutuhkannya.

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
