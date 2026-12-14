# ValMatik 1.0.0 (Internal Build 5.1.0) vs. Saxon-HE 13.1 & SaxonJS 2.7.0 Benchmark Suite

**Author:** Can Matik · **Date:** December 15, 2026 · **License:** `Apache-2.0 OR MIT`

> **Version Mapping Note:** The raw archived CSV/TSV logs under `data/phase2/` were recorded immediately prior to the public `v1.0.0` Open-Core cut under the internal development tags `5.1.0` and `5.0.0`. Those archived files are preserved unmodified so offline checksum and parity verification (`python3 phase2.py --verify --out data/phase2`) passes reproducibly.

Each engine executed `100` warmup runs followed by `1,000` timed validations in the same single-core session across `100` distinct `EU-BIS-3.1` invoices (`50 OK + 50 MULTI` interleaved, `674,676 bytes`). Pass/fail decisions, error ID sets, and warning ID sets matched the reference baseline `100 / 100` across all four pipelines. The CEN and Peppol UBL Schematron layers comprise `1,276` checks (`982 + 294`). XSD validation, French national extensions, cold-start initialization, and disk I/O are excluded from timed execution. Note that the `SchXslt` pipeline constructs two SVRL XML result trees per document, which differs in output materialization cost from ValMatik's native diagnostic report.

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

## Earlier Baseline · ValMatik 4.1.0 vs. Saxon-HE 13.1 & SaxonJS 2.7

**Can Matik** · December 14, 2026 · `Apache-2.0 OR MIT`

Measured across the same `100` documents (`10` timed passes per document, `1,000` validations total):

| Validation Pipeline | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s |
| :--- | ---: | ---: | ---: | ---: |
| **ValMatik 4.1.0** | 2.535 | 4.866 | 8.903 | 340.76 |
| **Saxon-HE 13.1 + SchXslt 1.10.1** | 11.217 | 28.995 | 38.393 | 76.11 |
| **SaxonJS 2.7 + SchXslt 1.10.1** | 136.129 | 199.922 | 255.290 | 7.03 |

All three engines matched `100 / 100` decisions and `147` total unique per-document error IDs (`4.48×` Saxon-HE and `48.47×` SaxonJS throughput).

## Scope & Methodology

- **Dataset:** `OK/0001.xml–0050.xml` and `MULTI/0001.xml–0050.xml` from `EU-BIS-3.1` interleaved deterministically (`674,676 bytes` total; document list in `data/names`).
- **Rulesets:** Identical `CEN-EN16931-UBL.sch` (`982` assertions) and `PEPPOL-EN16931-UBL.sch` (`294` assertions). XSD and French CTC rules are excluded from this micro-benchmark.
- **Pipelines:** ValMatik executes compiled Schematron rules directly in default numeric mode. For Saxon-HE and SaxonJS, `SchXslt 1.10.1` compiles both `.sch` files into SVRL-producing XSLT 2.0 stylesheets; Saxon-HE runs the XSLT on `OpenJDK 21`, while SaxonJS runs SEF bundles compiled via `xslt3 2.7.0` on `Node.js 24.24.0`.
- **Host Environment:** Linux `x86-64`, `AMD EPYC 7763` pinned to logical CPU 1 (`taskset`), single active benchmark process at a time, inputs pre-loaded in memory. Percentiles (`P50`, `P95`, `P99`) correspond to sorted samples `500`, `950`, and `990` out of `1,000`; `Docs/s` is computed from total wall-clock elapsed time across `1,000` validations.

## Offline Verification & Full Replay

Run `python3 verify.py` in this directory to verify all recorded TSV outputs against `data/expected.tsv`. To replay from scratch on Linux (`bash`, `unzip`, `taskset`, `curl`, `python3`, `OpenJDK 21`, `Node.js`, `npm`, and `Rust`), place `Saxon-HE 13.1`, `XML Resolver 6.1.0`, and `EU-BIS-3.1.tar` in the expected sibling directories verified by `inputs.sha256`, then run:

~~~sh
curl -fsSL https://repo.maven.apache.org/maven2/name/dmaus/schxslt/schxslt/1.10.1/schxslt-1.10.1.jar -o sx.jar
bash replay.sh
~~~

## Supplemental `v4.1.0` vs. `v5.0.0` Back-to-Back Median (3 Runs, Logical CPU 1)

| Version | P50 (ms) | P95 (ms) | P99 (ms) | Docs/s | Peak RSS (`VmHWM` KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `4.1.0` | 2.233 | 4.078 | 5.217 | 413.16 | 7,128 |
| `5.0.0` | 2.142 | 3.861 | 5.045 | 431.02 | 7,688 |
