#!/usr/bin/env python3
# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""
Differential Schematron transpiler parity harness for ValMatik.

Compares ValMatik (default ExactDecimal and --xpath20-strict) against three
independent Schematron-to-XSLT transpilers running on Saxon-HE 13.1:
  1. ISO Schematron Skeleton (XSLT 2.0)
  2. SchXslt 1.10.1 (XSLT 2.0)
  3. SchXslt2 1.11.4 (XSLT 3.0)

Covers both:
  - Pinned public EU EN 16931 and Peppol BIS 3.0 Schematron layers across
    public UBL fixtures in this repository.
  - Synthetic queryBinding="xslt3" XPath 3.1 / ISO Schematron 2020 suite
    (let := return, ||, !, =>, contains-token, 1-arg tokenize, head/tail,
    has-children, min/max/avg, subsequence, index-of, abstract rules/extends,
    abstract patterns/is-a/param) verified 1:1 against SchXslt2 1.11.4.
"""

from __future__ import annotations

import argparse
import concurrent.futures as cf
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

PINNED_TOOLS = {
    "saxon.jar": (
        "https://repo.maven.apache.org/maven2/net/sf/saxon/Saxon-HE/13.1/Saxon-HE-13.1.jar",
        "91986ee8d80c4bafce10decfff01e618c00bd6368f0103da59b2b88b19cf75d3",
    ),
    "resolver.jar": (
        "https://repo.maven.apache.org/maven2/org/xmlresolver/xmlresolver/6.1.0/xmlresolver-6.1.0.jar",
        "bf787a469cfc591e3a896dc8ef388c2c8bce11500cc7d37aed16113728382033",
    ),
    "resolver-data.jar": (
        "https://repo.maven.apache.org/maven2/org/xmlresolver/xmlresolver/6.1.0/xmlresolver-6.1.0-data.jar",
        "1d6e4db99401ae8ba3c390ab7cb4d794a46084e1a36bdcafae91e2338e7c5b0d",
    ),
    "schxslt.zip": (
        "https://repo.maven.apache.org/maven2/name/dmaus/schxslt/schxslt/1.10.1/schxslt-1.10.1-xslt-only.zip",
        "b5d5956e78750a2fcd954bee1719c7a3c7ecda18f3e9bdd55d024744f27af762",
    ),
    "schxslt2.jar": (
        "https://repo.maven.apache.org/maven2/name/dmaus/schxslt/schxslt2/1.11.4/schxslt2-1.11.4.jar",
        "65f09bec453ab3a4291d14334aecd1c1264ad6859195587bdfc0e3c494e947d6",
    ),
    "iso_dsdl_include.xsl": (
        "https://raw.githubusercontent.com/Schematron/schematron/77dcd36c53d12ed786c144ece3b2af7694abdc56/trunk/schematron/code/iso_dsdl_include.xsl",
        "43ff20a1afd89d8a744d1c0b8df94ac5559ffa6a820d1ffbf508d6431ee4fdd9",
    ),
    "iso_abstract_expand.xsl": (
        "https://raw.githubusercontent.com/Schematron/schematron/77dcd36c53d12ed786c144ece3b2af7694abdc56/trunk/schematron/code/iso_abstract_expand.xsl",
        "c5267f124abf23eeb6669884e40a98607c055bfaa1f39e73b7d578feceeb6e46",
    ),
    "iso_svrl_for_xslt2.xsl": (
        "https://raw.githubusercontent.com/Schematron/schematron/77dcd36c53d12ed786c144ece3b2af7694abdc56/trunk/schematron/code/iso_svrl_for_xslt2.xsl",
        "0588d617924a0686255f6d182633d434c7986d561be8fcc3b363907d3f671b26",
    ),
    "iso_schematron_skeleton_for_saxon.xsl": (
        "https://raw.githubusercontent.com/Schematron/schematron/77dcd36c53d12ed786c144ece3b2af7694abdc56/trunk/schematron/code/iso_schematron_skeleton_for_saxon.xsl",
        "95f3195d9f437ea8ff5f75d1a27f4e68ae20b236fe0d4a217bb4209f498a10a3",
    ),
}

XSLT3_SAMPLE_XML = """<?xml version="1.0" encoding="UTF-8"?>
<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
         xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
         xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
  <cbc:ID>  inv-2026-001  </cbc:ID>
  <cbc:Note>urgent   peppol   b2b</cbc:Note>
  <cbc:DocumentCurrencyCode>EUR</cbc:DocumentCurrencyCode>
  <cac:LegalMonetaryTotal>
    <cbc:LineExtensionAmount currencyID="EUR">100.00</cbc:LineExtensionAmount>
    <cbc:PayableAmount currencyID="EUR">119.00</cbc:PayableAmount>
  </cac:LegalMonetaryTotal>
  <cac:InvoiceLine>
    <cbc:ID>1</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">60.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>2</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">40.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
  <cac:InvoiceLine>
    <cbc:ID>3</cbc:ID>
    <cbc:LineExtensionAmount currencyID="EUR">0.00</cbc:LineExtensionAmount>
  </cac:InvoiceLine>
