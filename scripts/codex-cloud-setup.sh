#!/usr/bin/env bash
# Cloud container setup script for ValMatik Community Edition (Codex Cloud / Antigravity Cloud)
set -euo pipefail

echo "[valmatik] Rust: $(rustc --version) | Cargo: $(cargo --version)"
rustup target add wasm32-unknown-unknown
python3 tools/audit_public_boundary.py .
python3 tools/verify_public_artifacts.py
echo "[valmatik] Cloud environment ready."
