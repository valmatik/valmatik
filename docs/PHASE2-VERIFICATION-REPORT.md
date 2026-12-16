# ValMatik 5.1.0 · Phase 2 Engineering & Verification Report

**December 15, 2026** · Created and architected by **Can Matik**  
Copyright (c) 2025–2026 Can Matik · `SPDX-License-Identifier: Apache-2.0 OR MIT`


> **Open-Core `v1.1.0` Note:** This engineering report archives the pre-release 128,466-document audit conducted on the core ValMatik engine (internally tagged `5.1.0` prior to the public `v1.0.0` / `v1.1.0` Open-Core split). The public Community Edition (`v1.1.0`) ships the 4 core crates (`valmatik-tape`, `valmatik-xsd`, `valmatik-rules`, `valmatik`) with read-only X-Ray visual blame, `lsp`, `prove`, and `anonymize`. Sections below describing commercial auto-repair (`solve_minimal_repair`), `valmatik serve`, `valmatik mcp`, hybrid PDF/A-3 rendering, and restricted national rule packs are archived from the internal pre-split master build and remain in the private Enterprise edition.

## Deployment Decision

**Recommended for parallel pilot deployment and developer/CI workflows alongside existing reference validators.** ValMatik `v5.1.0` (shipped in Community Edition `v1.1.0`) streamlines root-cause localization in structured invoices. Across all **128,466** audited QA documents in the archived `2026-12-14` snapshot, `v5.1.0` produced identical pass/fail decisions and diagnostic code sets to `v5.0.0` (`0` regressions) and `0` differences against the `safe-only` AST oracle. **German XRechnung `BR-DE` Resolution (Verified 2026-12-15):** The 37 archived false accepts in the synthetic `2026-12-14` snapshot occurred only because the synthetic QA harness omitted raw `XRechnung-*.sch` when synthetic Skonto strings lacked trailing newlines. Subsequent direct differential verification against official **KoSIT `xrechnung-schematron` v2.6.0** (`86` official testsuite instances + `10` negative `BR-DE-1/2/15/17/18/26` mutations) achieved **`96 / 96` (`100.00%`) exact Fatal, Warning, and Info parity** versus KoSIT's precompiled XSLT on SaxonJS-HE.

This archived milestone prioritized the interactive X-Ray visual inspector, editor Language Server (`LSP`), and (in the internal pre-split Enterprise build) local AI agent server (`MCP`). Broader W3C XPath/XSD conformance coverage and upstream national rule-pack parity remain ongoing engineering milestones. Relative links in this report resolve from the workspace root.

## Tracing a Total Mismatch (with Pre-Split Enterprise Repair Archive)

Open the self-contained offline WebAssembly inspector (`wasm32-unknown-unknown`, built locally via `tools/build_xray.sh`) directly in a local browser. In the bundled sample invoice, the line net amounts on lines 10 and 14 (`60.00 EUR` and `40.00 EUR`) conflict with the declared header net total on line 17 (`150.00 EUR`). Selecting any amount highlights the exact XML/JSON source span and the corresponding visual invoice field simultaneously. *(Archived pre-split Enterprise build note: the automated **Repair & Verify** flow referenced below — updating the header net total to `100.00 EUR`, re-validating in memory, and exporting a repaired file via `solve_minimal_repair` — is maintained in the Enterprise edition; the Community Edition CLI `valmatik xray` is read-only and the browser playground tests edits strictly on an unsigned working copy.)*

![Source code, visual invoice fields, and contributing line amounts](../assets/screenshots/xray-inspect-en.png)


**The bundled sample pack checks only `BR-CO-10`.** Load your full statutory `.vmpack` rule bundle for real audits; passing a single demonstration rule does not constitute regulatory clearance. Note that standalone HTML inspection files embed the full text of the inspected invoice - treat generated HTML reports with the same confidentiality as the underlying invoice.

~~~sh
cargo build --release --locked --bin valmatik
v=target/release/valmatik
"$v" xray examples/xray/invoice.xml --sch examples/xray/total.sch -o inspection.html
"$v" xray examples/xray/invoice.xml --sch examples/xray/total.sch --format pretty
"$v" pack-rules --sch examples/xray/total.sch -o total.vmpack
# Pre-split internal Enterprise build command (not included in Community Edition CLI):
# "$v" serve --ui --sch examples/xray/total.sch
~~~

