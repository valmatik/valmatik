# W3C XPath (QT3) & XML Schema (XSTS) Conformance Subset Measurement

**ValMatik 5.1.0** · December 15, 2026 · **Can Matik**  
Copyright (c) 2025–2026 Can Matik · `SPDX-License-Identifier: Apache-2.0 OR MIT`

> **Community Edition `v1.1.0` Archive Note:** This conformance subset probe was recorded on the pre-split internal `5.1.0` build (the same core `valmatik-xsd` and `valmatik-rules` engine shipped in ValMatik Community Edition `v1.1.0`). Per [`lab/phase2/standards.csv`](lab/phase2/standards.csv), the `29` targeted `QT3` `fn:matches` discrepancies break down as `14/29` negated Unicode categories (`\P{...}`), `6/29` regex backreferences (`\1..\11`, deliberately omitted to guarantee linear-time zero-ReDoS Thompson NFA execution), `3/29` XML `\i`/`\I`/`\C` escapes, `3/29` `x`-flag whitespace, `2/29` character-class subtraction under `i`, and `1/29` Kelvin sign (`U+212A`) — with zero impact on official EN 16931, Peppol BIS, or KoSIT XRechnung regex assertions.

This empirical probe evaluates a targeted subset of official W3C test suites relevant to electronic invoicing schemas. It does **not** claim full W3C XPath 2.0, XPath 3.1, or XML Schema 1.0 specification conformance. Both the [detailed case log](lab/phase2/standards.csv) and [group summary](lab/phase2/standards-summary.csv) were generated in the same automated run.

| Test Group | Matched | Discrepancy | Inconclusive | Out of Scope |
| :--- | ---: | ---: | ---: | ---: |
| `QT3 contains` | 27 | 0 | 3 | 45 |
| `QT3 starts-with` | 27 | 0 | 2 | 35 |
| `QT3 ends-with` | 26 | 0 | 2 | 27 |
| `QT3 matches` | 59 | 29 | 1 | 77 |
| `QT3 empty` | 18 | 0 | 28 | 8 |
| `QT3 exists` | 19 | 0 | 32 | 7 |
| `QT3 boolean` | 63 | 0 | 51 | 29 |
| `QT3 not` | 35 | 4 | 30 | 14 |
| `QT3 deep-equal` | 0 | 0 | 152 | 111 |
| **QT3 Subset Total** | **274** | **33** | **301** | **353** |
| `XSTS DataTypes` | 150 | 2 | 98 | - |
| `XSTS Regex` | 246 | 4 | 0 | - |
| **XSTS Subset Total** | **396** | **6** | **98** | - |

## Methodology & Interpretation

Across nine QT3 function test files (`961` total records), the runner selects self-contained expressions requiring no external test environment, variable bindings (`$`), external documents, or higher-order dependencies, carrying a single `assert-true` or `assert-false` expectation. Each expression is wrapped in a synthetic Schematron assertion evaluated against a minimal root element in `--xpath20-strict` numeric mode. Expected `false` outcomes require an active assertion failure (compilation or runtime evaluation errors are classified as inconclusive rather than successful rejections). For example, `fn:deep-equal` is not implemented in `v5.1.0` (`152` inconclusive), and remaining behavioral differences concentrate in `fn:matches` (`29`) and `fn:not` (`4`).

Verified breakdown of the `29` `QT3 fn:matches` discrepancies logged in [`lab/phase2/standards.csv`](lab/phase2/standards.csv) (zero impact on official EN 16931, Peppol BIS, or KoSIT XRechnung regex assertions):

- **`14/29`** — negated Unicode general categories (`\P{...}`)
- **`6/29`** — regex backreferences (`\1..\11`), deliberately omitted to guarantee linear-time zero-ReDoS Thompson NFA execution
- **`3/29`** — XML NameChar escapes (`\i`, `\I`, `\C`)
- **`3/29`** — `x`-flag insignificant whitespace handling
- **`2/29`** — character-class subtraction under the case-insensitive (`i`) flag
- **`1/29`** — Kelvin sign (`U+212A`) case-folding edge case

For XSTS, the runner selects accepted single-schema instance tests expecting valid schemas without XSD 1.1-exclusive requirements, taking the first `250` qualifying entries in catalog order from each of `DataTypes` and `Regex`. Each case runs in an isolated temporary directory. Multi-file schema imports and schema-validity meta-tests are outside this probe; unsupported list and duration facets appear under `Inconclusive` with exact reasons logged in [`lab/phase2/standards.csv`](lab/phase2/standards.csv).

## Reproducing the Measurement

Pinned upstream test suite commits: [W3C QT3 (`201a6e46`)](https://github.com/w3c/qt3tests/tree/201a6e466940cdfc727f4babfedcde5332b9f578) and [W3C XSTS (`7bc3365c`)](https://github.com/w3c/xsdtests/tree/7bc3365c652a322f3d762021b3879eb92dae7e30) (not bundled in this repository archive):

~~~sh
mkdir -p ../standards51
curl -fsSL https://codeload.github.com/w3c/qt3tests/zip/201a6e466940cdfc727f4babfedcde5332b9f578 -o ../standards51/qt3tests.zip
curl -fsSL https://codeload.github.com/w3c/xsdtests/zip/7bc3365c652a322f3d762021b3879eb92dae7e30 -o ../standards51/xsdtests.zip
cargo build --release --bin valmatik
python3 tools/standards_subset.py target/release/valmatik ../standards51
~~~
