# Changelog

All notable changes to the ValMatik Open-Core Community Edition are documented in this file.

## [Unreleased]

### Added
- Upgraded `valmatik prove` (`valmatik-rules::analysis`) with engine-native Schematron soundness verification and impact-based triage (`coordinated-disclosure` vs. `spec-defect`), detecting `FORX0002` dynamic regular expressions, `count(A = B)` boolean-cardinality tautologies, vacuous leaf predicates, `XPTY0004` singleton cardinality hazards, and predicated ISO/IEC 19757-3 §6.5 rule shadowing, alongside `--cert`, `--emit-lean`, `--proven-only`, and `--track` flags for emitting formal JSON and Lean 4 soundness certificates.
- Added a runnable Schematron example to the Rust API documentation and a Linux peak memory diagnostic for hosted benchmarks.
- Documented `crates.io` (`cargo install valmatik`, `cargo binstall valmatik`), `docs.rs`, Homebrew tap (`brew install valmatik/tap/valmatik`), GitHub Action (`valmatik/validate-action@v1`), and `gh attestation verify` workflows in `README.md`.

### Changed
- Exercise fast and delayed intro loading with a controlled browser clock while measuring mobile paint in a separate real-time context.
- Added browser coverage for blocked storage, replay followed by reload, cold mobile LCP and keyboard installation choices.
- Updated `web/test/browser.js` to verify first-visit-only opening intro playback via `localStorage`, skipping repeat visits, new tabs, deep links (`/#...`, `/?...`), and `prefers-reduced-motion: reduce`, while keeping explicit `/?intro=1` and `/#intro` replay.

### Fixed
- In strict XPath mode, report `XPTY0004` at the affected check when a string operation expects a single value. Keep static cardinality warnings separate from proven findings and mark unresolved obligations `REVIEW_REQUIRED`.
- Isolated read-only package checks from OIDC jobs and added an explicit, non-publishing authentication check. Browser checks now wait for diagnostic scrolling to finish.
- Require crates.io Trusted Publishing for live releases, reject ambiguous registry responses, and use `actions/attest@v4`. Corrected release metadata, archive paths and docs.
- Hardened `publish-crates.yml` and `release.yml` permissions, token environment scoping, concurrency, branch/tag ref guards, and idempotent already-published crate skipping.

## [1.1.1] - 2026-12-16

- Added GitHub build provenance attestations (`actions/attest-build-provenance`, verifiable via `gh attestation verify`) to `release.yml` for all four prebuilt CLI archives and `SHA256SUMS.txt`.
- Added `[package.metadata.binstall]` for `cargo-binstall` binary installs and a manual `publish-crates.yml` workflow supporting `crates.io` Trusted Publishing or `CARGO_REGISTRY_TOKEN`.
- Added a repeatable 1/8/16-thread benchmark workflow with pinned preparation, independent trials, median throughput, IQR and offline evidence checks. Historical measurements remain separate.

- Fixed a form routing conflict that could send newsletter subscriptions to the contact endpoint.

- Changed the benchmark section to show multi-core results and JVM controls directly, with accessible comparison tables and higher-contrast charts.
- Updated the ValMatik 1.1 overview, chapter links, transcript and metadata. The player now exposes native controls when JavaScript is unavailable.
- Added company and inquiry topic fields to the contact form and included the proofs page in the sitemap.