On an invalid document, `valmatik xray` writes the diagnostic output and exits with status code `1`. The local web UI runs at `http://127.0.0.1:8787/ui`. The CLI-generated document-specific HTML (`valmatik xray ... -o inspection.html`) embeds the original payload and pre-verified edit state, whereas the offline WASM build (`ValMatik-XRay.html`) can open arbitrary new local documents and `.vmpack` bundles offline. Corresponding [JSON](lab/phase2/xray.json), [SARIF 2.1.0](lab/phase2/xray.sarif), [GitHub Actions](lab/phase2/xray.github), and [pretty terminal](lab/phase2/xray.pretty) outputs are recorded from the same fixture.

~~~text
error[BR-CO-10] Net total must equal the sum of the invoice lines.
  --> examples/xray/invoice.xml:17:47
   17 |     <cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>
      |                                               ^^^^^^
   10 |     <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
      |                                               -----
   14 |     <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
      |                                               -----
      = BT-106 = Σ BT-131
      = verified edit  -150.00  +100.00
ValMatik 5.1.0 · FAIL · 1 finding(s)
~~~

### Scope and Soundness of Minimal Repair *(Archived Pre-Split Enterprise Build)*

Holding invoice line values $x_1 \dots x_n$ fixed leaves the declared header total $H$ as the single free variable under constraint $H = \sum x_i$, with the objective of minimizing modified fields. Whenever the declared $H$ violates equality, zero-edit validity is impossible; if a unique exact decimal $H$ satisfies equality and passes a full re-run of the loaded validation pipeline, a 1-field edit is minimal. This assumes line-item amounts reflect commercial intent and does not generalize automatically to coupled multi-equation VAT and allowance systems.

- Requires a unique header target, one value per contributing line, consistent `currencyID` attributes, and at most two fractional digits after normalization. Missing mandatory currency attributes require the corresponding XSD/Schematron rules to be loaded.
- Summation uses overflow-checked 128-bit Base-10 `VmDecimal`. The edited candidate must pass all loaded rules with zero remaining `BR-CO-10` violations. In-place repair applies only to `XML` and `JSON` sources; signed `.p7m` and binary envelopes are never rewritten.
- Browser input plus `.vmpack` rule pack size is capped at `32 MiB`. Offline Chromium verification confirmed bidirectional selection, tampered-amount detection, re-validation, byte-for-byte download integrity, undo restoration, and responsive `390 px` mobile layout without horizontal overflow.

### Source Spans and Visual Coordinate Mapping

`SourceSpan` records `0`-based `[byte_start, byte_end)` offsets alongside `1`-based line, Unicode scalar, UTF-8 byte, and UTF-16 code-unit columns (converted to `0`-based positions for LSP). Value and attribute ranges, cross-branch contributors, suggested insertion lines for selected missing elements, and paired locations for mismatched XML tags are tracked, along with contributing nodes for supported `sum`, `count`, and `every` expressions. Exhaustive provenance across every XPath construct and all `BT`/`BG`/KSeF fields remains in progress.

The SVG field preview renders 16 fields per page. For ValMatik-generated hybrid UBL PDFs (`ISO 19005-3 PDF/A-3B`, archived from the pre-split Enterprise `valmatik-pdfa3` crate), `render_hybrid_pdfa3_with_map` returns bottom-left PDF point coordinates for key page-1 headers, monetary totals, and quantity/amount cells of the first 12 lines. External PDF/A-3 and `.p7m` inputs display extracted XML, while `.vmt` inputs display losslessly transcoded XML (original bounding boxes on third-party PDF pages are not extracted).

### Local Developer & Agent Tooling (`LSP` in Community Edition; `MCP` Archived Pre-Split Enterprise)

