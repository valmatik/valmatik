# ValMatik 1.1.0: Architectural and Benchmark Comparison vs. Competing Validators

**Verified:** 2026-12-16 | **Author:** Can Matik | **License:** `Apache-2.0 OR MIT`

Workload discipline matters in XML benchmarking. XSD-only parsers (`Apache Xerces`, `libxml2`), XSLT/XPath runtimes (`Saxon-HE`, `SaxonJS`, `SaxonJS-HE`), and full multi-layer e-invoicing validators (`ValMatik`, `PHIVE`, `KoSIT Validator`) cover different parts of the compliance stack. This document separates those layers and pairs measured single-core and multi-core XSLT 3.0 benchmark numbers with architectural trade-offs.

---

## 1. Live Measured Multi-Core & Single-Core XSLT 3.0 Benchmark (`v1.1.0`, 1,141 Checks)

Measured on `AMD Ryzen 7 9700X` (8 physical cores / 16 threads, Windows 11 `x86-64`, `rustc 1.100.1`, `OpenJDK 17.0.21.1`, `Node.js 24.23.0`) across the 22 public in-repo UBL fixtures (`229,684 bytes`) against `CEN-EN16931-UBL.sch` + `PEPPOL-EN16931-UBL-2026-05.sch` (`1,141` checks) using current XSLT 3.0 transpilers (`SchXslt2 1.11.4`, plus `SchXslt 1.10.1` XSLT 2.0 for reference). All 15 runs achieved **`22 / 22` exact fatal, warning, and info rule-ID parity**.

| Validation Pipeline | XSLT | Threads | Compile (ms) | P50 (ms) | P99 (ms) | Throughput | Peak RAM |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **1T** | **7.2** | **0.744** | **6.556** | **861.74 docs/s** | **15.7 MiB** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **8T** | **7.3** | **1.002** | **8.229** | **5,516.72 docs/s** | **20.5 MiB** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **16T** | **7.1** | **1.608** | **13.060** | **6,787.58 docs/s** | **24.0 MiB** |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 1T | 1,476.1 | 1.668 | 13.642 | 394.97 docs/s | 621.6 MiB |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 8T | 1,551.9 | 3.527 | 39.626 | 1,403.76 docs/s | 701.7 MiB |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 16T | 1,523.3 | 6.172 | 76.544 | 1,388.66 docs/s | 973.1 MiB |
| **Saxon-HE 13.1 + SchXslt 1.10.1** (OpenJDK 17) | XSLT 2.0 | 16T | 1,111.5 | 5.981 | 88.785 | 1,316.04 docs/s | 753.9 MiB |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 152.9 | 267.157 | 1,369.087 | 48.66 docs/s | 6,747.8 MiB |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 123.2 | 955.181 | 2,700.301 | 15.19 docs/s | 8,267.6 MiB |