</Invoice>
"""

XSLT3_SCH = """<?xml version="1.0" encoding="UTF-8"?>
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt3">
  <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
  <ns prefix="ubl" uri="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>
  <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
  <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>

  <pattern id="xpath3-core">
    <rule context="ubl:Invoice">
      <extends rule="abs-currency"/>
      <assert id="X3-LET-PASS" flag="fatal"
              test="let $sum := sum(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)),
                        $tot := xs:decimal(cac:LegalMonetaryTotal/cbc:LineExtensionAmount)
                    return $sum = $tot">Line sum must equal total.</assert>
      <assert id="X3-LET-FAIL" flag="fatal"
              test="let $sum := sum(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount))
                    return $sum = 999.00">Intentional let failure.</assert>
      <assert id="X3-CONCAT-PASS" flag="fatal"
              test="(normalize-space(cbc:ID) || ':' || cbc:DocumentCurrencyCode) = 'inv-2026-001:EUR'">Concat check.</assert>
      <assert id="X3-ARROW-PASS" flag="fatal"
              test="(cbc:ID => normalize-space() => upper-case()) = 'INV-2026-001'">Arrow check.</assert>
      <assert id="X3-MAP-PASS" flag="fatal"
              test="sum(cac:InvoiceLine ! (xs:decimal(cbc:LineExtensionAmount) * 2)) = 200.00">Simple map check.</assert>
      <assert id="X3-MAP-DUP" flag="fatal"
              test="count(('a', 'b', 'c') ! 'x') = 3">Simple map duplicates check.</assert>
      <assert id="X3-TOKEN-PASS" flag="fatal"
              test="contains-token(cbc:Note, 'peppol') and count(tokenize(cbc:Note)) = 3">Token check.</assert>
      <assert id="X3-TOKEN-FAIL" severity="warning"
              test="contains-token(cbc:Note, 'pepp')">Partial token must fail.</assert>
      <assert id="X3-SEQ-PASS" flag="fatal"
              test="head(cac:InvoiceLine/cbc:ID) = '1' and count(tail(cac:InvoiceLine/cbc:ID)) = 2 and has-children(cac:LegalMonetaryTotal)">Sequence check.</assert>
      <assert id="X3-INDEX" test="count(index-of(('1','01',1),1)) = 1 and index-of(('1','01',1),1) = 3 and count(index-of((true(),'true'),true())) = 1 and empty(index-of(cac:InvoiceLine/cbc:ID,1)) and index-of(cac:InvoiceLine/cbc:ID,'1') = 1">Type families</assert>
      <assert id="X3-INF" test="count(subsequence((1,2),xs:double('-INF'))) = 2 and empty(subsequence((1,2),xs:double('-INF'),xs:double('INF'))) and empty(subsequence((1,2),xs:double('INF')))">Infinite bounds</assert>
      <assert id="X3-SPACE" test="count(tokenize('a&#160;b c')) = 2 and contains-token('a&#160;b c','a&#160;b') and not(contains-token('a&#160;b c','b'))">XML whitespace</assert>
      <assert id="X3-NODE" test="cac:LegalMonetaryTotal ! has-children()">Node focus</assert>
      <assert id="X3-AGG-PASS" flag="fatal"
              test="min(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)) = 0.00
                    and max(cac:InvoiceLine/xs:decimal(cbc:LineExtensionAmount)) = 60.00
                    and round(avg((10, 20, 30))) = 20
                    and count(subsequence(cac:InvoiceLine, 2, 2)) = 2
                    and index-of(('EUR', 'USD', 'EUR'), 'EUR')[2] = 3
                    and exactly-one(cbc:DocumentCurrencyCode) = 'EUR'
                    and exists(one-or-more(cac:InvoiceLine))
                    and empty(zero-or-one(()))">Aggregates check.</assert>
    </rule>
  </pattern>

  <rules>
    <rule abstract="true" id="abs-currency">
      <let name="cur" value="string(cbc:DocumentCurrencyCode)"/>
      <assert id="ABS-CUR-PASS" flag="fatal" test="string-length($cur) = 3">Currency length check.</assert>
      <assert id="ABS-CUR-FAIL" severity="info" flag="fatal" role="warning" test="$cur = 'USD'">Non-USD warning.</assert>
    </rule>
  </rules>

  <pattern abstract="true" id="abs-amount-check">
    <param name="ctx"/>
    <param name="elem"/>
    <param name="min" value="50.00"/>
    <rule context="$ctx">
      <assert id="ABS-PAT-CHECK" flag="fatal" test="xs:decimal($elem) &gt;= $min">Minimum amount check.</assert>
    </rule>
  </pattern>

  <pattern id="line-amount-min" is-a="abs-amount-check">
    <param name="ctx" value="cac:LegalMonetaryTotal"/>
    <param name="elem" value="cbc:PayableAmount"/>
  </pattern>

  <pattern id="line-amount-high" is-a="abs-amount-check">
    <param name="ctx" value="cac:LegalMonetaryTotal"/>
    <param name="elem" value="cbc:PayableAmount"/>
    <param name="min" value="500.00"/>
  </pattern>
