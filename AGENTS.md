# AGENTS.md — ValMatik Community Edition (Open-Core Rust 2024 & WebAssembly)

Instructions for cloud and local coding agents (OpenAI Codex Cloud, Google Antigravity, Claude Code, and IDE assistants).

## 1. Architecture & Zero-Dependency Contract

ValMatik Community Edition (`Apache-2.0 OR MIT`) is a 4-crate **zero-external-Rust-dependency** workspace:
- `crates/valmatik-tape` — SIMD XML/JSON `DocumentTape`, `.vmt` (`VMT\x04`) binary wire, 128-bit `VmDecimal`, read-only Factur-X PDF XML extractor.
- `crates/valmatik-xsd` — Always `#![forbid(unsafe_code)]` W3C XSD 1.0 validator + Thompson NFA regex engine.
- `crates/valmatik-rules` — Always `#![forbid(unsafe_code)]` 16-byte XPath 2.0 / ISO Schematron bytecode VM, `prove`, `.vmpack`.
- `crates/valmatik` — CLI (`validate`, `transcode`, `xray`, `prove`, `anonymize`, `lsp`, `qa-bench`), WASM32 build, C-ABI, Node-API.
- `web/` — Open-source browser X-Ray WASM UI source (do **not** put private site admin panels, CRM tables, or API secrets here).

**Hard Rules:**
1. **Zero external Rust crates** in `Cargo.toml` — preserve zero-dependency std-only Rust 2024 across all 4 crates.
2. **100% English** across code, docs, tests, comments, and UI.
3. **Zero real customer PII** in fixtures or tests — synthetic `CC0-1.0` or verified redistributable official samples only.
4. **Permissive rules only:** `rules/` may only contain redistributable open standards (`CEN EN 16931`, `OpenPeppol BIS`). See `docs/ARTIFACT_LICENSES.md`.
5. **Public Changelog Discipline:** Every user-facing feature, engine fix, or release PR must add a concise English entry under `## [Unreleased]` in `CHANGELOG.md` (Keep-a-Changelog format: `Added`, `Changed`, `Fixed`). Keep internal or commercial notes strictly out of this repository.

## 2. Research-First Protocol for `web/` & Tooling

- Before editing HTML, CSS, or browser JS under `web/`, run **Modern Web Guidance** (`npx -y modern-web-guidance@latest search "<query>"` → `retrieve "<id>"`).
- When updating JS tooling (`web/package.json` — CodeMirror, esbuild, Playwright), query **Context7 MCP** (`resolve-library-id` → `query-docs` with the exact pinned version) rather than relying on stale training memory.

## 3. Mandatory Verification Commands (Run Before Any PR)

```bash
cargo test --locked --release
cargo test --locked --release --no-default-features --features safe-only
cargo build --locked --release --lib --target wasm32-unknown-unknown --no-default-features --features safe-only
cargo build --locked --release --bin valmatik
python3 tools/protocol_check.py target/release/valmatik
python3 tools/verify_public_artifacts.py
python3 tools/audit_public_boundary.py .
```
