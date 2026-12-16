"""Rebuild only the sibling-order metadata used by the BT field guide.
Download the pinned JARs from https://repo.maven.apache.org/maven2/com/helger/
(ubl/ph-ubl21/10.3.0/ and cii/ph-cii-d16b/10.1.0/) into target/ first.
"""
import hashlib
import json
from pathlib import Path
import xml.etree.ElementTree as ET
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1]
registry = root / "crates/valmatik/src/bt_registry.json"
archives = {
    "ubl": ("ph-ubl21-10.3.0.jar", "db436470906c784987d3a3cc509ce7c954a1e0d4423cc9c0fc6b22cdbcb6df6f"),
    "cii": ("ph-cii-d16b-10.1.0.jar", "96de61ced70a5ceb1bcc97dc54f5bb102c3527d7bc27abd1e6a507ed6ade64d5"),
}

def edges(bt, syntax):
    for term in bt["terms"]:
        for path in term["paths"].get(syntax, []):
            parts = path.strip("/").split("/")
            for parent, child in zip(parts, parts[1:]):
                if not child.startswith("@"):
                    yield parent, child

def generate(bt, syntax):
    name, digest = archives[syntax]
    path = root / "target" / name
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(name)
    types, aliases = {}, {}
    parents = {p for p, _ in edges(bt, syntax)}
    with ZipFile(path) as z:
        for f in z.namelist():
            if not f.endswith(".xsd"):
                continue
            if syntax == "ubl" and Path(f).name not in {
                "UBL-Invoice-2.1.xsd", "UBL-CreditNote-2.1.xsd", "UBL-CommonAggregateComponents-2.1.xsd"
            }:
                continue
            schema = ET.fromstring(z.read(f))
            for t in schema.findall("{*}complexType"):
                seq = [e.get("ref", e.get("name", "")).split(":")[-1]
                       for group in ("sequence", "choice")
                       for e in t.findall("./{*}"+group+"/{*}element")]
                if seq:
                    types[t.get("name")] = seq
            for e in schema.iterfind(".//{*}element"):
                if e.get("name") in parents and e.get("type"):
                    aliases.setdefault(e.get("name"), set()).add(e.get("type").split(":")[-1])
    result = {}
    for p in sorted(parents):
        choices = {tuple(types[t]) for t in aliases.get(p, ()) if t in types}
        if len(choices) != 1:
            raise ValueError((p, aliases.get(p), choices))
        result[p] = list(choices.pop())
    return result

if __name__ == "__main__":
    bt = json.loads(registry.read_bytes())
    bt["xmlOrder"] = {s: generate(bt, s) for s in archives}
    for s in archives:
        print(s, len(bt["xmlOrder"][s]), sorted({(p,c) for p,c in edges(bt,s) if c not in bt["xmlOrder"][s][p]}))
    registry.write_text(json.dumps(bt, ensure_ascii=False, separators=(",", ":"))+"\n", encoding="utf8")