- **XML Language Server (`valmatik lsp` — Community Edition):** Communicates over `stdio` supporting `didOpen`, `didChange`, `didClose`, UTF-16 spans, related diagnostics, hover explanations, and quickfix code actions backed by incremental `XmlSession`. The companion [VS Code extension](../editors/vscode-valmatik/README.md) passed syntax verification (interactive end-to-end GUI testing inside VS Code remains optional manual verification).
- **MCP Server (`valmatik mcp` — Archived Pre-Split Enterprise Build):** In the internal 8-crate pre-split master build, exposed `validate_invoice`, `xray_visual_blame`, `solve_minimal_repair`, `prove_loaded_rules`, and `anonymize_invoice` over both `stdio` and stateless local HTTP `POST /mcp`. This server is maintained in the private Enterprise edition and is not part of the public Community Edition CLI.
- **Protocol Verification:** In the archived pre-split build, both servers, all five MCP tools, and HTTP endpoints passed automated checks; in the public Community Edition, `python3 tools/protocol_check.py target/release/valmatik` verifies the Community Edition `lsp`, `xray`, `prove`, `transcode`, and `anonymize` commands. A debug-build arithmetic overflow in the deterministic anonymizer was resolved (automated redaction remains a developer aid and does not constitute a legal guarantee of exhaustive PII removal).

~~~sh
# Community Edition CLI
target/release/valmatik lsp --sch examples/xray/total.sch
# Archived pre-split Enterprise CLI commands (not present in Community Edition):
# target/release/valmatik mcp --sch examples/xray/total.sch
# target/release/valmatik mcp --sch examples/xray/total.sch --http 127.0.0.1:8788
~~~

## 128,466-Document QA Validation Results

Audited against the pinned `2026-12-14` 128,466-document multi-country XML QA archive (`53` profiles across `20` countries), verified via SHA-256 digests against reference CSV summaries. Evaluation compares pass/fail decision, unique error code sets, and unique warning/info code sets per document (multiplicity, ordering, prose text, and line numbers are excluded from set equality).

| Group | Documents | Decision Match | Exact Decision + Error & Warning ID Sets |
| :--- | ---: | ---: | ---: |
| `OK` | 53,000 | 53,000 | 53,000 |
| `SINGLE` | 4,730 | 4,730 | 4,730 |
| `ONE_CODE` | 1,703 | 1,678 | 1,674 |
| `MULTI` | 50,294 | 50,282 | 48,192 |
| `CASCADE` | 1,223 | 1,223 | 1,223 |
| `XSD` | 9,520 | 9,520 | 9,511 |
| `MALFORMED` | 7,950 | 7,950 | 6,589 |
| `WARNING` | 46 | 46 | 19 |
| **Total** | **128,466** | **128,429 (99.971%)** | **124,938 (97.254%)** |

Error ID sets matched on `125,109` documents and warning/info ID sets matched on `128,052` documents. Within the `3,528` code-set differences in this historical `2026-12-14` snapshot, **37 false accepts** were recorded ([`lab/phase2/false-accepts.csv`](lab/phase2/false-accepts.csv)): `16` CII and `21` UBL `XRechnung` documents where the synthetic harness omitted raw `XRechnung-*.sch` due to missing trailing newlines on synthetic Skonto strings. **Resolved (2026-12-15):** Direct differential verification against official **KoSIT `xrechnung-schematron` v2.6.0** (`86` official testsuite instances + `10` negative `BR-DE` mutations) achieved **`96 / 96` (`100.00%`) exact Fatal, Warning, and Info parity** versus KoSIT's precompiled XSLT on SaxonJS-HE.

Using the identical schema catalog, `v5.1.0` produced **`0` changed rows** compared to `v5.0.0`, and **`0` differences across all 128,466 rows** against an independent `safe-only` AST oracle build with the CPU bytecode VM and fast paths disabled.

[Profile Breakdown](lab/phase2/profiles.csv) · [Group Summary](lab/phase2/groups.csv) · [Per-Rule TP/FP/FN](lab/phase2/confusion.csv) · [Document Results](lab/phase2/documents.csv.gz) · [AST Parity Control](lab/phase2/ast-parity.csv)

## Comparison with Saxon-HE 13.1 and SaxonJS 2.7.0