- Reconciled public documentation for `v1.1.0`: renamed `docs/AUTONOMOUS-FRONTIER-RND-REPORT.md` to `docs/PHASE2-VERIFICATION-REPORT.md` with updated KoSIT `BR-DE` `96/96` resolution and Community vs. archived pre-split Enterprise scope notes, aligned `README.md`, `docs/VALIDATOR_COMPARISON.md`, and `docs/W3C-QT3-XSTS-CONFORMANCE.md` to `1.1.0`, added `v1.1.0` prebuilt binary download links, clarified pure-Rust `#![forbid(unsafe_code)]` RFC 1950/1951 Zlib/DEFLATE (`flate.rs`) and targeted `QT3` `fn:matches` edge cases, and simplified `AGENTS.md` contributor guidance.
- Added reproducible supplemental JVM tuning control runs (`-Xmx96m`, `-Xmx128m`, and default heap with `5,500`-document C2 warmup) for `Saxon-HE 13.1 + SchXslt2 1.11.4` (`22/22` parity, zero OOM) in `bench/competitors/README.md` and `README.md`.
- Updated `web/seo.js` landing metadata title and `web/test/browser.js` to verify immediate splash-free `/` landing alongside opt-in `/?intro=1` and `/#intro` intro playback.

- Add a reproducible `v1.1.0` single-core and multi-core (`1T`, `8T`, `16T`) XSLT 3.0 competitor benchmark suite (`bench/competitors/bench_v110.py`, `BenchMulti.java`, `bench_multi.mjs`, `crates/valmatik/examples/bench_v110.rs`) comparing ValMatik against `Saxon-HE 13.1 + SchXslt2 1.11.4` (XSLT 3.0), `Saxon-HE 13.1 + SchXslt 1.10.1` (XSLT 2.0), `SaxonJS 2.7.0`, and `SaxonJS-HE 3.0.0-beta2` (XSLT 3.0 SEF) with `22/22` exact fatal/warning/info parity, offline CI verification, and refreshed dark/light SVG charts.

- Use high-contrast white text on primary emerald buttons, add a theme-matched cover overlay for the launch film player, fix contact form vertical stretching with uniform 46px submit buttons and scroll-driven card reveals, and align X-Ray modal toolbar, titlebar, and split pane header heights across desktop and mobile viewports.

- Align X-Ray modal toolbar controls, titlebar actions, and split pane headers to uniform pixel heights across desktop and mobile viewports.

- Color the landing validation network with valid emerald and invalid crimson document clusters, pause it during the opening animation, and verify the two-color intro split in both themes.

- Connect the landing sections with a pointer-responsive network, support dropping files anywhere in the introduction, and improve selection contrast in both themes.

- Restore the bundled Peppol VM-QL example by inlining the Greek tax ID checksum from the source schema.

- Add visible local drop targets and progress for up to 50 invoices, plus interactive Kani and Lean networks, a motion toggle and collapsible technical details.

- Use native PowerShell archive extraction on Windows release runners.

## [1.1.0] - 2026-12-16

- Respect CII qualified date prefixes and existing date alternatives in the XML field guide. Verify packaged executables on their native runners.
- Package the CLI for Linux x86-64 and ARM64, macOS ARM64 and Windows x86-64 with SHA-256 checksums.
- Generate UBL 2.1 and CII D16B sibling positions from pinned schema archives. Show related rules and supporting amounts in offline X-Ray reports.
- Check the Peppol demo from initial diagnosis through repair, revalidation and restore.

### Added
- **ValMatik X-Ray Reasoner — Constraint Diagnosis, Counterfactual What-If Verification & Universal XML Field Guide (`crates/valmatik-rules/src/analysis.rs`, `crates/valmatik/src/xray_diagnose.rs`, `crates/valmatik/src/xray_guide.mjs`, `crates/valmatik/src/bt_registry.json` v2.0, `web/playground.js`)**:
  - Static per-assert AST XML field/attribute read-set extraction (`rule_field_deps`) across any compiled Schematron schema.
  - Pure safe Rust Model-Based Diagnosis (`xray_diagnose.rs`) detecting coupled conflict clusters and multi-way accounting/VAT contradictions (`Σ BT-131` vs `Σ BT-116` vs `BT-106`/`BT-109`), running counterfactual dry-runs (`simulate_edits` + on-demand WASM `vm_simulate_edits`) to warn before single-field edits break coupled rules (`BR-CO-13`), and generating verified Minimal Correction Subsets (`reconcile_to_lines` with atomic unsigned working-copy application + `reconcile_to_header` ERP advisory).
  - Upgraded `bt_registry.json` to v2.0 with all 33 EN 16931 Business Groups (`BG-0`–`BG-32`), 6-language semantic descriptions, cardinalities, CC0-1.0 examples, codelists, conditional trigger code decoders (`UNCL4461`, `UNCL1001`, `UNCL5305`), and canonical W3C XSD `xs:sequence` child orders for UBL 2.1 and CII D16B.
  - Live XSD-ordered XML anchor resolution and minimal copyable XML snippet synthesis matching the loaded document's own namespace prefixes, exposed on both Diagnostics and Invoice Fields (`ⓘ`) panels.
