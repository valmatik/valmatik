# ValMatik 1.1.0 vs. Saxon-HE 13.1, SaxonJS 2.7.0 & SaxonJS-HE 3.0.0-beta2 (XSLT 3.0 & Multi-Core Benchmark Suite)

**Author:** Can Matik · **Updated:** December 16, 2026 · **License:** `Apache-2.0 OR MIT`

---

## 1. ValMatik 1.1.0 Multi-Core & XSLT 3.0 Suite (`data/v110/`)

**Archived single-run measurements.** See [repeated measurements](#repeated-measurements-on-github-actions) for the current protocol. Measured on December 16, 2026 after the `v1.1.0` `96.21%` bytecode lowering and XPath 3.1 / ISO Schematron 2020 revisions on **`AMD Ryzen 7 9700X` (8 physical cores / 16 threads, Windows 11 x86-64)** using **`rustc 1.100.1`**, **`OpenJDK 17.0.21.1`**, and **`Node.js 24.23.0`**.

All **15 runs** validated the exact same **22 public in-repo UBL fixtures** (`fixtures/official/*.xml`, `fixtures/torture/*.xml`, and `corpus/synthetic/syn_peppol_*.xml`; `229,684 bytes` total) against **`rules/CEN-EN16931-UBL.sch` + `rules/PEPPOL-EN16931-UBL-2026-05.sch`** (`1,141` checks) and achieved **`22 / 22` exact fatal, warning, and info rule-ID parity** against `data/v110/expected.tsv`.

- **XSLT 3.0 compilation:** `SchXslt2 1.11.4` (latest Maven Central release, Nov 2026) transpiles both `.sch` files to XSLT 3.0 (`Saxon-HE 13.1` via `Xslt30Transformer.load30()` + `setGlobalContextItem(doc)`). For JavaScript engines, `xslt3-he 3.0.0-beta2` and `xslt3 2.7.0` compile the `SchXslt2 1.11.4` XSLT 3.0 stylesheets into SEF packages executed by `saxonjs-he 3.0.0-beta2` and `saxon-js 2.7.0`.
- **XSLT 2.0 comparison:** `SchXslt 1.10.1` on `Saxon-HE 13.1` is included side-by-side to quantify XSLT 3.0 vs. XSLT 2.0 overhead on the same host and corpus.
- **Historical timing boundaries.** Warmup lengths differed. Rust thread creation was timed. Node loaded a separate coordinator in multi-worker runs, and its Compile column measures loading precompiled SEFs. Peak RAM covers the whole process. These archived rows are single observations.

| Engine & Transpiler Pipeline | XSLT | Threads | Compile (ms) | P50 (ms) | P95 (ms) | P99 (ms) | Throughput | Bandwidth | Peak RAM | Scaling vs 1T | Relative |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **1T** | **7.2** | **0.744** | **2.003** | **6.556** | **861.74 docs/s** | **8.58 MiB/s** | **15.7 MiB** | 1.00x | **1.00x (1T)** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **8T** | **7.3** | **1.002** | **2.983** | **8.229** | **5,516.72 docs/s** | **54.93 MiB/s** | **20.5 MiB** | **6.40x** | **1.00x (8T)** |
| **ValMatik 1.1.0** (Pure Rust 2024, 96.21% VM) | Native | **16T** | **7.1** | **1.608** | **4.946** | **13.060** | **6,787.58 docs/s** | **67.58 MiB/s** | **24.0 MiB** | **7.88x** | **1.00x (16T)** |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 1T | 1,476.1 | 1.668 | 8.159 | 13.642 | 394.97 docs/s | 3.93 MiB/s | 621.6 MiB | 1.00x | 2.18x slower |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 8T | 1,551.9 | 3.527 | 17.784 | 39.626 | 1,403.76 docs/s | 13.98 MiB/s | 701.7 MiB | 3.55x | 3.93x slower |
| **Saxon-HE 13.1 + SchXslt2 1.11.4** (OpenJDK 17) | XSLT 3.0 | 16T | 1,523.3 | 6.172 | 49.773 | 76.544 | 1,388.66 docs/s | 13.83 MiB/s | 973.1 MiB | 3.52x | 4.89x slower |
| **Saxon-HE 13.1 + SchXslt 1.10.1** (OpenJDK 17) | XSLT 2.0 | 1T | 1,096.5 | 1.648 | 6.408 | 14.284 | 400.65 docs/s | 3.99 MiB/s | 491.3 MiB | 1.00x | 2.15x slower |
| **Saxon-HE 13.1 + SchXslt 1.10.1** (OpenJDK 17) | XSLT 2.0 | 8T | 1,053.7 | 3.678 | 15.027 | 38.027 | 1,384.16 docs/s | 13.78 MiB/s | 780.1 MiB | 3.45x | 3.99x slower |
| **Saxon-HE 13.1 + SchXslt 1.10.1** (OpenJDK 17) | XSLT 2.0 | 16T | 1,111.5 | 5.981 | 44.209 | 88.785 | 1,316.04 docs/s | 13.10 MiB/s | 753.9 MiB | 3.28x | 5.16x slower |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 1T | 229.4 | 64.348 | 137.020 | 383.112 | 11.89 docs/s | 0.12 MiB/s | 594.8 MiB | 1.00x | 72.5x slower |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 8T | 143.6 | 151.142 | 298.464 | 742.402 | 42.93 docs/s | 0.43 MiB/s | 3,560.6 MiB | 3.61x | 128.5x slower |
| **SaxonJS 2.7.0 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 152.9 | 267.157 | 553.731 | 1,369.087 | 48.66 docs/s | 0.49 MiB/s | 6,747.8 MiB | 4.09x | 139.5x slower |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 1T | 197.6 | 193.344 | 381.727 | 458.288 | 4.68 docs/s | 0.05 MiB/s | 918.6 MiB | 1.00x | 184.1x slower |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 8T | 111.5 | 466.555 | 659.540 | 1,070.156 | 16.00 docs/s | 0.16 MiB/s | 4,864.0 MiB | 3.42x | 344.8x slower |
| **SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4** (Node.js 24) | XSLT 3.0 SEF | 16T | 123.2 | 955.181 | 1,783.196 | 2,700.301 | 15.19 docs/s | 0.15 MiB/s | 8,267.6 MiB | 3.25x | 446.8x slower |

### Key Architectural Takeaways

- **Multi-core scaling with shared immutable bytecode:** ValMatik shares one immutable compiled rule graph across all threads (`+8.3 MiB` total RAM from `1T` to `16T`: `15.7 MiB -> 24.0 MiB`), scaling **`6.40x`** on 8 physical cores (`5,516.72 docs/s`) and **`7.88x`** across 16 SMT threads (`6,787.58 docs/s`).
- **Warmup sensitivity.** Saxon-HE with SchXslt2 measured 1,388.66 docs/s at 16 threads in this run and 1,900.80 docs/s with extended warmup below. The measurements do not establish a GC ceiling.
- **Per-worker isolate duplication in Node.js:** Because each `worker_threads` isolate loads its own V8 heap and parsed SEF package, 16-worker peak memory reaches **`6.59 GiB`** (`6,747.8 MiB`) on `SaxonJS 2.7.0` (`48.66 docs/s`, `139.5x` slower, `281x` more RAM) and **`8.07 GiB`** (`8,267.6 MiB`) on `SaxonJS-HE 3.0.0-beta2` (`15.19 docs/s`, `446.8x` slower, `344x` more RAM).
- **Rule compilation latency:** Compiling both raw `.sch` files directly to 16-byte VM instructions takes **`7.2 ms`** in ValMatik versus **`1,476.1 ms`** (`~206x` slower) to compile pre-transpiled `SchXslt2` XSLT 3.0 stylesheets in `Saxon-HE 13.1`.
- **Fairness caveat:** `SchXslt` and `SchXslt2` materialize two SVRL XML trees per document, whereas ValMatik emits native diagnostic structs. Timed runs exclude XSD validation and disk I/O. Do not generalize this two-layer Peppol benchmark to arbitrary general-purpose XSLT 3.0 stylesheets.

### Supplemental JVM Tuning Control (`-Xmx` + Extended C2 Warmup)

To address two common JVM benchmarking variables — HotSpot C2 JIT compilation thresholds (`CompileThreshold = 10,000`) and uncapped JVM heap ergonomics — we ran supplemental control measurements of `BenchMulti.java` (`Saxon-HE 13.1 + SchXslt2 1.11.4`, XSLT 3.0, OpenJDK `17.0.21.1`) on the exact same host (`AMD Ryzen 7 9700X`, Windows 11 `x86-64`) and 22-fixture corpus (`1,141` checks) with **`250` warmup passes (`5,500` document validations)** and explicit **`-Xmx96m`** / **`-Xmx128m`** heap caps. Every run completed cleanly with **`22 / 22` exact parity** and zero `OutOfMemoryError`:

| Saxon-HE 13.1 + SchXslt2 1.11.4 Control | Threads | Warmup Docs | Timed Docs | P50 (ms) | P95 (ms) | P99 (ms) | Throughput | Peak RAM (OS) | vs. ValMatik 1.1.0 (Same Threads) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `-Xmx96m` (heap-capped) | 1T | 5,500 | 880 | 1.997 | 8.269 | 20.807 | 333.61 docs/s | 359.8 MiB | 2.58x slower · 22.9x RAM |
| `-Xmx128m` (heap-capped) | 1T | 5,500 | 880 | 1.777 | 6.788 | 18.430 | 370.01 docs/s | 391.4 MiB | 2.33x slower · 24.9x RAM |
| Default heap (extended C2 warmup) | 1T | 5,500 | 880 | 1.691 | 6.168 | 13.944 | 396.46 docs/s | 611.8 MiB | 2.17x slower · 39.0x RAM |
| `-Xmx128m` (heap-capped) | 8T | 5,500 | 3,520 | 3.531 | 11.029 | 34.926 | 1,483.67 docs/s | 395.1 MiB | 3.72x slower · 19.3x RAM |
| `-Xmx96m` (heap-capped) | 16T | 5,500 | 3,520 | 8.774 | 28.179 | 89.983 | 1,187.54 docs/s | 355.0 MiB | 5.72x slower · 14.8x RAM |
| `-Xmx128m` (heap-capped) | 16T | 5,500 | 3,520 | 6.004 | 25.840 | 68.642 | 1,619.82 docs/s | 402.6 MiB | 4.19x slower · 16.8x RAM |
| Default heap (extended C2 warmup) | 16T | 5,500 | 3,520 | 4.965 | 18.043 | 58.688 | 1,900.80 docs/s | 1,022.4 MiB | 3.57x slower · 42.6x RAM |

- **Effect of extended C2 warmup:** Single-thread throughput stayed flat (`396.46` vs. `394.97 docs/s`), while 16-thread default-heap throughput rose from `1,388.66` to `1,900.80 docs/s` (`P50 = 4.965 ms`, `1,022.4 MiB` OS Peak Working Set) — ValMatik 1.1.0 (`6,787.58 docs/s`, `24.0 MiB`) remains **`3.57x` faster** at **`42.6x` lower OS peak memory**.
- **Effect of `-Xmx` heap caps:** Capping the Java heap to `-Xmx128m` or `-Xmx96m` lowers OS Peak Working Set to `355.0–402.6 MiB` (JVM native runtime, Metaspace, C2 code cache, and thread stacks remain outside `-Xmx`), while measured throughput fell to `1,619.82 docs/s` (`-Xmx128m`, `4.19x` slower and `16.8x` RAM vs. ValMatik 16T) and `1,187.54 docs/s` (`-Xmx96m`, `5.72x` slower and `14.8x` RAM vs. ValMatik 16T).
- Archived `data/v110/` and `data/phase2/` raw files remain unmodified.

### Offline Verification & Replay (`v1.1.0`)

Verify [`data/v110/summary.json`](data/v110/summary.json), [`data/v110/summary.csv`](data/v110/summary.csv), and all 15 per-run TSV parity audits offline (no Java or Node required):

~~~sh
python3 bench/competitors/bench_v110.py --verify --out bench/competitors/data/v110
~~~

### Repeated measurements on GitHub Actions

Use [Repeated rule benchmarks](../../.github/workflows/benchmark.yml) from the Actions tab once the workflow is on the default branch. Changes to the harness on a `benchmark/**` branch also trigger a run. The hosted Ubuntu job checks the archive, prepares the pinned Java and npm tools with `--prepare`, then measures all 15 configurations in three rounds on the same runner. The starting configuration rotates each round. Each trial starts a new process and completes whole corpus passes with at least 3 seconds of warmup and 5 seconds of measurement.

- Each trial checks all 22 fixtures against the frozen rule IDs by severity before accepting its timing. The throughput median and interquartile range describe three observations. Latency uses nearest rank (ceil of sample count times the quantile, one-based) in evidence format 3. The job checks index vectors of lengths 1, 22 and 44 across all three runtimes. Other columns are independent medians. Three trials give a first indication of variability.
- Java keeps one CEN XSLT 3.0 transformer per worker and loads a fresh Peppol transformer per document because its globals depend on the [global context item](https://www.saxonica.com/html/documentation13/javadoc/net/sf/saxon/s9api/Xslt30Transformer.html). Node counts the main isolate as a worker and reports engine and SEF loading separately from compilation. Rust includes scoped thread creation. Peak RSS covers the entire child process.
- These are software thread counts. Read the host metadata before interpreting 8T or 16T on a shared runner. Compare engines within a run. The Windows archive above used different hardware and timing rules. The measurement covers parsing and two validation layers, including SVRL construction for XSLT and native diagnostics for Rust. XSD and disk I/O are excluded.
- Download the `v110-evidence` artifact for the commit, prepared input hashes, host details, summary CSV and JSON, per-trial metrics and TSVs. The job checks the saved evidence again with Python optimizations enabled. The archive under `data/v110` stays read-only.

Harnesses: [`crates/valmatik/examples/bench_v110.rs`](../../crates/valmatik/examples/bench_v110.rs), [`BenchMulti.java`](BenchMulti.java), [`bench_multi.mjs`](bench_multi.mjs), and [`bench_v110.py`](bench_v110.py).

---

## 2. Archived Baseline · ValMatik 1.0.0 (Internal Build 5.1.0) on Linux EPYC (`data/phase2/`)

**Date:** December 15, 2026

> **Version Mapping Note:** The raw archived CSV/TSV logs under `data/phase2/` were recorded immediately prior to the public `v1.0.0` Open-Core cut under the internal development tags `5.1.0` and `5.0.0`. Those archived files are preserved unmodified so offline checksum and parity verification (`python3 phase2.py --verify --out data/phase2`) passes reproducibly. This Linux EPYC baseline is also the dataset referenced in the 90-second launch film (`738` vs. `4,194` projected CPU hours per billion invoices).

Each engine executed `100` warmup runs followed by `1,000` timed validations in the same single-core session (`AMD EPYC 7763`, Linux `x86-64`, pinned to logical CPU 1 via `taskset`) across `100` distinct `EU-BIS-3.1` invoices (`50 OK + 50 MULTI` interleaved, `674,676 bytes`). Pass/fail decisions, error ID sets, and warning ID sets matched the reference baseline `100 / 100` across all four pipelines. The CEN and Peppol UBL Schematron layers comprise `1,276` checks (`982 + 294`). XSD validation, French national extensions, cold-start initialization, and disk I/O are excluded from timed execution.

| Engine | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s | MiB/s | Child Peak RSS (KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **ValMatik 5.1.0** | 2.253466 | 4.560222 | 9.465367 | 376.25 | 2.421 | 10,368 |
| **ValMatik 5.0.0** | 2.195038 | 5.047798 | 8.721084 | 353.71 | 2.276 | 10,368 |
| **Saxon-HE 13.1 + SchXslt 1.10.1** | 10.177779 | 33.897973 | 51.677840 | 66.24 | 0.426 | 263,084 |
| **SaxonJS 2.7.0 + SchXslt 1.10.1** | 119.773571 | 166.765637 | 228.117469 | 8.08 | 0.052 | 556,316 |

In this single session, `ValMatik 5.1.0` achieved **5.68×** the throughput of the `Saxon-HE 13.1` pipeline and **46.57×** that of `SaxonJS 2.7.0`. Do not generalize this result to arbitrary validation chains. Across three separate alternating runs on the same host, `v5.0.0` and `v5.1.0` recorded medians of `398.09` and `364.56 docs/s` respectively (run ordering fluctuated within shared-host variance, showing no statistically repeatable speed difference between `v5.0.0` and `v5.1.0`).

Child Peak RSS is measured via Linux `wait4` and includes runtime startup and compilation memory inherited during process lifetime. Self-reported native Rust `VmHWM` values are `7,704 KiB` (`v5.1.0`) and `7,712 KiB` (`v5.0.0`). Timed execution order was `SaxonJS` → `ValMatik 5.0.0` → `Saxon-HE` → `ValMatik 5.1.0`.

To verify [`data/phase2/summary.csv`](data/phase2/summary.csv) and audit all `100` recorded per-document decisions offline:

~~~sh
python3 phase2.py --verify --out data/phase2
~~~

To re-run the live benchmark after preparing inputs with `replay.sh`:

~~~sh
(cd ../valmatik-v5.0.0 && cargo build --locked --release --example lab)
(cd ../valmatik-v5.1.0 && cargo build --locked --release --example lab)
python3 phase2.py
~~~

## 3. Earlier Baseline · ValMatik 4.1.0 vs. Saxon-HE 13.1 & SaxonJS 2.7

**Can Matik** · December 14, 2026 · `Apache-2.0 OR MIT`

Measured across the same `100` documents (`10` timed passes per document, `1,000` validations total):

| Validation Pipeline | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s |
| :--- | ---: | ---: | ---: | ---: |
| **ValMatik 4.1.0** | 2.535 | 4.866 | 8.903 | 340.76 |
| **Saxon-HE 13.1 + SchXslt 1.10.1** | 11.217 | 28.995 | 38.393 | 76.11 |
| **SaxonJS 2.7 + SchXslt 1.10.1** | 136.129 | 199.922 | 255.290 | 7.03 |

All three engines matched `100 / 100` decisions and `147` total unique per-document error IDs (`4.48×` Saxon-HE and `48.47×` SaxonJS throughput).

## Scope & Methodology (`phase2` Linux EPYC Archive)

- **Dataset:** `OK/0001.xml–0050.xml` and `MULTI/0001.xml–0050.xml` from `EU-BIS-3.1` interleaved deterministically (`674,676 bytes` total; document list in `data/names`).
- **Rulesets:** Identical `CEN-EN16931-UBL.sch` (`982` assertions) and `PEPPOL-EN16931-UBL.sch` (`294` assertions). XSD and French CTC rules are excluded from this micro-benchmark.
- **Pipelines:** ValMatik executes compiled Schematron rules directly in default numeric mode. For Saxon-HE and SaxonJS, `SchXslt 1.10.1` compiles both `.sch` files into SVRL-producing XSLT 2.0 stylesheets; Saxon-HE runs the XSLT on `OpenJDK 21`, while SaxonJS runs SEF bundles compiled via `xslt3 2.7.0` on `Node.js 24.24.0`.
- **Host Environment:** Linux `x86-64`, `AMD EPYC 7763` pinned to logical CPU 1 (`taskset`), single active benchmark process at a time, inputs pre-loaded in memory. Percentiles (`P50`, `P95`, `P99`) correspond to sorted samples `500`, `950`, and `990` out of `1,000`; `Docs/s` is computed from total wall-clock elapsed time across `1,000` validations.

### Supplemental `v4.1.0` vs. `v5.0.0` Back-to-Back Median (3 Runs, Logical CPU 1)

| Version | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s | Peak RSS (`VmHWM` KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `4.1.0` | 2.233 | 4.078 | 5.217 | 413.16 | 7,128 |
| `5.0.0` | 2.142 | 3.861 | 5.045 | 431.02 | 7,688 |

## Linux launch overhead and peak memory

[Hosted probe 49961780552](https://github.com/valmatik/valmatik/actions/runs/49961780552)
used the same Python launcher, Rust executable and 22 fixtures as the repeated
benchmark. The control exits after reading its own /proc/self/status. The
workloads sample VmHWM after the timed loop and sorting, before process exit.
Each pair below is wait4 ru_maxrss / process VmHWM in KiB.

| Extra memory held by launcher | Control | 1 thread | 8 threads | 16 threads |
| --- | ---: | ---: | ---: | ---: |
| 0 MiB | 19956 / 2440 | 19956 / 8212 | 19956 / 13636 | 19956 / 18864 |
| 64 MiB | 85492 / 2448 | 85492 / 8200 | 85492 / 13680 | 85492 / 18768 |

Adding 65536 KiB to the launcher raised every wait4 result by exactly that
amount. This launch path includes a pre-exec memory floor. VmHWM samples the
current executable and excludes any later shutdown peak. Treat the identical
34684 KiB 1-thread values in [run 49855856745](https://github.com/valmatik/valmatik/actions/runs/49855856745)
as launcher-sensitive. Keep those observations and the Windows PeakWorkingSetSize
archive separate. This single-host diagnostic cannot establish cross-engine
memory ratios. Reproduce with the manual Linux peak memory diagnostic workflow.
