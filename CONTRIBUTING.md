# Contributing to ValMatik

Contributions covering XML/XSD/Schematron edge cases, W3C QT3/XSTS conformance, synthetic test fixtures, and performance benchmarks are welcome.

## Legal and Privacy Rules

1. **No production invoices:** Never submit real customer invoices, personal data (PII), tax IDs, IBANs, or confidential documents. All test fixtures must be synthetic (`CC0-1.0`) or officially redistributable public examples with verified licenses.
2. **Redistribution check:** Any PR adding schemas, Schematrons, or fixtures must state the upstream source URL and license confirming redistribution is permitted. Do not commit copyrighted or restricted national specifications (such as AFNOR XP Z12 or commercial schema bundles).
3. **Verification before opening a PR:**
   ```bash
   cargo test --locked --release
   cargo test --locked --release --no-default-features --features safe-only
   python3 tools/protocol_check.py target/release/valmatik
   python3 tools/verify_public_artifacts.py
   ```