- **Scalable X-Ray Proofs for Large Invoices (`crates/valmatik/src/xray_math.rs`, `crates/valmatik-xsd/src/location.rs`, `web/playground.js`)**: Invoices with more than 8 lines collapse `BR-CO-10` into a pinned summary (`Σ N lines`, expected, invoice total, signed delta) paired with deterministic Rust suspect detection (`line_fault` cross-linked from `PEPPOL-EN16931-R120`, `exact_delta`, `negative_line`, and `rounding_drift`), VAT category/rate subtotal buckets, a windowed 50-row searchable/sortable line explorer, capped editor/field DOM budgets, and `O(B + N log L)` `LineIndex` span resolution.
- Added crates.io package metadata (`repository`, `readme`, `keywords`, `categories`) and pinned internal workspace dependency versions across all four crates, verified by `cargo package --workspace --locked --no-verify` in CI.
- Added CPU instructions for node-bound quantifiers, string and sum projections, relative unions, indexed code lists, dates, positions and mapped predicates. The 43-schema audit now lowers 12,722 of 13,223 checks (96.21%). Unsupported expressions retain interpreter fallback.
- Compare severity-specific rule IDs with matching distributed EU and PHIVE Peppol stylesheets using `python tools/transpiler_parity.py --distributed target/distributed.json`. This is a correctness check separate from throughput measurements.
- Added keyboard-accessible film chapters and direct timestamp links.
- **XPath 3.0/3.1 & ISO Schematron 2020 (`queryBinding="xslt3"` / SchXslt2) Engine Support (`crates/valmatik-rules`)**: Added `let $v := ... return ...`, `||` string concatenation, `!` simple map, `=>` arrow operator, `contains-token`, 1-arg `tokenize`, `head`, `tail`, `has-children`, `min`, `max`, `avg`, 2-arg `sum`, `subsequence`, `index-of`, `zero-or-one`, `one-or-more`, `exactly-one`, ISO Schematron `<rule abstract="true">` / `<extends rule="..."/>` (including `<rules>` containers and cycle detection), `<pattern abstract="true">` / `is-a` / `<param>` query substitution, and `severity` attributes under `#![forbid(unsafe_code)]`.
- **3-Transpiler Differential Parity Harness (`tools/transpiler_parity.py`, `tests/xpath3_and_schxslt2_suite.rs`)**: Compares ValMatik (`ExactDecimal` and `--xpath20-strict`) against pinned `ISO Schematron Skeleton`, `SchXslt 1.10.1` (XSLT 2.0), and `SchXslt2 1.11.4` (XSLT 3.0) on `Saxon-HE 13.1` across public EU/Peppol schemas and synthetic `queryBinding="xslt3"` rulesets.
- Localized X-Ray example names, control labels and custom rule hints in six languages. The web build now reports retained chunks in `target/xray-assets.json`.
- **X-Ray v2 Arithmetic Proof & Root-Cause Cascade DAG (`crates/valmatik/src/xray_math.rs`)**: Read-only 128-bit base-10 arithmetic proof trees for `BR-CO-10`–`BR-CO-17`, `BR-S-09`, `PEPPOL-EN16931-R120`, and `ibr-co-10`–`17` across UBL 2.1 and UN/CEFACT CII D16B, showing signed terms, absent `0.00` terms (`BT-107`, `BT-108`), exact computed totals, signed delta, and root-cause vs. cascaded rule dependency grouping.
- **Complete 164-Term CEN EN 16931 Business Term Registry (`crates/valmatik/src/bt_registry.json`)**: Maps all `BT-1`–`BT-165` fields across `BG-0`–`BG-32` for UBL `Invoice`, UBL `CreditNote`, and CII D16B (including attribute-bound BTs such as `BT-130`, `BT-150`, and `BT-125`), with 6-language labels and searchable populated/missing inspection.
- **2-Tier Multi-Language Rule Explainer (`web/rule_explainer.js`, `web/i18n/rules.*.json`, `tools/audit_rule_i18n.py`)**: Deterministic 6-language explanations for structural/decimal/codelist rules paired with curated semantic rule catalogs (`en`, `tr`, `de`, `fr`, `pl`, `ar`) verified in CI.
- **X-Ray dialog**: Open a local inspector from the playground, follow a root cause to its XML lines, and compare signed terms with the invoice total. The new language picker starts with the first supported browser language.

