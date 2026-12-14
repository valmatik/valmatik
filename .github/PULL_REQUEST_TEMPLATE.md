## Summary

- **Scope:** (e.g., XPath VM lowering / XSD facet / X-Ray Inspector / LSP)
- **Jurisdiction / Standard (if applicable):**

## Verification Checklist

- [ ] Contains **zero real customer invoices, tax IDs, IBANs, or PII** (all fixtures are synthetic `CC0-1.0` or verified redistributable official samples)
- [ ] `cargo test --locked --release` passes with `0` warnings
- [ ] `cargo test --locked --release --no-default-features --features safe-only` passes
- [ ] `python3 tools/verify_public_artifacts.py` passes
