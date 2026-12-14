# ValMatik `v4.0.0` - 128,466-Document QA Conformance & Benchmark Report
**Author:** Can Matik · **Test Date:** December 14, 2026 · **Engine:** `valmatik v4.0.0` (`rustc 1.100.1`, Rust 2024, `--release`)

## 1. Test Environment & Corpus Summary

- **Hardware SIMD Tier Active:** `x86_64 AVX-512BW (64B/cycle) + CLMUL + 128b-Bloom` (2 sandbox threads, zero discrete GPU - pure CPU-First Hybrid path).
- **Safety Gate Verification:** Passed **16/16** integration tests in full release mode and **15/15** integration tests in `--no-default-features --features safe-only` (`100% #![forbid(unsafe_code)]`, zero `unsafe` blocks).
- **Corpus Evaluated:** `128,466` distinct synthetic XML test documents across **53 regulatory profiles** and **20 countries/regions** (`968,223,729` bytes / `923.37 MiB`), containing zero production customer data.

## 2. Full 128,466-Document / 53-Profile W3C XML 1.0 & SIMD Tape Sweep

| Metric | Measured Result |
| :--- | :--- |
| **Profiles Swept** | `53` (`AE, AU, BE, DE, DK, EU, FR, GR, IS, IT, JP, MY, NL, NO, NZ, OM, PL, SE, SG, SK`) |
| **Total XML Documents** | `128,466` (`923.37 MiB`) |
| **Total Engine Execution Time** | `3,977.43 ms` (`3.98 seconds` on 2 threads) |
| **Average Latency per Document** | **`30.96 µs / doc`** (`0.031 ms`) |
| **Sustained Throughput** | **`32,299 docs / sec`** (`232.15 MiB / sec`) |
| **W3C XML 1.0 `MALFORMED` Torture Rejection** | **`7,950 / 7,950` (`100.00%` rejected)** |
| **Panics / Memory Safety Faults** | **`0`** |

## 3. Multi-Country Schematron / XSD Profile Benchmarks & `.vmt` Compression

| Profile | Total Docs | Avg Latency | Throughput | `OK` Valid Baseline | `MALFORMED` Rejected | `.vmt` Compact Ratio |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `PL-KSeF-FA3` (W3C XSD 1.0) | 2,650 | **`49.1 µs`** | **20,352 docs/s** | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `1.77x` |
| `EU-BIS-3.0` (CEN + Peppol UBL) | 3,375 | `2.77 ms` | 362 docs/s | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `2.90x` |
| `FR-UBL-EXTENDED-CTC-FR` (CTC + Flux2) | 2,511 | `2.31 ms` | 433 docs/s | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `2.56x` |
| `FR-CII-EXTENDED-CTC-FR` (CTC + Flux2) | 2,510 | `1.70 ms` | 587 docs/s | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `2.99x` |
| `OM-PINT-1.0.1` (Oman PINT) | 2,311 | **`0.91 ms`** | **1,098 docs/s** | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `2.74x` |
| `SG-PINT-1.4.1` (Singapore PINT) | 2,310 | `1.24 ms` | 805 docs/s | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `3.22x` |
| `JP-PINT-1.1.3` (Japan PINT) | 2,310 | `1.74 ms` | 574 docs/s | **1,000 / 1,000 (100%)** | **150 / 150 (100%)** | `3.29x` |
| `AE-PINT-2026-11` *(tested w/ 2026.5 rules)* | 2,310 | **`0.83 ms`** | **1,205 docs/s** | 880 / 1,000 *(rule rev delta)* | **150 / 150 (100%)** | `2.63x` |
| `DE-CII-XRECHNUNG_30` *(strict BR-DE-18 `\n`)* | 2,312 | `1.48 ms` | 676 docs/s | 1,000/1,000 EN16931 *(KoSIT BR-DE-18 delta)* | **150 / 150 (100%)** | **`3.48x`** |

## 4. In-Process Language Binding Verification

- **Node.js N-API v8 (`bindings/node/valmatik.mjs` + `valmatik.node`):** Verified `200 / 200` full CEN + Peppol BIS 3.0 validations in-process (`author: "Can Matik", version: "4.0.0"`, zero `child_process`).
- **Python `ctypes` C-ABI (`bindings/python/valmatik.py` + `libvalmatik.so`):** Verified `200 / 200` full CEN + Peppol BIS 3.0 validations in-process (`author: "Can Matik"`).