### Changed
- Stripped non-runtime `custom:name` and `custom:producers` metadata sections from WebAssembly exports in `tools/offline_xray.py`, shrinking browser `valmatik.wasm` by ~518 KB (~33%) and reducing standalone offline X-Ray HTML size by ~690 KB while preserving `#![forbid(unsafe_code)]`.
- Content-hashed all immutable `/assets/*.css` and `/assets/*.js` URLs across generated static HTML pages in `web/build.js` and `web/seo.js`.
- Bundled `LICENSE` inside all four workspace crates, inlined self-contained fixtures in `crates/valmatik/tests/xray_blame_suite.rs`, excluded workspace-fixture tests from the `valmatik` crate tarball, and verified extracted `.crate` tarballs compile and pass tests offline in CI.
- Updated CI to build the `wasm32` target with `--profile browser` and cache `target/parity-tools` with `actions/cache@v6`.
- Keep the active document when an example fails to load and queue files dropped before the rule packs are ready.
- Updated the 90-second launch film, captions and transcript with local processing, benchmark scope, X-Ray file handling and the PINT-SG rule ordering example.
- X-Ray selects a matching example when switching rule packs. Local files display their own names and stay open across pack changes.
- Aligned the homepage heading, browser title and social previews with the ValMatik slogan.
- Updated the 60-second X-Ray film, synchronized English captions, poster and metadata. The new overview traces a €50 mismatch to XML line 79 and distinguishes proposed fixes from reported issues.
- Set the ValMatik wordmark in Alata Regular and updated the vector logos, social card and first-visit animation guidance.
- Added 1,396 individual explanations to the original 835 rules. Each of the 2,231 IDs now has a title and a suggested fix in English, Turkish, German, French, Polish and Arabic. CI checks matching IDs and categories.
- Updated CI and release workflows to Node 24 actions.

