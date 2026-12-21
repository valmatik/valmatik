<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/brand/logo-light.svg">
  <img alt="ValMatik" src="assets/brand/logo-light.svg" width="340">
</picture>

**A new era in e-invoice validation.**

<br>

[![CI](https://github.com/valmatik/valmatik/actions/workflows/ci.yml/badge.svg)](https://github.com/valmatik/valmatik/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/valmatik.svg?style=flat-square)](https://crates.io/crates/valmatik)
[![docs.rs](https://img.shields.io/docsrs/valmatik?style=flat-square)](https://docs.rs/valmatik)
[![License: Apache-2.0 OR MIT](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-slate?style=flat-square)](LICENSE)

[Website](https://valmatik.com) | [Validation guide](https://valmatik.com/docs/) | [Contact](https://valmatik.com/#contact) | [Live WASM Playground](https://valmatik.com/#playground) | [90s Launch Film](https://valmatik.com/#overview) | [Benchmarks](#benchmarks-valmatik-110-vs-xslt-30-multi-core-and-single-core) | [Competitor Comparison](#comparison-with-other-validation-engines) | [128K Conformance](#128466-document-conformance-and-throughput) | [Quickstart](#quickstart) | [X-Ray Inspector](#valmatik-x-ray-inspector) | [Workspace](#4-crate-open-core-workspace)

</div>

**ValMatik 1.1.1** is a zero-dependency Rust 2024 and WebAssembly validation engine for electronic invoicing (`EN 16931` and `Peppol BIS 3.0 / 3.1`). It implements W3C XML 1.0 well-formedness checking, W3C XSD 1.0 validation, and an ISO Schematron (`queryBinding="xslt2"` and `xslt3` / XPath 3.1 core) 16-byte bytecode VM in four crates with zero third-party Rust dependencies. The zero-dependency guarantee applies to all four Rust crates (`Cargo.toml`), including a pure-Rust `#![forbid(unsafe_code)]` RFC 1950/1951 Zlib/DEFLATE codec (`crates/valmatik-tape/src/flate.rs`, zero `libz` C FFI); the optional `web/` browser playground frontend uses standard JavaScript build tooling (`esbuild`, `CodeMirror`).

It compiles natively for Linux, macOS, and Windows, targets `wasm32-unknown-unknown` for offline browser inspection, and builds under `#![forbid(unsafe_code)]` via `--features safe-only`. Try the zero-upload WebAssembly inspector or watch the 90-second launch film at **[valmatik.com](https://valmatik.com)**.

<div align="center">
  <img src="assets/brand/architecture-pipeline.png" alt="ValMatik 4-stage validation pipeline" width="880">
</div>

---

## Benchmarks: ValMatik 1.1.0 vs. XSLT 3.0 (Multi-Core and Single-Core)

Measured on **`AMD Ryzen 7 9700X` (8 cores / 16 threads, Windows 11 x86-64)** after the `v1.1.0` `96.21%` bytecode lowering and XPath 3.1 / ISO Schematron 2020 revisions. All 15 runs validated the **22 public in-repo UBL fixtures** (`229,684 bytes`) against `CEN-EN16931-UBL.sch` + `PEPPOL-EN16931-UBL-2026-05.sch` (`1,141` checks) using current XSLT 3.0 toolchains (**`SchXslt2 1.11.4`**, **`Saxon-HE 13.1`**, **`SaxonJS 2.7.0`**, **`SaxonJS-HE 3.0.0-beta2`**, plus `SchXslt 1.10.1` XSLT 2.0 for reference). Rust worker startup was timed. Node startup measured engine and SEF loading.

Every engine produced **`22 / 22` exact fatal, warning, and info rule-ID parity** against the reference baseline.

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/charts/saxon-benchmark-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/charts/saxon-benchmark-light.svg">
  <img alt="ValMatik 1.1.0 vs Saxon-HE 13.1, SaxonJS 2.7.0, and SaxonJS-HE 3.0.0-beta2 multi-core and single-core XSLT 3.0 benchmark" src="assets/charts/saxon-benchmark-light.svg" width="880">
</picture>
</div>

**Archived single runs.** The extended JVM warmup control below reached 1,900.80 docs/s at 16T. See the [repeated benchmark protocol](bench/competitors/README.md#repeated-measurements-on-github-actions) for new measurements.

| Engine and Pipeline | XSLT | Threads | Compile | P50 Latency | P99 Latency | Throughput | Bandwidth | Peak RAM (OS) | Scaling | Relative |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **1T** | **7.2 ms** | **0.744 ms** | **6.556 ms** | **861.74 docs/s** | **8.58 MiB/s** | **15.7 MiB** | 1.00x | **1.00x (1T)** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **8T** | **7.3 ms** | **1.002 ms** | **8.229 ms** | **5,516.72 docs/s** | **54.93 MiB/s** | **20.5 MiB** | **6.40x** | **1.00x (8T)** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **16T** | **7.1 ms** | **1.608 ms** | **13.060 ms** | **6,787.58 docs/s** | **67.58 MiB/s** | **24.0 MiB** | **7.88x** | **1.00x (16T)** |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 1T | 1,476.1 ms | 1.668 ms | 13.642 ms | 394.97 docs/s | 3.93 MiB/s | 621.6 MiB | 1.00x | 2.18x slower |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 8T | 1,551.9 ms | 3.527 ms | 39.626 ms | 1,403.76 docs/s | 13.98 MiB/s | 701.7 MiB | 3.55x | 3.93x slower |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 16T | 1,523.3 ms | 6.172 ms | 76.544 ms | 1,388.66 docs/s | 13.83 MiB/s | 973.1 MiB | 3.52x | 4.89x slower |
| **Saxon-HE 13.1 + SchXslt 1.10.1** (OpenJDK 17) | XSLT 2.0 | 16T | 1,111.5 ms | 5.981 ms | 88.785 ms | 1,316.04 docs/s | 13.10 MiB/s | 753.9 MiB | 3.28x | 5.16x slower |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 1T | 229.4 ms | 64.348 ms | 383.112 ms | 11.89 docs/s | 0.12 MiB/s | 594.8 MiB | 1.00x | 72.5x slower |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 152.9 ms | 267.157 ms | 1,369.087 ms | 48.66 docs/s | 0.49 MiB/s | 6,747.8 MiB | 4.09x | 139.5x slower |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 1T | 197.6 ms | 193.344 ms | 458.288 ms | 4.68 docs/s | 0.05 MiB/s | 918.6 MiB | 1.00x | 184.1x slower |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 123.2 ms | 955.181 ms | 2,700.301 ms | 15.19 docs/s | 0.15 MiB/s | 8,267.6 MiB | 3.25x | 446.8x slower |

### Benchmark Notes and Reproduction

- **Multi-core scaling & memory footprint:** ValMatik shares one immutable compiled bytecode VM across all threads (`15.7 MiB` at 1T -> `24.0 MiB` at 16T), reaching **`6,787.58 docs/s`** (`7.88x` scaling) at **`40.5x` lower peak RAM** than `Saxon-HE 13.1` XSLT 3.0 (`973.1 MiB`) and **`281x–344x` lower peak RAM** than 16-worker `SaxonJS` (`6.59–8.07 GiB`). Rule compilation from raw `.sch` takes `7.2 ms` vs. `1,476.1 ms` in Saxon-HE.
- **JVM Tuning Control (`-Xmx` + `5,500`-doc C2 warmup):** Re-running `Saxon-HE 13.1 + SchXslt2 1.11.4` on the same host with `250` warmup passes (`5,500` validations, `22/22` parity, zero OOM) lifted 16T default-heap throughput to **`1,900.80 docs/s`** (`P50 = 4.965 ms`, `1,022.4 MiB` OS Peak — ValMatik remains **`3.57x` faster** at **`42.6x` lower RAM**). Adding explicit heap caps reduced OS Peak Working Set to `402.6 MiB` at `-Xmx128m` (`1,619.82 docs/s`, `4.19x` slower / `16.8x` RAM) and `355.0 MiB` at `-Xmx96m` (`1,187.54 docs/s`, `5.72x` slower / `14.8x` RAM). Full control table in [`bench/competitors/README.md`](bench/competitors/README.md#supplemental-jvm-tuning-control--xmx--extended-c2-warmup).
- **Archived v1.0.0 Linux EPYC baseline (`phase2`):** On pinned single-core Linux `x86-64` (`AMD EPYC 7763`, `100` `EU-BIS-3.1` invoices, `1,276` checks, `100/100` parity), ValMatik ran **`376.25 docs/s`** (`10.1 MiB` child RSS / `7.5 MiB` `VmHWM`) vs. **`66.24 docs/s`** (`256.9 MiB`, `5.68x` slower) on `Saxon-HE 13.1 + SchXslt 1.10.1` and **`8.08 docs/s`** (`543.3 MiB`, `46.57x` slower) on `SaxonJS 2.7.0`.
- **Fairness caveats:** Timed execution excludes rule compilation, XSD validation and disk I/O. Rust thread startup was timed. The Node compile column measures engine and SEF loading. `SchXslt` / `SchXslt2` materialize two SVRL XML trees per document, whereas ValMatik writes findings directly into native diagnostic structs. Do not generalize this two-layer Peppol benchmark to arbitrary XSLT 3.0 workloads.
- **Offline verification (no JVM or Node required):**
  ```bash
  python3 bench/competitors/bench_v110.py --verify --out bench/competitors/data/v110
  python3 bench/competitors/phase2.py --verify --out bench/competitors/data/phase2
  ```
- Full benchmark harnesses (`bench_v110.rs`, `BenchMulti.java`, `bench_multi.mjs`, `bench_v110.py`, `phase2.py`), all 15-run v1.1.0 rows (`1T/8T/16T`), and raw per-document TSV logs live in [`bench/competitors/`](bench/competitors/README.md).

---

## Comparison with Other Validation Engines

XSD-only parsers (`libxml2`, `Apache Xerces`), XSLT/XPath processors (`Saxon-HE`, `SaxonJS`), and full multi-layer validators (`ValMatik`, `PHIVE`, `KoSIT Validator`) solve different layers of the stack. The table below compares them honestly across workload capabilities and runtime cost. See [`docs/VALIDATOR_COMPARISON.md`](docs/VALIDATOR_COMPARISON.md) for expanded notes.

| Engine | Language / Runtime | License | XPath Coverage | W3C XSD | ISO Schematron | Cold Start / Peak RAM | Browser WASM | Zero-ReDoS Regex | Best Fit and Known Trade-Offs |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **ValMatik 1.1.1** (Community Edition) | Rust 2024 (0 external crates) | Apache-2.0 OR MIT | XPath 2.0 / 3.1 core (96.21% bytecode lowered, AST fallback) | W3C XSD 1.0 (catalog-free) | Native `.sch`, `VM-QL`, `.vmpack` | < 1 ms / ~10 MiB | Yes (`wasm32`, `safe-only`, ~1.10 MiB) | Yes (Thompson NFA) | Fast native/WASM/FFI validation with exact 128-bit decimal, byte-exact spans, X-Ray Reasoner diagnostics, and verified 96/96 KoSIT XRechnung v2.6.0 parity. Does not cover full XSLT 3.0 or XSD 1.1. |
| **Saxon-HE 13.1** | Java / .NET | MPL-2.0 | Full XPath 3.1 | None (pair with Xerces) | Via SchXslt / XSLT2 | 300-800 ms JVM / ~257 MiB (archived phase2) | No | Engine-dependent | Reference oracle for XSLT 2.0/3.0 and full XPath 3.1 semantics. High memory footprint per container; no built-in XSD. |
| **SaxonJS 2.7.0** | JavaScript (Node.js / Browser) | Proprietary (Saxonica) | XPath 3.1 (via SEF) | None | Via pre-compiled SEF | High (Node + SEF load) / ~543 MiB (archived phase2) | Yes (JS runtime) | JS RegExp | Runs pre-compiled XSLT/Schematron SEF packages in Node/browser, but measured 8.08 docs/s on the archived phase2 workload. |
| **Saxon-PE / EE / SaxonC** | Java / .NET / C++ | Commercial (Saxonica) | Full XPath 3.1 + HOF | W3C XSD 1.0 and 1.1 | Via SchXslt / compiled XSLT | Moderate-High (JVM or GraalVM native) | No | Engine-dependent | Complete commercial standard for schema-aware XSLT 3.0 and XSD 1.1. Requires paid per-core/commercial licensing. |
| **PHIVE + ph-schematron** | Java 21 | Apache-2.0 | XPath 1.0/2.0/3.1 (via Saxon-HE) | W3C XSD 1.0 (Xerces) | Pure, SchXslt, XSLT2 | High JVM cold start; fast warm | No | Java Pattern | Broadest open-source Java country rule catalog (`phive-rules`, 25+ profiles). Requires a persistent JVM service for low latency. |
| **KoSIT Validator** | Java (Xerces + Saxon-HE) | Apache-2.0 | XPath 2.0/3.1 (via Saxon-HE) | W3C XSD 1.0 (Xerces) | Pre-compiled XSLT (`scenarios.xml`) | High JVM cold start (use daemon) | No | Java Pattern | Official German XRechnung reference validator with official KoSIT preprocessing scenarios. Heavy JVM footprint for serverless/edge. |
| **libxml2** | C | MIT | XPath 1.0 only | W3C XSD 1.0 (partial gaps) | Legacy XPath 1.0 only | < 1 ms / low | Via Emscripten | Backtracking | Fast C XML/XSD parser, but cannot run modern XPath 2.0 / `xslt2` Schematron rules required by EN 16931 and Peppol BIS 3. |
| **Apache Xerces** | Java / C++ | Apache-2.0 | Minimal (XSD 1.1 assertions in Xerces-J) | Full XSD 1.0 and 1.1 (Java) | None | High (Java) / Low (C++) | No | Engine-dependent | Reference W3C XSD validator only; requires a separate Schematron/XSLT engine for business rules. |

---

## 128,466-Document Conformance and Throughput

The ValMatik core engine was audited against **128,466** synthetic XML test documents spanning **53 profiles across 20 jurisdictions** (`923.37 MiB` total XML, zero customer data). Against an independent `--features safe-only` AST oracle build (with CPU bytecode VM and fast paths disabled), the engine produced **0 row differences across all 128,466 documents**.

| Test Group | Documents | Pass/Fail Decision Match | Exact Decision + Error & Warning ID Sets | Notes |
| :--- | ---: | ---: | ---: | :--- |
| `OK` (Valid Invoices & Credit Notes) | 53,000 | **53,000 (100.00%)** | **53,000 (100.00%)** | Zero false positives across all 53 profiles |
| `SINGLE` (Single-Field Mutations) | 4,730 | **4,730 (100.00%)** | **4,730 (100.00%)** | Exact rule-ID parity |
| `CASCADE` (Multi-Total Drift) | 1,223 | **1,223 (100.00%)** | **1,223 (100.00%)** | Exact cascade rule parity |
| `XSD` (Schema & Facet Violations) | 9,520 | **9,520 (100.00%)** | **9,511 (99.91%)** | 0 false accepts; 9 label-format diffs |
| `MALFORMED` (Hostile / Corrupt XML) | 7,950 | **7,950 (100.00%)** | **6,589 (82.88%)** | 100% rejected, 0 panics; parser error-code naming diffs |
| `MULTI` (Compound Rule Violations) | 50,294 | **50,282 (99.98%)** | **48,192 (95.82%)** | 12 missed rejections in German `BR-DE` national rules |
| `ONE_CODE` (Repeated Rule IDs) | 1,703 | **1,678 (98.53%)** | **1,674 (98.30%)** | 25 missed rejections in German `BR-DE` national rules |
| `WARNING` (Non-Fatal Advisories) | 46 | **46 (100.00%)** | **19 (41.30%)** | Warning code-set granularity diffs |
| **Total Audited Corpus** | **128,466** | **128,429 (99.971%)** | **124,938 (97.254%)** | Raw CSVs in [`docs/lab/phase2/`](docs/lab/phase2/profiles.csv) |

> **German XRechnung `BR-DE` & UAE `PINT-AE` Resolution (Verified 2026-12-15):** The 37 archived false accepts in [`docs/lab/phase2/false-accepts.csv`](docs/lab/phase2/false-accepts.csv) occurred only because the earlier synthetic QA harness omitted `XRechnung-*.sch` when synthetic Skonto strings lacked trailing newlines. Running official **KoSIT `xrechnung-schematron` v2.6.0** directly on ValMatik (`v1.0.0` / `v1.1.0`) against all **86 official KoSIT XRechnung 3.0 testsuite instances + 10 negative `BR-DE-1/2/15/17/18/26` mutations** achieved **`96 / 96` (`100.00%`) exact Fatal, Warning, and Info parity** versus KoSIT's precompiled XSLT on SaxonJS-HE. Official **UAE `PINT-AE 2026.11`** rules also verified **`6 / 6`** (`4.9-6.2 ms` in browser WASM at [valmatik.com](https://valmatik.com/#playground)).

### Multi-Profile Throughput and Wire Compression

Full W3C XML 1.0 + SIMD tape sweep across all `128,466` documents (`923.37 MiB`) completed in **`3.98 seconds`** on 2 threads (**`32,299 docs/s`**, **`30.96 us/doc`**, **`232.15 MiB/s`**, `7,950 / 7,950` malformed XML rejected, `0` panics).

Per-profile multi-layer throughput and `.vmt` wire compression measured on the internal 53-profile test harness (note: Community Edition bundles `EN 16931` and `Peppol BIS 3.0 / 3.1` schemas; national packs below were measured by supplying external authority schemas to the same core engine):

| Profile Workload | Docs | Avg Latency | Throughput | `OK` Baseline | `MALFORMED` Rejected | `.vmt` Compact Ratio |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `EU-BIS-3.0` (CEN + Peppol UBL) | 3,375 | 2.77 ms | 362 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 2.90x |
| `PL-KSeF-FA3` (W3C XSD 1.0) | 2,650 | 49.1 us | 20,352 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 1.77x |
| `FR-CII-EXTENDED-CTC-FR` (CTC + Flux2) | 2,510 | 1.70 ms | 587 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 2.99x |
| `FR-UBL-EXTENDED-CTC-FR` (CTC + Flux2) | 2,511 | 2.31 ms | 433 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 2.56x |
| `OM-PINT-1.0.1` (Oman PINT) | 2,311 | 0.91 ms | 1,098 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 2.74x |
| `SG-PINT-1.4.1` (Singapore PINT) | 2,310 | 1.24 ms | 805 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 3.22x |
| `JP-PINT-1.1.3` (Japan PINT) | 2,310 | 1.74 ms | 574 docs/s | 1,000 / 1,000 (100%) | 150 / 150 (100%) | 3.29x |

### Binary Wire (`.vmt` / `VMTD`), Browser WASM, and W3C Subset Metrics

- **Binary wire size and zero-copy open (`100 OK` EU-BIS-3.0 invoices):** Raw XML `690,473 B` compresses losslessly to **`237,868 B`** in `VMT4` (`2.90x` smaller) with identical XSD and Schematron results across `XML`, `.vmt`, and `JSON`. Zero-copy `VMTD` (`BorrowedTape`) median open time is **`3.617 us`** (`95.650 us` with Zlib frame at `539,546 B`, implemented in pure-Rust `#![forbid(unsafe_code)]` RFC 1950/1951 `crates/valmatik-tape/src/flate.rs` with no `libz` C FFI). Specification: [`docs/VMT-BINARY-WIRE-SPEC.md`](docs/VMT-BINARY-WIRE-SPEC.md).
- **Offline WebAssembly latency and footprint (Chromium, `#![forbid(unsafe_code)]`):** Stripped browser binary is **`1.10 MiB`** (`1,153,969 B`). Single-rule WASM validation **`P50 = 0.3 ms`** (`P95 = 2.4 ms`, `P99 = 4.0 ms`), and full 2,000-line Peppol BIS 3.0 X-Ray validation runs in **`~237 ms`** in Chrome.
- **Compiler bytecode lowering:** **`12,722 / 13,223` (`96.21%`)** statutory assertions lowered to 16-byte VM instructions; the remaining `501` run on the AST evaluator.
- **W3C conformance subset probe ([`docs/W3C-QT3-XSTS-CONFORMANCE.md`](docs/W3C-QT3-XSTS-CONFORMANCE.md)):** Targeted QT3 XPath subset recorded `274` matched, `33` discrepancies (`29` in `fn:matches` — `14/29` negated Unicode categories `\P{...}`, `6/29` regex backreferences `\1..\11` deliberately omitted to guarantee linear-time zero-ReDoS Thompson NFA execution, `3/29` XML `\i`/`\I`/`\C` escapes, `3/29` `x`-flag whitespace, `2/29` character-class subtraction under `i`, and `1/29` Kelvin sign `U+212A`, with zero impact on official EN 16931, Peppol BIS, or KoSIT XRechnung regex assertions — plus `4` in `fn:not`), `301` inconclusive, and `353` out of scope; targeted XSTS XML Schema subset recorded `396` matched, `6` discrepancies, and `98` inconclusive.
- **Static rule proving (`valmatik prove`):** Compile-time reachability analysis found **6 shadowed `<rule>` blocks (12 unreachable rules)** in official upstream specifications under `ISO/IEC 19757-3 §6.5`, resulting in verified upstream submissions across **EU CEN EN 16931 CII** ([`ConnectingEurope/eInvoicing-EN16931#559`](https://github.com/ConnectingEurope/eInvoicing-EN16931/pull/559)), **France DGFiP / FNFE-MPE** ([`fnfempe/France_RFE#130`](https://github.com/fnfempe/France_RFE/issues/130) & [`PR #131`](https://github.com/fnfempe/France_RFE/pull/131)), and **Singapore PINT-SG** ([`phax/phive-rules#117`](https://github.com/phax/phive-rules/issues/117)). Details: [`docs/UPSTREAM_SHADOWED_RULES_REPORT.md`](docs/UPSTREAM_SHADOWED_RULES_REPORT.md).

---

## ValMatik X-Ray Inspector

[Open X-Ray](https://valmatik.com/#playground) to check a local invoice, trace a failed total to its XML lines and test corrections on a working copy. The browser picks the first supported language from your preferences. You can switch languages in the dialog.

**2,231 rule IDs in six languages.** Each [catalog](web/i18n) provides a title and a suggested fix in English, Turkish, German, French, Polish or Arabic. The [catalog audit](tools/audit_rule_i18n.py) checks matching identifiers and categories. This count spans profiles and includes both structural and business rules. The selected rule pack determines which checks actually run.

X-Ray maps **164 EN 16931 business terms (`BT-1`–`BT-165`) and 33 business groups (`BG-0`–`BG-32`)** across UBL 2.1 (`Invoice`/`CreditNote`) and UN/CEFACT CII D16B. Signed arithmetic proofs distinguish root causes from downstream errors, and large invoices (>8 lines) collapse `BR-CO-10` into a pinned summary paired with deterministic Rust suspect detection (`line_fault`, `exact_delta`, `negative_line`, `rounding_drift`), VAT rate buckets, and a searchable 50-row windowed explorer.

### X-Ray Reasoner: Coupled Contradictions, Counterfactual Dry-Run & Live XML Field Guide

- **Coupled conflict diagnosis & counterfactual dry-run (`crates/valmatik/src/xray_diagnose.rs`):** Extracts static per-assertion AST XML field read-sets (`valmatik-rules`) and links coupled failing rules across accounting and VAT constraints. When an invoice contains a multi-way contradiction (for example, line sums `Σ BT-131` ≠ VAT taxable base `Σ BT-116` ≠ header `BT-106`/`BT-109`), X-Ray dry-runs candidate single-field edits in memory to warn *before* clicking if a fix breaks another rule (such as `BR-CO-10` triggering `BR-CO-13`), and computes a verified Minimal Correction Subset (`reconcile_to_lines`, proven to introduce `0` new errors on an unsigned working copy, alongside an ERP reconciliation advisory for `reconcile_to_header`). Large documents (>256 KiB) skip eager simulation at load and run on demand via WASM `vm_simulate_edits`.
- **Universal semantic field & XSD-ordered XML insertion guide (`crates/valmatik/src/xray_guide.mjs`, `bt_registry.json` v2.0):** On conditional or missing-field rules (such as `PaymentMeansCode = 59` requiring `BG-19`/`BT-89`/`BT-90`/`BT-91`, VAT category `AE` Reverse Charge requiring `BT-120`/`BT-121`/`BT-48`, or `InvoiceTypeCode = 384` requiring `BG-3`/`BT-25`), X-Ray decodes active trigger codes (`UNCL4461`, `UNCL1001`, `UNCL5305`), explains each term in six languages, resolves the deepest existing parent element and W3C XSD-ordered sibling insertion line inside the loaded XML, and generates minimal copyable XML snippets using the document's own `xmlns:*` prefixes. The same guide opens inline from any row in the **Invoice fields** tab (`ⓘ`).

The offline HTML report is read-only. See the [supported packs](https://valmatik.com/docs/) and [build guide](web/README.md).

`valmatik xray` maps byte-exact `SourceSpan` locations (`0`-based byte offset, `1`-based line, Unicode scalar, UTF-8 byte, and LSP UTF-16 columns) to visual invoice fields and contributing line items without modifying the source file.

<div align="center">
  <img src="assets/screenshots/xray-inspect-en.png" alt="ValMatik X-Ray read-only source and field inspector" width="880">
</div>

```text
error[BR-CO-10] Sum of Invoice line net amounts must equal the header net total.
  --> examples/xray/invoice.xml:17:47
   17 |     <cbc:LineExtensionAmount currencyID="EUR">150.00</cbc:LineExtensionAmount>
      |                                               ^^^^^^
   10 |     <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
      |                                               -----
   14 |     <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
      |                                               -----
      = BT-106 = Σ BT-131
      = expected sum 100.00
ValMatik 1.1.0 · FAIL · 1 finding(s)
```

Supported output formats: `html` (standalone report), `pretty` (terminal), `json`, `sarif` (SARIF 2.1.0 with `relatedLocations`), and `github` (GitHub Actions annotations).

---

## Formal verification

<p align="center">
  <a href="https://valmatik.com/proofs/?graph=lean"><img src="assets/charts/lean-preview.webp" width="48%" alt="Explore Lean dependencies"></a>
  <a href="https://valmatik.com/proofs/?graph=kani"><img src="assets/charts/kani-preview.webp" width="48%" alt="Explore Kani properties"></a>
</p>

[Lean 4](https://valmatik.com/proofs/?graph=lean) follows 86,367 references across 5,714 declarations, including library definitions, up to ten levels from three proofs (`round_scaled_error`, `rounding_error`, and `add_units_exact`) over extracted Rust kernels. The rounding proofs discharge all caller-checked `(q, r, half)` preconditions unconditionally (`round_scaled_error` clamps at `min(scale, 18)`; `rounding_error` covers `scale <= 18`). [Kani](https://valmatik.com/proofs/?graph=kani) links five bounded checks to 554 properties: 549 passed, 5 were unreachable (0 in ValMatik crates; all 5 are inside Rust `core`/`alloc` internals), and 0 failed.

[Experimental run at 0f82fed](https://github.com/valmatik/valmatik/actions/runs/50811843739) · [Scope and assumptions](https://github.com/valmatik/valmatik/tree/0f82fed/formal) · [Graph generation](tools/proof_charts.py). These results cover bounded and extracted kernels only; they do not establish correctness of the entire validator or certify invoices.

## Quickstart

### Install via Cargo, Homebrew, GitHub Action, or Prebuilt Binaries

```bash
# crates.io (compile from source, or fast prebuilt download via cargo-binstall)
cargo install valmatik
cargo binstall valmatik

# macOS (Apple Silicon) & Linux via Homebrew
brew install valmatik/tap/valmatik
```

Or validate invoices offline in GitHub Actions with **[`valmatik/validate-action`](https://github.com/valmatik/validate-action)**:

```yaml
- uses: valmatik/validate-action@v1
  with:
    files: "fixtures/*.xml"
    schematron: "rules/CEN-EN16931-UBL.sch rules/PEPPOL-EN16931-UBL.sch"
    format: "github"
```

Prebuilt native executables with verified SHA-256 checksums (and GitHub build provenance attestations starting with `v1.1.1`, verifiable via `gh attestation verify`) are published on **[GitHub Releases](https://github.com/valmatik/valmatik/releases)**:

| Platform | Archive (`v1.1.1`) |
| :--- | :--- |
| Linux `x86_64` | [`valmatik-linux-x86_64.tar.gz`](https://github.com/valmatik/valmatik/releases/download/v1.1.1/valmatik-linux-x86_64.tar.gz) |
| Linux `aarch64` | [`valmatik-linux-aarch64.tar.gz`](https://github.com/valmatik/valmatik/releases/download/v1.1.1/valmatik-linux-aarch64.tar.gz) |
| macOS `aarch64` (Apple Silicon) | [`valmatik-macos-aarch64.tar.gz`](https://github.com/valmatik/valmatik/releases/download/v1.1.1/valmatik-macos-aarch64.tar.gz) |
| Windows `x86_64` | [`valmatik-windows-x86_64.zip`](https://github.com/valmatik/valmatik/releases/download/v1.1.1/valmatik-windows-x86_64.zip) |
| Checksums | [`SHA256SUMS.txt`](https://github.com/valmatik/valmatik/releases/download/v1.1.1/SHA256SUMS.txt) |

### 1. Build from Source and Test

```bash
# Release test suite (SIMD enabled)
cargo test --locked --release

# Zero-unsafe test suite (#![forbid(unsafe_code)] across all 4 crates)
cargo test --locked --release --no-default-features --features safe-only

# Build CLI binary
cargo build --locked --release --bin valmatik

# Verify LSP, X-Ray outputs, static rule prover, and bundled artifact SHA-256 digests
python3 tools/protocol_check.py target/release/valmatik
python3 tools/verify_public_artifacts.py
```

### 2. Validate Invoices (`XML`, `.vmt`, `JSON`, Factur-X `.pdf` extraction)

```bash
# Validate with CEN EN 16931 + OpenPeppol BIS 3.0 rulesets
./target/release/valmatik validate \
  --sch cen=CEN=rules/CEN-EN16931-UBL.sch \
  --sch peppol=PEPPOL=rules/PEPPOL-EN16931-UBL-2026-05.sch \
  fixtures/official/peppol.xml

# Switch from default 128-bit Base-10 ExactDecimal to strict W3C XPath 2.0 xs:double promotion (EN 16931 Issue #526)
./target/release/valmatik validate --xpath20-strict \
  --sch cen=CEN=rules/CEN-EN16931-UBL.sch \
  fixtures/official/peppol.xml

# Transcode losslessly between XML, .vmt binary wire, and JSON
./target/release/valmatik transcode fixtures/official/peppol.xml -o /tmp/peppol.vmt
./target/release/valmatik transcode /tmp/peppol.vmt -o /tmp/peppol.json
```

### 3. X-Ray Diagnostics, Static Rule Prover, Anonymizer, and Editor LSP

```bash
# Generate read-only X-Ray HTML report or SARIF / pretty terminal output
./target/release/valmatik xray examples/xray/invoice.xml --sch examples/xray/total.sch -o inspection.html
./target/release/valmatik xray examples/xray/invoice.xml --sch examples/xray/total.sch --format pretty
./target/release/valmatik xray examples/xray/invoice.xml --sch examples/xray/total.sch --format sarif

# Statically prove Schematron rulesets for shadowed/unreachable rules
./target/release/valmatik prove rules/en16931/EN16931-CII-validation-preprocessed.sch

# Offline GDPR/KVKK anonymizer (preserves GS1 GLN mod-10, IBAN mod-97, and NIP mod-11 check digits)
./target/release/valmatik anonymize fixtures/official/peppol.xml -o /tmp/peppol_clean.xml

# Start local XML Language Server over stdio (companion VS Code client in editors/vscode-valmatik)
./target/release/valmatik lsp --sch rules/CEN-EN16931-UBL.sch
```

### 4. WebAssembly, Node.js N-API, and Python C-ABI

```bash
# Build safe-only wasm32 library for offline browser usage
rustup target add wasm32-unknown-unknown
cargo build --locked --release --lib --target wasm32-unknown-unknown --no-default-features --features safe-only
```

In-process language bindings without subprocess overhead are provided in [`bindings/node/valmatik.mjs`](bindings/node/valmatik.mjs) (Node-API v8 `.node` addon) and [`bindings/python/valmatik.py`](bindings/python/valmatik.py) (`ctypes` C-ABI driver).

---

## 4-Crate Open-Core Workspace

| Crate | Safety Mode | Responsibility |
| :--- | :--- | :--- |
| `valmatik-tape` | `safe-only`: `#![forbid(unsafe_code)]` | 4-tier SIMD XML/JSON `DocumentTape` (`AVX-512BW` / `AVX2` / `NEON` / `WASM128` + scalar), `.vmt` (`VMT\x04`) and Zlib `VMTD` binary wire formats, W3C XML 1.0 well-formedness guard, 128-bit `VmDecimal`, Factur-X PDF/A-3 XML extractor |
| `valmatik-xsd` | Always `#![forbid(unsafe_code)]` | Multi-file W3C XSD 1.0 structural and facet validator, `SourceSpan` UTF-8/UTF-16 indexer, zero-ReDoS Thompson NFA regex engine |
| `valmatik-rules` | Always `#![forbid(unsafe_code)]` | 16-byte CPU bytecode VM, XPath 2.0 / ISO Schematron compiler, `ExactDecimal` and `StrictXPath20` modes, static rule prover (`prove`), `.vmpack` binary bundles |
| `valmatik` | `safe-only`: `#![forbid(unsafe_code)]` | Unified Rust API, `valmatik` CLI, Read-Only X-Ray HTML/SARIF/GitHub/pretty/WASM inspector, `lsp` server, offline GDPR/KVKK `anonymize`, multi-core `qa-bench`, C-ABI and Node-API bindings |

### Open-Core Scope and Enterprise Modules

This repository contains the **ValMatik Community Edition** (`Apache-2.0 OR MIT`), bundling publicly redistributable **CEN EN 16931 (`EUPL-1.2`)** and **OpenPeppol BIS 3.0 / 3.1** Schematron rulesets. You can pass any external `.xsd` or `.sch` file from local disk to `valmatik validate`, `valmatik xray`, `valmatik prove`, or `valmatik lsp`. The live browser playground at [valmatik.com](https://valmatik.com/#playground) also hosts redistributable KoSIT XRechnung (`Apache-2.0`) and UAE PINT-AE (`OpenPeppol`) reference showcases.

Commercial Enterprise / OEM modules (maintained separately from this repository) include:
- Managed national `.vmpack` compliance bundles with automated regulatory SLA updates across 25+ jurisdictions, including restricted or commercially governed regimes (France AFNOR XP Z12 / CTC-FR, Germany ZUGFeRD / managed XRechnung SLAs, Poland KSeF `FA(3)`, Saudi ZATCA Phase-2, Italy FatturaPA/SDI, Türkiye UBL-TR, and Peppol PINT country packs).
- Zero-Chromium ISO 19005-3 PDF/A-3B Factur-X / ZUGFeRD rendering, automated invoice repair, ZATCA TLV QR / Italian SDI `.p7m` crypto, high-concurrency `valmatikd` HTTP / MCP servers, and Vulkan 1.3 SPIR-V batch acceleration.

---

## Documentation

- [Competitor Architectural & Workload Comparison](docs/VALIDATOR_COMPARISON.md)
- [ValMatik 1.1.0 Multi-Core & XSLT 3.0 Benchmark Suite](bench/competitors/README.md)
- [128,466-Document Verification & Engineering Report](docs/PHASE2-VERIFICATION-REPORT.md)
- [Multi-Country Throughput & `.vmt` Benchmark Report](docs/V4-128K-BENCHMARK-AND-CONFORMANCE-REPORT.md)
- [W3C QT3 (XPath) & XSTS (XML Schema) Conformance Subset](docs/W3C-QT3-XSTS-CONFORMANCE.md)
- [Upstream Shadowed ISO Schematron Rules Advisory](docs/UPSTREAM_SHADOWED_RULES_REPORT.md)
- [`.vmt` (`VMT\x04`) Binary Wire Format Specification](docs/VMT-BINARY-WIRE-SPEC.md)
- [Bundled Artifact Licensing Audit](docs/ARTIFACT_LICENSES.md)

---

## Author and License

Created and maintained by **Can Matik** (`2025-2026`).
Dual-licensed under the **Apache License, Version 2.0** and the **MIT License** (`Apache-2.0 OR MIT`). See [`LICENSE`](LICENSE) and [`docs/ARTIFACT_LICENSES.md`](docs/ARTIFACT_LICENSES.md) for third-party regulatory schema license notices.
