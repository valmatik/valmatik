#!/usr/bin/env bash
set -euo pipefail
root="$PWD/formal"
cd "$RUNNER_TEMP/aeneas/backends/lean"
sudo apt-get update -qq
sudo apt-get install -y elan
elan default "$(cat lean-toolchain)"
lake exe cache get
curl -fsSL --retry 3 "https://github.com/AeneasVerif/aeneas/releases/download/nightly-2026.12.16-ab0f217/lean-build-aeneas-x86_64-unknown-linux-gnu.tar.gz" -o cache.tar.gz
echo "53e61908364f8758e9c0e82e0c6ba003b468e47cbedd41365bc54d4a0603b0ef  cache.tar.gz" | sha256sum -c -
lake unpack cache.tar.gz
cp "$root/Kernels.lean" .
lake env lean -o .lake/build/lib/lean/Kernels.olean Kernels.lean
cp "$root/Proofs.lean" .
lake env lean -DwarningAsError=true -o .lake/build/lib/lean/Proofs.olean Proofs.lean
cp "$root/Graph.lean" .
lake env lean Graph.lean
cp graph.json "$root/"
echo "Verified rounding_error and add_units_exact from extracted Rust"
