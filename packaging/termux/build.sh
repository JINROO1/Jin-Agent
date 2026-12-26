#!/usr/bin/env bash
set -euo pipefail

# Build helper for Termux (Android aarch64) using native Cargo toolchain.
if ! command -v cargo >/dev/null 2>&1; then
  pkg update -y && pkg install -y rust git pkg-config
fi

cargo build --release --locked -p jin-cli
install -Dm755 target/release/jin "${PREFIX:-/usr/local}/bin/jin"
echo "Installed jin to ${PREFIX:-/usr/local}/bin/jin"
