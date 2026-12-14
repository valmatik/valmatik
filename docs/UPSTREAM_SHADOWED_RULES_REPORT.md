# Upstream Advisory: Shadowed (Unreachable) ISO Schematron Rules Across Official E-Invoicing Schemas

**Discovered via:** `valmatik prove` (ValMatik Static Schematron Analyzer `v5.1.0`)  
**Author:** Can Matik · **License:** `Apache-2.0 OR MIT`

## Technical Background (`ISO/IEC 19757-3 §6.5`)

Under **ISO/IEC 19757-3 (Schematron) Section 6.5**, within a single `<pattern>`, at most **one** `<rule>` fires for any given XML context node - specifically the **first** `<rule>` in document order whose `context` expression matches that node. Any subsequent `<rule>` inside the same `<pattern>` using an identical (or strictly narrower subset) `context` expression is permanently shadowed and **never executes** in compliant ISO Schematron / XSLT engines (`Saxon-HE`, `SchXslt`, `PHIVE`, `KoSIT`, and `ValMatik`).

Running ValMatik's static rule prover across the 43 bundled statutory rulesets (`13,223` assertions) identified **6 shadowed `<rule>` blocks** (`12` unreachable official business/syntax assertions) across three major international specifications:

```bash
cargo run --release --bin valmatik -- prove rules/en16931/EN16931-CII-validation-preprocessed.sch
```

## Summary of Affected Official Rulesets

| # | Standards Body & Specification | Upstream Repository / Authority | Unreachable Rule IDs | Impact |
| :--- | :--- | :--- | :--- | :--- |
| **1** | **European Commission - CEN EN 16931 (CII)** | `ConnectingEurope/eInvoicing-EN16931` | `CII-SR-039`, `CII-SR-040`, `CII-SR-041`, `CII-SR-042`, `CII-SR-043`, `CII-SR-044` | 6 syntax constraints inside `EN16931-CII-Syntax` never fire due to duplicate `<rule context>` |
| **2** | **France DGFiP / FNFE-MPE - CTC & Factur-X `V1.4.0.04`** | FNFE-MPE / AFNOR `XP Z12-012` | `BR-FR-CDV-07_MDT-38_no`, `BR-FR-DEC-01_BT-111` (CII & UBL), `BR-FR-16_BT-103` | **`fatal`** national decimal/currency & lifecycle assertions shadowed by earlier identical contexts |
| **3** | **OpenPeppol / Singapore IMDA - `PINT-SG 1.5.0`** | `OpenPEPPOL/peppol-bis-invoice-3` & IMDA | `BR-DEC-19-SG`, `BR-DEC-20-SG` | **`fatal`** GST tax rounding precision checks shadowed inside the same `<pattern>` |

## Recommended Upstream Fix

Merge assertions targeting identical XPath node contexts within the same `<pattern>` into a single `<rule context="...">` block, or split distinct validation passes into separate `<pattern>` elements so ISO Schematron first-rule lexical shadowing does not suppress downstream assertions. Full machine-readable static findings are logged in [`docs/lab/shadowing.csv`](lab/shadowing.csv) and [`docs/lab/phase2/findings.jsonl`](lab/phase2/findings.jsonl).
