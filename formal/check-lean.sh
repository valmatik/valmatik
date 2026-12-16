#!/usr/bin/env bash
set -euo pipefail
root="$PWD/formal"
cd "$RUNNER_TEMP/aeneas/backends/lean"
sudo apt-get update -qq
sudo apt-get install -y elan
elan default "$(cat lean-toolchain)"
lake exe cache get
cp "$root/Kernels.lean" .
lake env lean -o Kernels.olean Kernels.lean
cp "$root/Proofs.lean" .
lake env lean --wfail Proofs.lean
