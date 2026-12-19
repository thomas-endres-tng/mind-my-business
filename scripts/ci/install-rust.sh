#!/usr/bin/env bash
# Installs rustup from a pinned release after verifying its SHA-256 checksum,
# then the toolchain pinned in rust-toolchain.toml. Used by runners without rustup.
#
# Usage: source scripts/ci/install-rust.sh [extra-target...]
#
# To update: pick a version from https://static.rust-lang.org/rustup/archive/
# and copy the checksums from <version>/<host>/rustup-init[.exe].sha256.

set -euo pipefail

RUSTUP_VERSION="1.29.4"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    host="x86_64-unknown-linux-gnu"; exe="rustup-init"
    sha256="dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13" ;;
  Darwin-arm64)
    host="aarch64-apple-darwin"; exe="rustup-init"
    sha256="217d1f3386b158fa54c14e234bf59b060abfb955d511e2603e94ace0467796f8" ;;
  Darwin-x86_64)
    host="x86_64-apple-darwin"; exe="rustup-init"
    sha256="f97e49b1b02ec47930267463c8f1167971e1cef8b664ef98eabb891cdd420d40" ;;
  MINGW64_NT*-x86_64 | MSYS_NT*-x86_64 | CYGWIN_NT*-x86_64)
    host="x86_64-pc-windows-msvc"; exe="rustup-init.exe"
    sha256="0dc87b5146cae6cc2f7dd73ba0c44d5937cdbb50b3937d6a5bb3b9a8f303876b" ;;
  *)
    echo "install-rust.sh: unsupported runner $(uname -s)-$(uname -m)" >&2
    exit 1 ;;
esac

if ! command -v rustup >/dev/null 2>&1; then
  workdir="$(mktemp -d)"
  curl --proto '=https' --tlsv1.2 -sSfL -o "$workdir/$exe" \
    "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/$host/$exe"
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$workdir/$exe" | cut -d' ' -f1)"
  else
    actual="$(shasum -a 256 "$workdir/$exe" | cut -d' ' -f1)"
  fi
  if [[ "$actual" != "$sha256" ]]; then
    echo "install-rust.sh: checksum mismatch for $exe ($actual)" >&2
    exit 1
  fi
  chmod +x "$workdir/$exe"
  "$workdir/$exe" -y --no-modify-path --profile minimal --default-toolchain none
  rm -rf "$workdir"
fi

export PATH="$HOME/.cargo/bin:$PATH"
# Reads the channel and components from rust-toolchain.toml.
rustup toolchain install
for target in "$@"; do
  rustup target add "$target"
done
