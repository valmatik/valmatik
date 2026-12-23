#!/usr/bin/env python3
"""Verify ValMatik X-Ray v2 Business Term registry and multi-language rule catalogs."""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BT_PATH = ROOT / "crates" / "valmatik" / "src" / "bt_registry.json"
I18N_DIR = ROOT / "web" / "i18n"
LOCALES = ("en", "tr", "de", "fr", "pl", "ar", "es")
FULL_PARITY_LOCALES = LOCALES
VALID_CATEGORIES = {"math", "vat", "mandatory", "id", "payment", "code", "format", "profile", "schema"}

errors: list[str] = []


def unique_rules(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            errors.append(f"Duplicate JSON key: {key}")
        obj[key] = value
    return obj

bt = json.loads(BT_PATH.read_text(encoding="utf-8"))
if bt.get("termCount") != len(bt.get("terms", [])) or bt.get("termCount", 0) < 160:
    errors.append(f"bt_registry.json termCount mismatch or < 160: {bt.get('termCount')}")
if bt.get("bgCount") != len(bt.get("bgs", [])) or bt.get("bgCount", 0) < 33:
    errors.append(f"bt_registry.json bgCount mismatch or < 33: {bt.get('bgCount')}")

for g in bt.get("groups", []):
    for loc in LOCALES:
        if not g.get("labels", {}).get(loc):
            errors.append(f"Group {g.get('id')} missing locale {loc}")

for bg in bt.get("bgs", []):
    if not bg.get("card") or not bg.get("members"):
        errors.append(f"BG {bg.get('bg')} missing card or members")
    for loc in LOCALES:
        if not bg.get("labels", {}).get(loc):
            errors.append(f"BG {bg.get('bg')} missing label locale {loc}")
        if not bg.get("desc", {}).get(loc):
            errors.append(f"BG {bg.get('bg')} missing desc locale {loc}")

for t in bt.get("terms", []):
    if not t.get("card") or not t.get("example"):
        errors.append(f"Term {t.get('bt')} missing card or example")
    for loc in LOCALES:
        if not t.get("labels", {}).get(loc):
            errors.append(f"Term {t.get('bt')} missing label locale {loc}")
        if not t.get("desc", {}).get(loc):
            errors.append(f"Term {t.get('bt')} missing desc locale {loc}")

for cl_name, codes in bt.get("codeHints", {}).items():
    for code, entry in codes.items():
        for loc in LOCALES:
            if not entry.get("labels", {}).get(loc):
                errors.append(f"codeHints[{cl_name}][{code}] missing locale {loc}")

if not bt.get("xmlOrder", {}).get("ubl") or not bt.get("xmlOrder", {}).get("cii"):
    errors.append("bt_registry.json missing xmlOrder for ubl/cii")

catalogs: dict[str, dict[str, dict[str, str]]] = {}
for loc in LOCALES:
    fp = I18N_DIR / f"rules.{loc}.json"
    if not fp.exists():
        errors.append(f"Missing rule catalog {fp.name}")
        continue
    text = fp.read_text(encoding="utf-8")
    data = json.loads(text, object_pairs_hook=unique_rules)
    catalogs[loc] = data
    if loc in FULL_PARITY_LOCALES and len(data) < 2794:
        errors.append(f"{fp.name} has only {len(data)} entries (expected >= 2794)")
    for rid, row in data.items():
        cat = row.get("c", "")
        title = row.get("t", "")
        how = row.get("h", "")
        if cat not in VALID_CATEGORIES:
            errors.append(f"{fp.name} rule {rid} invalid category: {cat!r}")
        if not isinstance(title, str) or not title.strip():
            errors.append(f"{fp.name} rule {rid} empty title")
        elif "…" in title or "..." in title:
            errors.append(f"{fp.name} rule {rid} truncated title: {title!r}")
        if not isinstance(how, str) or not how.strip():
            errors.append(f"{fp.name} rule {rid} empty fix hint")
        elif "…" in how or "..." in how:
            errors.append(f"{fp.name} rule {rid} truncated fix hint")

if "en" in catalogs:
    en_keys = set(catalogs["en"].keys())
    for loc in LOCALES:
        if loc == "en" or loc not in catalogs:
            continue
        loc_keys = set(catalogs[loc].keys())
        extra = sorted(loc_keys - en_keys)
        if extra:
            errors.append(f"rules.{loc}.json has {len(extra)} unknown keys (e.g. {extra[:5]})")
        if loc in FULL_PARITY_LOCALES:
            missing = sorted(en_keys - loc_keys)
            if missing:
                errors.append(f"rules.{loc}.json missing {len(missing)} keys (e.g. {missing[:5]})")
        for rid in en_keys & loc_keys:
            if catalogs[loc][rid].get("c") != catalogs["en"][rid].get("c"):
                errors.append(
                    f"rules.{loc}.json category mismatch on {rid}: "
                    f"{catalogs[loc][rid].get('c')} != {catalogs['en'][rid].get('c')}"
                )

from xml_order import edges
for syntax in ("ubl", "cii"):
    for parent, child in set(edges(bt, syntax)):
        seq = bt.get("xmlOrder", {}).get(syntax, {}).get(parent, [])
        if not isinstance(seq, list) or child not in seq or len(seq) != len(set(seq)):
            errors.append(f"Invalid {syntax} xmlOrder for {parent}/{child}")

if errors:
    print("AUDIT FAILED:", len(errors), "issues")
    for e in errors[:25]:
        print(" -", e)
    sys.exit(1)

counts = ", ".join(f"{loc}={len(catalogs[loc])}" for loc in LOCALES)
print(f"OK: bt_registry ({bt['termCount']} BTs × 7 locales) + rule catalogs ({counts}) verified clean.")
