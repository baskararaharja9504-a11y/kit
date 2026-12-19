# kit

Toolkit Rust untuk kerja mahasiswa (tugas, ngoding, riset, data) dengan satu prinsip utama: **output sedikit, hasil deterministik, hemat limit**. Rancangan lengkap ada di [DESIGN.md](DESIGN.md).

## Status

v0.6: kerangka, `kit doctor`, `kit guide`, `kit peek` (pdf, docx, xlsx, csv, pptx, ipynb, zip, folder), `kit make` (Markdown ke docx), `kit check` (pemeriksa docx/Markdown), `kit net` (statistik capture pcap/pcapng/CSV Wireshark), `kit nb2pdf` (notebook ke PDF bergaya print Colab, tanpa kode terpotong) dan `kit calc` (stats, subnet, base, modular, fin, score). Modul lain (mis. xlsx) dibangun saat tugas nyata membutuhkannya.

```sh
kit peek laporan.pdf                 # ringkasan <= 40 baris
kit peek data.xlsx --section '#2'    # sheet kedua
kit peek tugas.zip --find 'TODO'     # maks 5 hasil + lokasi
kit guide peek                       # semua opsi dan id seksi
kit make laporan.md                  # laporan.docx: sampul, daftar isi, keterangan, sitasi
kit check laporan.docx --profile umum   # rujukan, penomoran, sitasi, placeholder, format
kit net capture.pcapng --local 192.168.1.15 --minutes   # paket, Mbps, conversation, anomali mu-2sd
kit nb2pdf tugas.ipynb               # tugas.pdf seperti print Colab, tanpa kode terpotong (butuh Chrome/Chromium/Edge)
kit nb2pdf tugas.ipynb -o tugas.html # hanya HTML, tanpa browser
kit calc                             # daftar hitungan: stats subnet base modular fin score
kit calc subnet.vlsm 192.168.1.0/24 100 50 20 2   # rencana VLSM
kit calc fin.bep 10000000 50000 30000              # BEP unit dan rupiah
kit calc modular.crt 2 3 3 5 2 7                   # x = 23 (mod 105)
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

## Merilis versi baru

Rilis dibuat oleh workflow `release` (`.github/workflows/release.yml`), bukan dari mesin lokal. Workflow membangun binary Linux (musl) dan Windows, membuat `SHA256SUMS`, lalu menerbitkan GitHub Release dengan `GITHUB_TOKEN` bawaan Actions. Tidak ada token atau kunci yang disimpan di repo.

1. Naikkan versi di `Cargo.toml` (workspace), jalankan `cargo build` agar `Cargo.lock` ikut berubah, lalu tambahkan entri di `CHANGELOG.md`.
2. Buat branch, commit, push, dan buka PR ke `main`. Tunggu CI hijau (fmt, clippy `-D warnings` dengan Rust stable terbaru, test).
3. Squash-merge PR. Tag rilis menunjuk commit `main` saat workflow berjalan, jadi merge harus selesai lebih dulu.
4. Picu workflow secara manual. Push tag juga memicunya, tetapi dari sesi Claude ditolak GitHub (403), jadi pakai `workflow_dispatch`:

   ```sh
   gh api -X POST repos/baskararaharja9504-a11y/kit/actions/workflows/release.yml/dispatches \
     -f ref=main -f 'inputs[tag]=vX.Y.Z'
   ```

   Alternatif lewat browser: tab Actions, pilih `release`, Run workflow, isi `tag`.
5. Pantau hasilnya (beberapa menit), lalu pasang rilis baru dengan `scripts/bootstrap.sh`:

   ```sh
   gh api 'repos/baskararaharja9504-a11y/kit/actions/workflows/release.yml/runs?per_page=1' \
     --jq '.workflow_runs[0] | [.status, .conclusion] | @tsv'
   gh release view vX.Y.Z --repo baskararaharja9504-a11y/kit
   ```

Catatan untuk sesi Claude: panggilan memakai REST (`gh api`), karena GraphQL diblokir proxy sehingga `gh pr create` dan `gh auth status` tidak andal. `GH_TOKEN` di environment hanya placeholder dan `gh auth status` melaporkannya invalid, tetapi panggilan REST tetap diterima atas nama akun pemilik repo. Merge dan rilis dilakukan setelah pemilik repo menyetujui di chat.

## Prinsip keamanan

- Tanpa kode jaringan (CI memeriksa pohon dependensi).
- Menulis hanya di folder kerja; tidak menimpa tanpa `--force`.
- Tanpa `unsafe`.
- Data pribadi tidak disimpan di repo ini.

Lisensi: MIT.
