#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cargo pkgid --package tether | sed 's/.*[#@]//')
out=release/tether

RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked --package tether
mkdir -p "$out"
makensis -V2 \
  "-DVERSION=$version" \
  "-DBINARY=$(cygpath -w "$PWD/target/release/tether.exe")" \
  "-DICON=$(cygpath -w "$PWD/build/icons/icon.ico")" \
  "-DOUT=$(cygpath -w "$PWD/$out/Tether_${version}_x64-setup.exe")" \
  packaging/windows/installer.nsi
