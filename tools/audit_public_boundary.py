#!/usr/bin/env python3
"""
ValMatik Forensic Open-Core Boundary Gate
=========================================
Audits a public Open-Core repository checkout (repos/valmatik) to guarantee that
zero Enterprise crates, restricted statutory rule packs, former lessee names,
private founder/admin files, or secrets ever leak into public GitHub.

Exit code 0 = CLEAN
Exit code 1 = VIOLATION FOUND
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

FORBIDDEN_PATHS = [
    "crates/valmatik-fix",
    "crates/valmatik-pdfa3",
    "crates/valmatik-crypto",
    "crates/valmatik-gpu",
    "rules/france",
    "rules/zatca",
    "rules/ksef_fa3",
    "rules/ksef",
    "rules/zugferd",
    "rules/pint",
    "rules/xrechnung",
    "rules/gib",
    "launch/",
    "research/",
    "GEMINI.md",
    ".env",
    "netlify/database",
    "admin/",
]

FORBIDDEN_FILENAMES = {
    ".env",
    ".env.local",
    ".env.production",
    "GEMINI.md",
    "valmatikd.rs",
    "mcp.rs",
    "contact.mjs",
}

FORBIDDEN_CONTENT_PATTERNS: list[tuple[str, re.Pattern[str], set[str]]] = [
    (
        "Former lessee identifier",
        re.compile(r"\b(sorgera|hyperval)\b", re.IGNORECASE),
        set(),
    ),
    (
        "Resend API key secret",
        re.compile(r"\bre_[A-Za-z0-9]{20,}\b"),
        set(),
    ),
    (
        "Resend webhook signing secret",
        re.compile(r"\bwhsec_[A-Za-z0-9+/=]{16,}\b"),
        set(),
    ),
    (
        "Postgres connection string secret",
        re.compile(r"postgres(?:ql)?://[^\s'\"`]+:[^\s'\"`]+@"),
        set(),
    ),
    (
        "Enterprise crate dependency in Cargo manifest",
        re.compile(
            r"\bvalmatik-(?:fix|pdfa3|crypto|gpu)\b",
        ),
        {"README.md", "docs/"},
    ),
    (
        "Enterprise internal symbol in Rust code",
        re.compile(r"\b(solve_minimal_repair|CanonicalInvoice)\b"),
        {"README.md", "docs/"},
    ),
]

TEXT_EXTENSIONS = {
    ".rs",
    ".toml",
    ".md",
    ".txt",
    ".json",
    ".yml",
    ".yaml",
    ".js",
    ".mjs",
    ".cjs",
    ".ts",
    ".tsx",
    ".mts",
    ".html",
    ".css",
    ".py",
    ".sh",
    ".ps1",
    ".sql",
    ".sch",
    ".xml",
}


def list_files(repo: Path) -> list[str]:
    if (repo / ".git").exists():
        res = subprocess.run(
            ["git", "-C", str(repo), "ls-files"],
            capture_output=True,
            text=True,
            check=False,
        )
        if res.returncode == 0 and res.stdout.strip():
            return [line.strip() for line in res.stdout.splitlines() if line.strip()]

    files: list[str] = []
    skip_dirs = {".git", "target", "node_modules", ".netlify", "dist"}
    for root, dirs, filenames in os.walk(repo):
        dirs[:] = [d for d in dirs if d not in skip_dirs]
        for fn in filenames:
            rel = (Path(root) / fn).relative_to(repo).as_posix()
            files.append(rel)
    return files


def is_allowed(rel_path: str, allow_prefixes: set[str]) -> bool:
    for prefix in allow_prefixes:
        if rel_path == prefix or rel_path.startswith(prefix):
            return True
    return False


def main() -> int:
    target = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    if not target.exists():
        print(f"ERROR: Target path does not exist: {target}", file=sys.stderr)
        return 1

    files = list_files(target)
    violations: list[str] = []
    self_path = Path(__file__).resolve()

    for rel in files:
        norm = rel.replace("\\", "/")
        name = Path(norm).name

        p = target / norm
        if p.resolve() == self_path or norm in {"tools/audit_public_boundary.py", "scripts/audit-public-boundary.py"}:
            continue

        for forbidden in FORBIDDEN_PATHS:
            if norm == forbidden.rstrip("/") or norm.startswith(forbidden):
                violations.append(f"[FORBIDDEN PATH] {norm} (matches '{forbidden}')")

        if name in FORBIDDEN_FILENAMES:
            violations.append(f"[FORBIDDEN FILE] {norm}")

        p = target / norm
        if not p.is_file():
            continue
        if p.suffix.lower() not in TEXT_EXTENSIONS and name not in {"LICENSE", "Dockerfile"}:
            continue

        try:
            text = p.read_text(encoding="utf-8", errors="ignore")
        except OSError as exc:
            violations.append(f"[READ ERROR] {norm}: {exc}")
            continue

        for label, pattern, allow_prefixes in FORBIDDEN_CONTENT_PATTERNS:
            if is_allowed(norm, allow_prefixes):
                continue
            for m in pattern.finditer(text):
                line_no = text.count("\n", 0, m.start()) + 1
                violations.append(f"[{label}] {norm}:{line_no} -> '{m.group(0)}'")
                break

    print(f"ValMatik Open-Core Boundary Audit: scanned {len(files)} files in {target}")
    if violations:
        print(f"FAILED with {len(violations)} violation(s):", file=sys.stderr)
        for v in violations:
            print(f"  - {v}", file=sys.stderr)
        return 1

    print("PASS: 0 Enterprise leaks, 0 restricted rules, 0 former lessee IDs, 0 secrets.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
