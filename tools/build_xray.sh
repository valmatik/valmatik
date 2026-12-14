#!/bin/sh
# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
set -eu
cargo build --locked --release --bin valmatik
target/release/valmatik pack-rules --sch examples/xray/total.sch -o target/total.vmpack
cargo rustc -p valmatik --locked --release --target wasm32-unknown-unknown --lib --no-default-features --features safe-only -- -C link-arg=--export-all
python3 tools/offline_xray.py target/wasm32-unknown-unknown/release/valmatik.wasm target/total.vmpack examples/xray/invoice.xml "${1:-ValMatik-XRay.html}"