### Fixed
- Lazily shared a single `O(B + V log L)` `LineIndex` per validation pass in `crates/valmatik-rules/src/schematron.rs`, `crates/valmatik-xsd/src/xsd_engine.rs`, and all proof builders in `crates/valmatik/src/xray_math.rs`, deduplicated the proof cascade DAG lookup to `O(V)`, and pre-indexed attribute spans in `crates/valmatik/src/xray.rs` to keep multi-violation 2,000-line invoices linear.
- Restored keyboard focus on large-invoice X-Ray disclosure, suspect, and line-row activations (`aria-controls`, cached term indexing, page sync), added localized `sortBy` ARIA and term-aware summary labels in six languages, and normalized VAT rate percentages (`19` == `19.00`) in `xray_math.rs`.
- Avoided wrapping already root-anchored parenthesized union Schematron contexts (such as `(/Invoice | /CreditNote)[$flag]`) with a redundant `//` descendant scan in `crates/valmatik-rules/src/schematron.rs`, eliminating `O(N²)` re-evaluation on large invoices (e.g., 2,000-line Peppol BIS 3.0 validation dropped from ~1.58 s to ~157 ms).
- Fixed bytecode VM edge cases in `crates/valmatik-rules/src/cpu.rs`: excluded positional predicates (`//tag[1]` and unions `a/(b[1] | c)`) from global bucket/single-pick fast paths, fixed `Op::IsNan` boolean coercion so `number(true())` evaluates to `1` instead of `NaN`, and intercepted `u:checkSEOrgnr` before user-defined function fallback.
- Honor type families in `index-of`, XML whitespace in token functions, negative infinity in `subsequence`, and atomic focus in `has-children()`. The tolerant evaluator returns false for atomic focus where Saxon raises XPTY0004.
- Apply declared abstract pattern defaults, reject missing parameters, preserve literals, nested comments and qualified names, and prefer explicit severity. Track local variable scope and map focus during incremental analysis.
- Version the playground launcher from its SHA-256 digest on both publish paths. Exclude desktop QA, RPC, anonymization and standalone HTML rendering from the size-optimized browser build.
- Failed language downloads can be retried. Mobile XML navigation returns to the originating field.
- The inspector can retry a failed WebAssembly load without reloading the page. Direct links return keyboard focus to the launcher when closed. Editor code loads on demand, and the build versions the WebAssembly URL from its content.

- **XPath `u:slack(...)` RHS Blame Tracing (`crates/valmatik-rules/src/vm_expr.rs`)**: Preserved right-hand-side contributors when arithmetic tolerance assertions fail.

## [1.0.0] - 2026-12-15

Initial public open-source release (`Apache-2.0 OR MIT`) of the 4-crate zero-dependency Rust 2024 and WebAssembly e-invoicing validation engine.

### Added
- **`valmatik-tape`**: 4-tier SIMD XML/JSON `DocumentTape` (`AVX-512BW`, `AVX2`, `NEON`, `WASM128`, plus pure-safe scalar fallback), W3C XML 1.0 well-formedness guards, exact 128-bit base-10 `VmDecimal`, lossless `XML <-> .vmt (VMT\x04) <-> JSON` transcoding, zero-copy `VMTD` (`BorrowedTape`) with Zlib framing, and Factur-X PDF/A-3 XML extraction.
- **`valmatik-xsd`**: `#![forbid(unsafe_code)]` multi-file W3C XSD 1.0 validator with `SourceSpan` UTF-8/UTF-16 tracking and linear-time zero-ReDoS Thompson NFA regex matching.
- **`valmatik-rules`**: `#![forbid(unsafe_code)]` 16-byte aligned XPath 2.0 / ISO Schematron (`queryBinding="xslt2"`) bytecode VM (`85.32%` lowering rate across 43 audited schemas), dual numeric precision (`ExactDecimal` and `--xpath20-strict` for CEN EN 16931 Issue #526), compile-time static rule prover (`valmatik prove`), `.vmpack` binary rule bundles, and rule-less `<pattern>` global `<let>` variable promotion.
- **`valmatik` CLI & Libraries**: `validate`, `xray` (Read-Only Visual Blame in `html`, `pretty`, `json`, `sarif`, and `github` formats), `transcode`, `prove`, offline GDPR/KVKK `anonymize`, `lsp` (with companion VS Code extension in `editors/vscode-valmatik`), `pack-rules`, `transpile-vmql`, multi-core `qa-bench` / `diff`, `wasm32-unknown-unknown` build target, C-ABI shared library (`bindings/python/valmatik.py`), and native Node-API v8 addon (`bindings/node/valmatik.mjs`).
- **Verification & Benchmarks**: Reproducible single-core competitor benchmark suite vs. Saxon-HE 13.1 and SaxonJS 2.7.0 (`bench/competitors/`), 128,466-document QA audit artifacts (`docs/lab/phase2/`), W3C QT3/XSTS conformance subset report, and upstream shadowed Schematron rule advisory.
