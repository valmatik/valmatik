#!/usr/bin/env python3
# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Verify SHA-256 integrity of bundled public EN 16931 / Peppol rules and fixtures."""
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "registry" / "public-manifest.json"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def build_manifest() -> dict:
    entries = []
    for folder, category, license_id in [
        ("rules", "rule", "EUPL-1.2 / OpenPeppol"),
        ("examples/xray", "example", "Apache-2.0 OR MIT"),
        ("fixtures/official", "fixture_official", "OpenPeppol / EUPL-1.2"),
        ("fixtures/torture", "fixture_synthetic", "CC0-1.0"),
        ("corpus/synthetic", "corpus_synthetic", "CC0-1.0"),
    ]:
        base = ROOT / folder
        if not base.exists():
            continue
        for p in sorted(base.rglob("*")):
            if p.is_file():
                rel = p.relative_to(ROOT).as_posix()
                entries.append(
                    {
                        "path": rel,
                        "category": category,
                        "license": license_id,
                        "bytes": p.stat().st_size,
                        "sha256": sha256_file(p),
                    }
                )
    return {
        "schema_version": "1.0.0",
        "edition": "ValMatik Community Edition",
        "artifacts": entries,
    }


def main() -> int:
    if "--write" in sys.argv:
        data = build_manifest()
        MANIFEST.parent.mkdir(parents=True, exist_ok=True)
        MANIFEST.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        print(f"Wrote {len(data['artifacts'])} artifact digests to {MANIFEST.relative_to(ROOT)}")
        return 0

    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    ok = 0
    failed = 0
    for item in data["artifacts"]:
        p = ROOT / item["path"]
        if not p.exists():
            print(f"[MISSING] {item['path']}")
            failed += 1
            continue
        actual = sha256_file(p)
        if actual == item["sha256"]:
            ok += 1
        else:
            print(f"[MISMATCH] {item['path']} expected={item['sha256']} actual={actual}")
            failed += 1
    print(f"Integrity verification complete: {ok} verified OK, {failed} failed.")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
