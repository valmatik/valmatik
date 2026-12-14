# Changelog

All notable changes to the ValMatik Open-Core Community Edition are documented in this file.

## [1.0.0] - 2026-12-15

Initial public open-source release (`Apache-2.0 OR MIT`) of the 4-crate zero-dependency Rust 2024 and WebAssembly e-invoicing validation engine.

### Added
- **`valmatik-tape`**: 4-tier SIMD XML/JSON `DocumentTape` (`AVX-512BW`, `AVX2`, `NEON`, `WASM128`, plus pure-safe scalar fallback), W3C XML 1.0 well-formedness guards, exact 128-bit base-10 `VmDecimal`, lossless `XML <-> .vmt (VMT\x04) <-> JSON` transcoding, zero-copy `VMTD` (`BorrowedTape`) with Zlib framing, and Factur-X PDF/A-3 XML extraction.
- **`valmatik-xsd`**: `#![forbid(unsafe_code)]` multi-file W3C XSD 1.0 validator with `SourceSpan` UTF-8/UTF-16 tracking and linear-time zero-ReDoS Thompson NFA regex matching.
- **`valmatik-rules`**: `#![forbid(unsafe_code)]` 16-byte aligned XPath 2.0 / ISO Schematron (`queryBinding="xslt2"`) bytecode VM (`85.32%` lowering rate across 43 audited schemas), dual numeric precision (`ExactDecimal` and `--xpath20-strict` for CEN EN 16931 Issue #526), compile-time static rule prover (`valmatik prove`), `.vmpack` binary rule bundles, and rule-less `<pattern>` global `<let>` variable promotion.
- **`valmatik` CLI & Libraries**: `validate`, `xray` (Read-Only Visual Blame in `html`, `pretty`, `json`, `sarif`, and `github` formats), `transcode`, `prove`, offline GDPR/KVKK `anonymize`, `lsp` (with companion VS Code extension in `editors/vscode-valmatik`), `pack-rules`, `transpile-vmql`, multi-core `qa-bench` / `diff`, `wasm32-unknown-unknown` build target, C-ABI shared library (`bindings/python/valmatik.py`), and native Node-API v8 addon (`bindings/node/valmatik.mjs`).
- **Verification & Benchmarks**: Reproducible single-core competitor benchmark suite vs. Saxon-HE 13.1 and SaxonJS 2.7.0 (`bench/competitors/`), 128,466-document QA audit artifacts (`docs/lab/phase2/`), W3C QT3/XSTS conformance subset report, and upstream shadowed Schematron rule advisory.