- **Speed & scaling ratio:** ValMatik 1.1.0 scales **`7.88x`** across 16 threads (`6,787.58 docs/s`), running **`4.89x`** faster than `Saxon-HE 13.1 + SchXslt2 1.11.4` (XSLT 3.0), **`139.5x`** faster than `SaxonJS 2.7.0` (XSLT 3.0 SEF), and **`446.8x`** faster than `SaxonJS-HE 3.0.0-beta2` (XSLT 3.0 SEF).
- **Memory ratio:** Sharing one immutable compiled rule graph keeps ValMatik at **`24.0 MiB`** across 16 threads — **`40.5x` lower** than `Saxon-HE 13.1` (`973.1 MiB`) and **`281x–344x` lower** than 16-worker `SaxonJS` (`6.59–8.07 GiB`).
- **JVM tuning control (`-Xmx` + `5,500`-doc C2 warmup):** Re-running `Saxon-HE 13.1 + SchXslt2 1.11.4` on the same host with `250` warmup passes (`5,500` validations, `22/22` parity, zero OOM) lifted 16-thread default-heap throughput to **`1,900.80 docs/s`** (`P50 = 4.965 ms`, `1,022.4 MiB` OS Peak — ValMatik remains **`3.57x` faster** at **`42.6x` lower RAM**). Adding explicit heap caps reduced OS Peak Working Set to **`355.0–402.6 MiB`** (`14.8x–16.8x` ValMatik's 16T RAM): **`1,619.82 docs/s`** at `-Xmx128m` (`402.6 MiB`, `4.19x` slower, `16.8x` RAM) and **`1,187.54 docs/s`** at `-Xmx96m` (`355.0 MiB`, `5.72x` slower, `14.8x` RAM). Full 7-row control table in [`bench/competitors/README.md`](../bench/competitors/README.md#supplemental-jvm-tuning-control--xmx--extended-c2-warmup).
- **Archived Linux EPYC single-core baseline (`phase2`):** On pinned single-core `AMD EPYC 7763` across `100` `EU-BIS-3.1` invoices (`1,276` checks, `100/100` parity), ValMatik ran `376.25 docs/s` (`10.1 MiB` child RSS) vs. `66.24 docs/s` (`256.9 MiB`, `5.68x` slower) on `Saxon-HE 13.1 + SchXslt 1.10.1` and `8.08 docs/s` (`543.3 MiB`, `46.57x` slower) on `SaxonJS 2.7.0`.
- **Offline verification:** `python3 bench/competitors/bench_v110.py --verify --out bench/competitors/data/v110` and `python3 bench/competitors/phase2.py --verify --out bench/competitors/data/phase2`.

---

## 2. Full Architectural Feature Matrix

| Validator | Language / Runtime | License | XPath Level | W3C XSD | ISO Schematron | Startup & Memory | Browser WASM | Regex Safety | Primary Strengths and Limits |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **ValMatik 1.1.0** (Community Edition) | Rust 2024 (0 external crates) | Apache-2.0 OR MIT | XPath 2.0 / 3.1 core (96.21% 16-byte VM, AST fallback; `queryBinding="xslt2"` & `"xslt3"`; 128-bit `VmDecimal` + `--xpath20-strict`) | W3C XSD 1.0 (catalog-free) | Native `.sch`, `VM-QL`, `.vmpack` | < 1 ms cold start / ~10 MiB RSS | Yes (`wasm32`, `#![forbid(unsafe_code)]`) | Zero-ReDoS Thompson NFA | Unified XML/JSON/`.vmt`/Factur-X extract + XSD + Schematron + byte-exact `SourceSpan` + `valmatik prove` + LSP + verified 96/96 KoSIT XRechnung v2.6.0 & 6/6 UAE PINT-AE parity. Supports XPath 2.0 / 3.1 core and ISO Schematron `xslt2`/`xslt3`; not a general-purpose XSLT 3.0 transformation engine or XSD 1.1 processor. |
| **Saxon-HE (Home Edition)** | Java / .NET | MPL-2.0 | Full XPath 3.1 | None (needs Xerces or Saxon-EE) | Via SchXslt / ISO XSLT pipeline | 300-800 ms JVM cold start / ~257 MiB (archived phase2) RSS | No | JVM regex | Reference oracle for XSLT 2.0/3.0 and XPath 3.1. Fast once warm in a long-lived JVM, but heavy for edge/serverless/CLI and lacks XSD. |
| **SaxonJS 2.7** | JavaScript (Node.js / Browser) | Proprietary (Saxonica) | XPath 3.1 (compiled SEF) | None | Via pre-compiled SchXslt SEF | High Node startup / ~543 MiB (archived phase2) RSS | Yes (JS) | JS RegExp | Brings XSLT 3.0/Schematron to JavaScript runtimes, but incurs ~120 ms P50 latency and >500 MiB RSS in the archived phase2 run. |
| **Saxon-PE / EE / SaxonC** | Java / .NET / C++ | Commercial (Saxonica) | Full XPath 3.1 + Higher-Order Functions | W3C XSD 1.0 and 1.1 | Via SchXslt / compiled XSLT | Moderate-High (JVM or GraalVM native) | No | Engine-dependent | Gold standard for full XSD 1.1 + schema-aware XSLT 3.0. Commercial licensing required. |
| **KoSIT Validator** | Java (Xerces + Saxon-HE) | Apache-2.0 | XPath 2.0/3.1 (via Saxon-HE) | W3C XSD 1.0 (via Xerces) | Pre-compiled XSLT (`scenarios.xml`) | High JVM cold start (use daemon mode) | No | JVM regex | Official German XRechnung reference validator with authority preprocessing scenarios. Heavy memory footprint per container. |
| **PHIVE + ph-schematron** | Java 21 | Apache-2.0 | XPath 1.0/2.0/3.1 (via Saxon-HE or Pure) | W3C XSD 1.0 (via JAXP/Xerces) | Pure, SchXslt, XSLT2 | High JVM cold start; fast in persistent JVM | No | JVM regex | Broadest open-source Java rule repository (`phive-rules`, 25+ profiles). Requires Java 21 runtime. |
| **libxml2** | C | MIT | XPath 1.0 only | W3C XSD 1.0 (partial edge-case gaps) | Legacy XPath 1.0 Schematron only | < 1 ms / low | Via Emscripten | Backtracking | Ubiquitous C XML/XSD library, but cannot evaluate XPath 2.0 / `xslt2` Schematron rules required by EN 16931, Peppol BIS 3, XRechnung, and Factur-X. |
| **Apache Xerces** | Java / C++ | Apache-2.0 | Minimal (XSD 1.1 assertions in Xerces-J) | Full W3C XSD 1.0 and 1.1 (Java) | None | High (Java) / Low (C++) | No | Engine-dependent | Pure W3C XSD schema validator; must be combined with a separate Schematron processor for business-rule validation. |

---

## 3. When to Pick Each Engine

- **Pick ValMatik 1.1.0** when you need low-memory (`~10 MiB`), sub-millisecond cold start, native/FFI/WASM execution, zero JVM/C dependencies, exact 128-bit base-10 decimal math, byte-exact X-Ray / SARIF / LSP diagnostics, or static detection of shadowed Schematron rules (`valmatik prove`).
- **Pick Saxon-HE / PHIVE / KoSIT** when you already run a persistent Java 21 service and need full W3C XPath 3.1 / XSLT 3.0 coverage or `phive-rules` out-of-the-box national Java packages.
- **Pick Saxon-EE / Xerces-J** when your schemas depend on W3C XSD 1.1 assertions (`xs:assert`) or schema-aware XSLT 3.0 transforms.