</schema>
"""


# Compare each distributed stylesheet with the source from the same release.
# OpenPeppol publishes Schematron. The compiled validators below are PHIVE builds.
PHIVE = "https://raw.githubusercontent.com/phax/phive-rules/7fdd209fb57ca1fd5423de7211501e20faa5d65b/phive-rules-peppol/src/"
DISTRIBUTIONS = {
    "en16931-ubl-1.3.17.zip": (
        "https://github.com/ConnectingEurope/eInvoicing-EN16931/releases/download/validation-1.3.17/en16931-ubl-1.3.17.zip",
        "bf02a0e3f6cbe692a4a28e70be7bdcaded5612b4169b543e13d6cb4f33c29e92",
    ),
}
for version, source_hash, xsl_hash in [
    ("2026.5", "f637444fab75a6da7e5004f94a6de8e71383ef5658dafe6c68925103b17ea148", "8c318aad5a3fc1fc69897422e1d2f631d8894069be5ac20e3475c7e6a2b62aeb"),
    ("2026.11", "6436303f7a2c1a4bf5eddd5c89fb0c60e2d563cd725f2ab12b2fd5ad98680ad6", "4594015a4a2c05715dde9467aa849604ae9e1bd8d83f5522d0cca400413cb64f"),
]:
    DISTRIBUTIONS[f"peppol-{version}.sch"] = (
        PHIVE + f"test/resources/external/rule-source/openpeppol/{version}/PEPPOL-EN16931-UBL.sch", source_hash)
    DISTRIBUTIONS[f"peppol-{version}.xslt"] = (
        PHIVE + f"main/resources/external/schematron/openpeppol/{version}/xslt/PEPPOL-EN16931-UBL.xslt", xsl_hash)


def ensure_tools(cache_dir: Path, distributed: bool = False) -> None:
    cache_dir.mkdir(parents=True, exist_ok=True)
    assets = PINNED_TOOLS | DISTRIBUTIONS if distributed else PINNED_TOOLS
    for name, (url, expected) in assets.items():
        dest = cache_dir / name
        if not dest.exists():
            data = urllib.request.urlopen(url, timeout=60).read()
            actual = hashlib.sha256(data).hexdigest()
            if actual != expected:
                raise ValueError(f"SHA-256 mismatch for {name}: {actual} != {expected}")
            dest.write_bytes(data)
        else:
            actual = hashlib.sha256(dest.read_bytes()).hexdigest()
            if actual != expected:
                raise ValueError(f"Cached SHA-256 mismatch for {name}: {actual} != {expected}")
    sx1 = cache_dir / "sx"
    if not sx1.exists():
        with zipfile.ZipFile(cache_dir / "schxslt.zip") as zf:
            zf.extractall(sx1)
    sx2 = cache_dir / "sx2"
    if not (sx2 / "content" / "transpile.xsl").exists():
        with zipfile.ZipFile(cache_dir / "schxslt2.jar") as zf:
            zf.extract("content/transpile.xsl", sx2)


def run_saxon(cache_dir: Path, src: Path, xsl: Path, out: Path) -> None:
    sep = ";" if os.name == "nt" else ":"
    cp = sep.join(str(cache_dir / j) for j in ("saxon.jar", "resolver.jar", "resolver-data.jar"))
    # Pin en-US JVM locale so Saxon-HE XSLT 3.0 enum parsing (e.g. visibility="private")
    # is unaffected by Turkish/dotted-I OS locales.
    proc = subprocess.run(
        [
            "java",
            "-Duser.language=en",
            "-Duser.country=US",
            "-cp",
            cp,
            "net.sf.saxon.Transform",
            f"-s:{src}",
            f"-xsl:{xsl}",
            f"-o:{out}",
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if proc.returncode != 0:
        raise RuntimeError(f"Saxon failed ({xsl.name} on {src.name}): {proc.stderr.strip()[:600]}")


def parse_svrl(svrl: Path) -> tuple[list[str], list[str], list[str]]:
    tree = ET.parse(svrl)
    fatals, warnings, infos = [], [], []
    for tag in ("failed-assert", "successful-report"):
        for el in tree.findall(f".//{{*}}{tag}"):
            rid = el.get("id") or ""
            flag = (el.get("severity") or el.get("flag") or el.get("role") or "fatal").lower()
            if "warn" in flag:
                warnings.append(rid)
            elif "info" in flag:
                infos.append(rid)
            else:
                fatals.append(rid)
    return sorted(fatals), sorted(warnings), sorted(infos)


def eval_valmatik(exe: Path, sch: Path, xml: Path, strict: bool) -> tuple[list[str], list[str], list[str]]:
    cmd = [str(exe), "validate"]
    if strict:
        cmd.append("--xpath20-strict")
    cmd += ["--sch", f"l=L={sch}", str(xml)]
    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", check=True)
    data = json.loads(proc.stdout)
    fatals = sorted(e["id"] for e in data["errors"]["fatal"])
    warnings = sorted(e["id"] for e in data["errors"]["warning"])
    return fatals, warnings, sorted(e["id"] for e in data["errors"]["info"])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    default_bin = ROOT / "target" / "release" / ("valmatik.exe" if os.name == "nt" else "valmatik")
    parser.add_argument("--valmatik", type=Path, default=default_bin, help="Path to valmatik CLI binary")
    parser.add_argument(
        "--cache",
        type=Path,
        default=Path(tempfile.gettempdir()) / "valmatik-transpiler-cache",
        help="Cache directory for pinned Saxon-HE and Schematron transpilers",
    )
    parser.add_argument("--xslt3-only", action="store_true", help="Run only the XSLT 3.0 / SchXslt2 suite")
    parser.add_argument("--distributed", type=Path, metavar="REPORT",
                        help="Compare matching EU and PHIVE releases and write per-layer IDs to JSON")
    args = parser.parse_args()
    if args.distributed and args.xslt3_only:
        parser.error("choose --distributed or --xslt3-only")

    if not args.valmatik.exists():
        print(f"ERROR: valmatik binary not found at {args.valmatik}", file=sys.stderr)
        return 2

    ensure_tools(args.cache, bool(args.distributed))
    with tempfile.TemporaryDirectory(prefix="valmatik-parity-") as tmp:
        return run_suites(args, Path(tmp))


def run_suites(args: argparse.Namespace, work: Path) -> int:
    summary: dict[str, object] = {"transpilers": ["ISO-Skeleton", "SchXslt-1.10.1", "SchXslt2-1.11.4"], "suites": []}

    # 1. Native queryBinding="xslt3" suite verified against SchXslt2 1.11.4 (XSLT 3.0)
    x3_sch = work / "xslt3_parity.sch"
    x3_xml = work / "xslt3_sample.xml"
    x3_xsl = work / "xslt3_parity.sx2.xsl"
    x3_svrl = work / "xslt3_sample.svrl"
    x3_sch.write_text(XSLT3_SCH, encoding="utf-8")
    x3_xml.write_text(XSLT3_SAMPLE_XML, encoding="utf-8")
    run_saxon(args.cache, x3_sch, args.cache / "sx2" / "content" / "transpile.xsl", x3_xsl)
    run_saxon(args.cache, x3_xml, x3_xsl, x3_svrl)
    sx2_res = parse_svrl(x3_svrl)
    vm_res = eval_valmatik(args.valmatik, x3_sch, x3_xml, strict=False)
    vm_strict_res = eval_valmatik(args.valmatik, x3_sch, x3_xml, strict=True)
    print(f"[XSLT 3.0 / SchXslt2 1.11.4] SchXslt2={sx2_res} ValMatik={vm_res} Strict={vm_strict_res}")
    expected = (["ABS-PAT-CHECK", "X3-LET-FAIL"], ["X3-TOKEN-FAIL"], ["ABS-CUR-FAIL"])
    if not (sx2_res == vm_res == vm_strict_res == expected):
        print("FAIL: XSLT 3.0 / SchXslt2 parity mismatch!", file=sys.stderr)
        return 1
    summary["suites"].append({"name": "xslt3-synthetic", "docs": 1, "diffs": 0, "result": sx2_res})

    # Saxon raises a type error on atomic focus. ValMatik deliberately returns
    # false in its tolerant evaluator. Neither may inspect the enclosing node.
    probe = work / "probe.sch"
    probe_xsl = work / "probe.xsl"
    for schema, error in [
        (XSLT3_SCH.replace('<param name="elem" value="cbc:PayableAmount"/>', "", 1), "not supplied"),
        (XSLT3_SCH.replace('cac:LegalMonetaryTotal ! has-children()', "not(('a') ! has-children())"), "XPTY0004"),
    ]:
        probe.write_text(schema, encoding="utf-8")
        try:
            run_saxon(args.cache, probe, args.cache / "sx2" / "content" / "transpile.xsl", probe_xsl)
            run_saxon(args.cache, x3_xml, probe_xsl, x3_svrl)
        except RuntimeError as exc:
            if error not in str(exc):
                raise
        else:
            raise AssertionError(f"Expected SchXslt2/Saxon diagnostic {error}")
    for strict in (False, True):
        if eval_valmatik(args.valmatik, probe, x3_xml, strict) != expected:
            raise AssertionError("Atomic context leaked an enclosing node")
    print("Atomic has-children(): Saxon XPTY0004, ValMatik false (tolerant mode)")
    if args.xslt3_only:
        print(json.dumps(summary, indent=2))
        return 0

    # 2. Official public EU EN 16931 & Peppol BIS 3.0 Schematron layers across public UBL fixtures
    fixtures = sorted(
        list((ROOT / "fixtures" / "official").glob("*.xml"))
        + list((ROOT / "fixtures" / "torture").glob("*.xml"))
        + list((ROOT / "corpus" / "synthetic").glob("syn_peppol_*.xml"))
    )
    schemas = [
        ("CEN-EN16931-UBL", ROOT / "rules" / "CEN-EN16931-UBL.sch"),
        ("PEPPOL-EN16931-UBL", ROOT / "rules" / "PEPPOL-EN16931-UBL.sch"),
        ("PEPPOL-EN16931-UBL-2026-05", ROOT / "rules" / "PEPPOL-EN16931-UBL-2026-05.sch"),
    ]

    shipped = {}
    if args.distributed:
        with zipfile.ZipFile(args.cache / "en16931-ubl-1.3.17.zip") as release:
            eu = Path(release.extract("schematron/preprocessed/EN16931-UBL-validation-preprocessed.sch", work))
            shipped["EU-1.3.17"] = Path(release.extract("xslt/EN16931-UBL-validation.xslt", work))
        schemas = [("EU-1.3.17", eu)]
        for version in ("2026.5", "2026.11"):
            name = f"PHIVE-Peppol-{version}"
            schemas.append((name, args.cache / f"peppol-{version}.sch"))
            shipped[name] = args.cache / f"peppol-{version}.xslt"
        summary = {"columns": ["fatal", "warning", "info"], "suites": []}
    total_diffs = 0
    for tag, sch in schemas:
        incl = work / f"{tag}.incl.sch"
        exp = work / f"{tag}.exp.sch"
        iso_xsl = work / f"{tag}.iso.xsl"
        sx1_xsl = work / f"{tag}.sx1.xsl"
        sx2_xsl = work / f"{tag}.sx2.xsl"
        run_saxon(args.cache, sch, args.cache / "sx2" / "content" / "transpile.xsl", sx2_xsl)
        records = {}
        if shipped:
            compiled = {"Distributed": shipped[tag], "SchXslt2": sx2_xsl}
        else:
            run_saxon(args.cache, sch, args.cache / "iso_dsdl_include.xsl", incl)
            run_saxon(args.cache, incl, args.cache / "iso_abstract_expand.xsl", exp)
            run_saxon(args.cache, exp, args.cache / "iso_svrl_for_xslt2.xsl", iso_xsl)
            run_saxon(args.cache, sch, args.cache / "sx" / "schxslt-1.10.1" / "2.0" / "compile-for-svrl.xsl", sx1_xsl)
            compiled = {"ISO": iso_xsl, "SchXslt1": sx1_xsl, "SchXslt2": sx2_xsl}
        suite_diffs = 0
        for xml in fixtures:
            with cf.ThreadPoolExecutor(5) as pool:
                futs = {}
                for k, xsl in compiled.items():
                    svrl = work / f"{tag}_{k}_{xml.stem}.svrl"
                    futs[k] = pool.submit(lambda x=xsl, s=svrl: (run_saxon(args.cache, xml, x, s), parse_svrl(s))[1])
                futs["ValMatik"] = pool.submit(eval_valmatik, args.valmatik, sch, xml, False)
                futs["ValMatik-Strict"] = pool.submit(eval_valmatik, args.valmatik, sch, xml, True)
                res = {k: f.result() for k, f in futs.items()}
            if shipped:
                records[xml.name] = res
            if len({tuple(map(tuple, v)) for v in res.values()}) != 1:
                suite_diffs += 1
                print(f"DIFF in {tag} / {xml.name}: {res}", file=sys.stderr)
        total_diffs += suite_diffs
        print(f"[{tag}] {len(fixtures)} fixtures x {len(compiled) + 2} pipelines: diffs={suite_diffs}")
        summary["suites"].append({"name": tag, "docs": len(fixtures), "diffs": suite_diffs})

        if shipped:
            summary["suites"][-1]["results"] = records
    if shipped:
        args.distributed.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    else:
        print(json.dumps(summary, indent=2))
    return 1 if total_diffs else 0


if __name__ == "__main__":
    raise SystemExit(main())