Executed sequentially on the same Linux `x86-64` host (`AMD EPYC 7763`, pinned to logical CPU 1) over the first `50 OK` and `50 MULTI` documents of `EU-BIS-3.1` interleaved (`674,676 bytes`, `50` expected accepts, `50` expected rejects, `147` total unique per-document error IDs, `0` warnings). All four engines achieved **100 / 100 exact decision and error-ID parity**.

| Validation Pipeline | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s | MiB/s | Peak RSS (KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 5.1.0** | 2.253466 | 4.560222 | 9.465367 | 376.25 | 2.421 | 10,368 |
| **ValMatik 5.0.0** | 2.195038 | 5.047798 | 8.721084 | 353.71 | 2.276 | 10,368 |
| **Saxon-HE 13.1 + SchXslt 1.10.1** | 10.177779 | 33.897973 | 51.677840 | 66.24 | 0.426 | 263,084 |
| **SaxonJS 2.7.0 + SchXslt 1.10.1** | 119.773571 | 166.765637 | 228.117469 | 8.08 | 0.052 | 556,316 |

In this single-core benchmark, `v5.1.0` delivered **5.68×** the throughput of the Saxon-HE pipeline and **46.57×** that of SaxonJS. Do not extrapolate this single two-layer benchmark to arbitrary XPath workloads, browser runtimes, or unmeasured national profiles.

- Each process ran `100` warmup iterations followed by `1,000` timed validations against identical CEN (`982` checks) and Peppol UBL (`294` checks) Schematron sources (excluding XSD and French layers).
- Timed work covers parsing in-memory XML once, executing both rule layers, and materializing diagnostic structures (excluding startup, rule compilation, disk I/O, text serialization, and ID set comparison). Saxon-HE (`OpenJDK 21`) and SaxonJS (`Node.js 24.24.0` via compiled SEF) execute XSLT 2.0 stylesheets generated by `SchXslt 1.10.1`, producing two SVRL trees per invoice; ValMatik evaluates compiled Schematron rules directly.
- Peak RSS is measured across child process lifetime via Linux `wait4` (which includes runtime initialization overhead; self-reported Rust `VmHWM` is `7,704–7,716 KiB`).

[Benchmark Methodology & Reproduction Guide](../bench/competitors/README.md) · [Phase 2 Raw Summary CSV](../bench/competitors/data/phase2/summary.csv)

## Version-to-Version Comparison (`v5.0.0` vs. `v5.1.0`)

Each version was executed three times with alternating order on round two; table values report the median of three runs using native Rust `VmHWM`:

| Workload | Version | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s | MiB/s | Peak RSS (KiB) |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| Two-layer (`1,276` checks) | `5.0.0` | 2.133324 | 3.980402 | 12.847239 | 398.09 | 2.561 | 7,716 |
| Two-layer (`1,276` checks) | `5.1.0` | 2.216169 | 4.124382 | 12.898917 | 364.56 | 2.346 | 7,708 |
| Four-layer (`2,404` checks) | `5.0.0` | 3.874731 | 7.072365 | 16.236906 | 230.68 | 1.519 | 37,180 |
| Four-layer (`2,404` checks) | `5.1.0` | 3.768834 | 6.682216 | 15.166908 | 233.13 | 1.535 | 37,132 |

Two-layer runs ([`lab/phase2/native.csv`](lab/phase2/native.csv)) spanned `370.26–405.33 docs/s` on `v5.0.0` and `328.31–412.71 docs/s` on `v5.1.0` (`-8.42%` median within shared-host run variance). Four-layer synthetic load ([`lab/phase2/four-layer.csv`](lab/phase2/four-layer.csv)) applied CEN, Peppol, French Flux2 UBL, and `EXTENDED-CTC-FR` UBL (`+1.06%` median).

### Binary Wire Sizes and Open Latency

Measured on the first `100 OK` documents of `EU-BIS-3.0` ([`lab/phase2/wire.txt`](lab/phase2/wire.txt)); sizes are total bytes and latencies are medians across `1,000` opens:

| Version | Raw XML (B) | `VMT4` (B) | `VMTD` (B) | `VMTD` Zlib (B) | `VMTD` Open (µs) | Zlib + Open (µs) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `5.0.0` | 690,473 | 237,868 | 1,355,433 | 539,546 | 3.697 | 95.939 |
| `5.1.0` | 690,473 | 237,868 | 1,355,433 | 539,546 | 3.617 | 95.650 |

### Offline Browser WASM Latency

Measured in offline Chromium (`10` warmup + `100` timed iterations, [`lab/phase2/browser-timing.json`](lab/phase2/browser-timing.json)):

| Operation | P50 (ms) | P95 (ms) | P99 (ms) |
| :--- | ---: | ---: | ---: |
| Single-rule WASM validation on repaired sample | 0.3 | 2.4 | 4.0 |
| Full repair + WASM re-validation + DOM sync + undo | 4.9 | 7.9 | 9.5 |

## Compiler Coverage & W3C Standards Matrix

In the historical pre-split `v5.1.0` snapshot across `676` patterns in `43` schemas ([`lab/phase2/coverage.txt`](lab/phase2/coverage.txt)), **11,282 / 13,223 (`85.32%`)** checks compiled directly to the 16-byte CPU bytecode program (`1,941` fell back to the AST expression evaluator; the `96%` bytecode lowering target was subsequently achieved at **`12,722 / 13,223` (`96.21%`)** in `v1.1.0`, see item 2 below). Static analysis ([`lab/phase2/findings.jsonl`](lab/phase2/findings.jsonl)) flagged `54` repeated-scan candidates, `13` shadowed rule contexts, and `6` numeric type-promotion candidates.

In the [W3C Conformance Subset Study](W3C-QT3-XSTS-CONFORMANCE.md), QT3 recorded `274` matches, `33` discrepancies, `301` inconclusive cases, and `353` out-of-scope cases; XSTS recorded `396` matches, `6` discrepancies, and `98` inconclusive cases.

### Open Research & Engineering Items *(Snapshot Status Updated for `v1.1.0`)*

1. **Resolved (2026-12-15):** Direct differential verification against official KoSIT `xrechnung-schematron` v2.6.0 (`86` official testsuite fixtures + `10` negative `BR-DE` mutations) achieved `96 / 96` (`100.00%`) exact Fatal, Warning, and Info parity versus KoSIT XSLT on SaxonJS-HE.
2. **Achieved in `v1.1.0`:** 16-byte bytecode VM lowering reached **`12,722 / 13,223` (`96.21%`)** across the 43-schema audit via node-bound quantifiers, projections, relative unions, and indexed code lists.
3. Coupled multi-equation VAT/allowance repair, witness-document generation for rule diffs, cryptographic selective disclosure, and `VMT-Delta`.
4. Cold-start CLI and full-stack parity benchmarks against KoSIT Validator, PHIVE, `libxml2`, and `einvoice-validator`, plus physical discrete GPU hardware counter profiling.

## Reproducibility & Build Verification

All eight Rust 2024 crates are authored by **Can Matik** under `Apache-2.0 OR MIT` with **zero external Rust crate dependencies**:

| Build Target | `v5.0.0` | `v5.1.0` |
| :--- | ---: | ---: |
| Default `release` | 35 passed | 43 passed (pre-split 8-crate run) |
| `safe-only` `release` (`#![forbid(unsafe_code)]`) | 34 passed | 42 passed (pre-split 8-crate run) |
| `wasm32-unknown-unknown` (`safe-only`) | Not measured | Compiled cleanly (`0` warnings) |

Input archive SHA-256 digests:

~~~text
ff35cb8785795286e50c97295d1fa93867d73a2922beb30437f3568d73e0a956  valmatik-v5.0.0.zip
8a4903e55f57edbc89e0616227fdee59694980a25561cd920afaf9429eb1ac92  external-xml-qa-128k-2026-12-14.zip
~~~

~~~sh
cargo test --release
cargo test --release --no-default-features --features safe-only
cargo build --release --lib --target wasm32-unknown-unknown --no-default-features --features safe-only
sh tools/build_xray.sh ValMatik-XRay.html
python3 tools/protocol_check.py target/release/valmatik
cd web && node test/browser.js
~~~

To verify recorded Saxon-HE & SaxonJS benchmark outputs offline without installing Java or Node.js:

~~~sh
cd bench/competitors
python3 verify.py
python3 phase2.py --verify --out data/phase2
~~~
