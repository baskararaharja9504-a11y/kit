#!/bin/sh
# Unduh rilis terbaru kit, verifikasi SHA-256, pasang ke ~/.local/bin.
# Sengaja shell biasa: kit belum ada saat skrip ini dijalankan.
set -eu

REPO="baskararaharja9504-a11y/kit"
BASE="https://github.com/$REPO/releases/latest/download"
BIN_DIR="${KIT_BIN_DIR:-$HOME/.local/bin}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) T="x86_64-unknown-linux-musl" ;;
  *) echo "unsupported platform: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
ASSET="kit-$T.tar.gz"

curl -fsSL --max-time 120 -o "$TMP/$ASSET" "$BASE/$ASSET"
curl -fsSL --max-time 60 -o "$TMP/SHA256SUMS" "$BASE/SHA256SUMS"

( cd "$TMP" && grep " $ASSET\$" SHA256SUMS | sha256sum -c - >/dev/null ) \
  || { echo "checksum mismatch" >&2; exit 2; }

mkdir -p "$BIN_DIR"
tar -xzf "$TMP/$ASSET" -C "$BIN_DIR" kit
chmod +x "$BIN_DIR/kit"
"$BIN_DIR/kit" --version
