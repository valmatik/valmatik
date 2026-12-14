# ValMatik 1.0.0: Architectural and Benchmark Comparison vs. Competing Validators

**Verified:** 2026-12-15 | **Author:** Can Matik | **License:** `Apache-2.0 OR MIT`

Workload discipline matters in XML benchmarking. XSD-only parsers (`Apache Xerces`, `libxml2`), XSLT/XPath runtimes (`Saxon-HE`, `SaxonJS`), and full multi-layer e-invoicing validators (`ValMatik`, `PHIVE`, `KoSIT Validator`) cover different parts of the compliance stack. This document separates those layers and pairs measured single-core benchmark numbers with architectural trade-offs.

---

## 1. Live Measured Single-Core Benchmark (EU Peppol BIS 3.1, 1,276 Checks)

Measured on Linux `x86-64` (`AMD EPYC 7763`, pinned to logical CPU 1 via `taskset`), `100` warmup runs + `1,000` timed validations across `100` interleaved `EU-BIS-3.1` invoices (`50 OK + 50 MULTI`, `674,676 bytes`, `982` CEN EN 16931 + `294` Peppol UBL Schematron assertions). All engines achieved **100 / 100 exact decision and error-ID set parity** (`147` unique per-document error IDs, `0` warnings).

| Validation Pipeline | Runtime | P50 (ms) | P95 (ms) | P99 (ms) | Throughput | Bandwidth | Peak RSS (`wait4`) |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 1.0.0** | Native Rust 2024 (0 deps) | **2.253** | **4.560** | **9.465** | **376.25 docs/s** | **2.421 MiB/s** | **10,368 KiB (~10.1 MiB)** |
| **Saxon-HE 13.1 + SchXslt 1.10.1** | OpenJDK 21 | 10.178 | 33.898 | 51.678 | 66.24 docs/s | 0.426 MiB/s | 263,084 KiB (~256.9 MiB) |
| **SaxonJS 2.7.0 + SchXslt 1.10.1** | Node.js 24.24 (SEF) | 119.774 | 166.766 | 228.118 | 8.08 docs/s | 0.052 MiB/s | 556,316 KiB (~543.3 MiB) |

- **Speed ratio:** ValMatik 1.0.0 runs at **5.68x** the throughput of Saxon-HE 13.1 and **46.57x** the throughput of SaxonJS 2.7.0 on this workload.
- **Memory ratio:** Child peak RSS is **25.4x lower** than Saxon-HE 13.1 and **53.7x lower** than SaxonJS 2.7.0 (native Rust `VmHWM` is `7,704 KiB`).
- **Scope note:** Cold start, XSD, and disk I/O are excluded from timed loops. `SchXslt 1.10.1` outputs two SVRL XML trees per document, whereas ValMatik populates native violation structs. Verify offline with `python3 bench/competitors/phase2.py --verify --out bench/competitors/data/phase2`.

---

## 2. Full Architectural Feature Matrix

| Validator | Language / Runtime | License | XPath Level | W3C XSD | ISO Schematron | Startup & Memory | Browser WASM | Regex Safety | Primary Strengths and Limits |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **ValMatik 1.0.0** (Community Edition) | Rust 2024 (0 external crates) | Apache-2.0 OR MIT | XPath 2.0 core (85.32% 16-byte VM, AST fallback; 128-bit `VmDecimal` + `--xpath20-strict`) | W3C XSD 1.0 (catalog-free) | Native `.sch`, `VM-QL`, `.vmpack` | < 1 ms cold start / ~10 MiB RSS | Yes (`wasm32`, `#![forbid(unsafe_code)]`) | Zero-ReDoS Thompson NFA | Unified XML/JSON/`.vmt`/Factur-X extract + XSD + Schematron + byte-exact `SourceSpan` + `valmatik prove` + LSP. Does not implement full XPath 3.1 or XSD 1.1; German `BR-DE` preprocessing transforms are still open. |
| **Saxon-HE (Home Edition)** | Java / .NET | MPL-2.0 | Full XPath 3.1 | None (needs Xerces or Saxon-EE) | Via SchXslt / ISO XSLT pipeline | 300-800 ms JVM cold start / ~257 MiB RSS | No | JVM regex | Reference oracle for XSLT 2.0/3.0 and XPath 3.1. Fast once warm in a long-lived JVM, but heavy for edge/serverless/CLI and lacks XSD. |
| **SaxonJS 2.7** | JavaScript (Node.js / Browser) | Proprietary (Saxonica) | XPath 3.1 (compiled SEF) | None | Via pre-compiled SchXslt SEF | High Node startup / ~543 MiB RSS | Yes (JS) | JS RegExp | Brings XSLT 3.0/Schematron to JavaScript runtimes, but incurs ~120 ms P50 latency and >500 MiB RSS on 1,276-rule Peppol validation. |
| **Saxon-PE / EE / SaxonC** | Java / .NET / C++ | Commercial (Saxonica) | Full XPath 3.1 + Higher-Order Functions | W3C XSD 1.0 and 1.1 | Via SchXslt / compiled XSLT | Moderate-High (JVM or GraalVM native) | No | Engine-dependent | Gold standard for full XSD 1.1 + schema-aware XSLT 3.0. Commercial licensing required. |
| **KoSIT Validator** | Java (Xerces + Saxon-HE) | Apache-2.0 | XPath 2.0/3.1 (via Saxon-HE) | W3C XSD 1.0 (via Xerces) | Pre-compiled XSLT (`scenarios.xml`) | High JVM cold start (use daemon mode) | No | JVM regex | Official German XRechnung reference validator with authority preprocessing scenarios. Heavy memory footprint per container. |
| **PHIVE + ph-schematron** | Java 21 | Apache-2.0 | XPath 1.0/2.0/3.1 (via Saxon-HE or Pure) | W3C XSD 1.0 (via JAXP/Xerces) | Pure, SchXslt, XSLT2 | High JVM cold start; fast in persistent JVM | No | JVM regex | Broadest open-source Java rule repository (`phive-rules`, 25+ profiles). Requires Java 21 runtime. |
| **libxml2** | C | MIT | XPath 1.0 only | W3C XSD 1.0 (partial edge-case gaps) | Legacy XPath 1.0 Schematron only | < 1 ms / low | Via Emscripten | Backtracking | Ubiquitous C XML/XSD library, but cannot evaluate XPath 2.0 / `xslt2` Schematron rules required by EN 16931, Peppol BIS 3, XRechnung, and Factur-X. |
| **Apache Xerces** | Java / C++ | Apache-2.0 | Minimal (XSD 1.1 assertions in Xerces-J) | Full W3C XSD 1.0 and 1.1 (Java) | None | High (Java) / Low (C++) | No | Engine-dependent | Pure W3C XSD schema validator; must be combined with a separate Schematron processor for business-rule validation. |

---

## 3. When to Pick Each Engine

- **Pick ValMatik 1.0.0** when you need low-memory (`~10 MiB`), sub-millisecond cold start, native/FFI/WASM execution, zero JVM/C dependencies, exact 128-bit base-10 decimal math, byte-exact X-Ray / SARIF / LSP diagnostics, or static detection of shadowed Schematron rules (`valmatik prove`).
- **Pick Saxon-HE / PHIVE / KoSIT** when you already run a persistent Java 21 service and need full W3C XPath 3.1 / XSLT 3.0 coverage, `phive-rules` out-of-the-box national Java packages, or official German KoSIT XRechnung preprocessing parity today.
- **Pick Saxon-EE / Xerces-J** when your schemas depend on W3C XSD 1.1 assertions (`xs:assert`) or schema-aware XSLT 3.0 transforms.
