#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cargo pkgid --package tether | sed 's/.*[#@]//')
out=release/tether

cargo build --release --locked --package tether
mkdir -p "$out"
cargo deb --package tether --no-build --deb-revision "" --output "$out/tether_${version}_amd64.deb"
cargo generate-rpm --package crates/app --output "$out/tether-${version}.x86_64.rpm"
