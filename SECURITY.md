# Security Policy

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `1.0.x` | Yes |

## Memory Safety and Attack Surface

- `valmatik-xsd` and `valmatik-rules` enforce `#![forbid(unsafe_code)]` unconditionally.
- `valmatik-tape` and `valmatik` compile with zero `unsafe` blocks under `cargo build --release --no-default-features --features safe-only`.
- Regular expressions run on a linear-time Thompson NFA engine (`valmatik-xsd`) that avoids catastrophic backtracking (`ReDoS`).
- The W3C XML 1.0 guard rejects entity expansion (`XXE` / Billion Laughs) and enforces `MAX_XML_DEPTH = 512`.
- Zlib-compressed `VMTD` and `.vmpack` frames enforce checksum and bounded expansion limits.

## Reporting a Vulnerability

Do not open public GitHub issues for suspected security vulnerabilities (parser panics, out-of-bounds reads, zip-bomb bypasses, or DoS payloads). Report issues privately with a minimal synthetic reproduction payload (never include real customer invoices or PII) by first requesting a private reporting channel through [ValMatik contact](https://valmatik.com/#contact). Leave exploit details and attachments out of the initial request.
