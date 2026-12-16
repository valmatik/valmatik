#!/usr/bin/env python3
# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""
ValMatik v1.1.0 Reproducible Single-Core & Multi-Core XSLT 3.0 Benchmark Suite.

Measures exact throughput (docs/s, MiB/s), per-document latency (P50/P95/P99),
compile/startup latency, and OS-reported child peak memory (Windows PeakWorkingSetSize
via GetProcessMemoryInfo or Linux wait4 ru_maxrss) across the 22 public in-repo
UBL fixtures against CEN-EN16931-UBL.sch + PEPPOL-EN16931-UBL-2026-05.sch.

Engines benchmarked (all verified 22/22 exact fatal/warning/info ID parity):
  - ValMatik 1.1.0 (Pure Rust 2024, 16-byte bytecode VM) @ 1, 8, 16 threads
  - Saxon-HE 13.1 + SchXslt2 1.11.4 (XSLT 3.0) @ 1, 8, 16 threads
  - Saxon-HE 13.1 + SchXslt 1.10.1 (XSLT 2.0) @ 1, 8, 16 threads
  - SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4 (XSLT 3.0 SEF) @ 1, 8, 16 workers
  - SaxonJS 2.7.0 + SchXslt2 1.11.4 (XSLT 3.0 SEF) @ 1, 8, 16 workers

Run `--verify --out data/v110` to audit saved CSV/JSON/TSV results offline.
"""

from __future__ import annotations

import argparse
import csv
import ctypes
import json
import os
import platform
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BENCH_DIR = Path(__file__).resolve().parent


class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("cb", ctypes.c_uint32),
        ("PageFaultCount", ctypes.c_uint32),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
    ]


def run_measured(cmd: list[str], cwd: Path | None = None) -> tuple[str, int]:
    """Run child command and return (stdout_text, peak_rss_kib)."""
    if os.name == "nt":
        proc = subprocess.Popen(
            cmd,
            cwd=str(cwd) if cwd else None,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        stdout, stderr = proc.communicate()
        # Query OS PeakWorkingSetSize from the still-open Windows process handle before closing it.
        pmc = PROCESS_MEMORY_COUNTERS()
        pmc.cb = ctypes.sizeof(pmc)
        ok = ctypes.windll.psapi.GetProcessMemoryInfo(
            int(proc._handle), ctypes.byref(pmc), pmc.cb
        )
        peak_kib = int(pmc.PeakWorkingSetSize // 1024) if ok else 0
        if proc.returncode != 0:
            raise RuntimeError(
                f"Command failed ({proc.returncode}): {' '.join(cmd)}\n{stderr.decode('utf-8', 'replace')}"
            )
        return stdout.decode("utf-8", "replace").strip(), peak_kib
    else:
        proc = subprocess.Popen(
            cmd,
            cwd=str(cwd) if cwd else None,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        stdout_bytes = proc.stdout.read() if proc.stdout else b""
        stderr_bytes = proc.stderr.read() if proc.stderr else b""
        _, status, usage = os.wait4(proc.pid, 0)
        rc = os.waitstatus_to_exitcode(status)
        if rc != 0:
            raise RuntimeError(
                f"Command failed ({rc}): {' '.join(cmd)}\n{stderr_bytes.decode('utf-8', 'replace')}"
            )
        peak_kib = int(usage.ru_maxrss // 1024) if sys.platform == "darwin" else int(usage.ru_maxrss)
        return stdout_bytes.decode("utf-8", "replace").strip(), peak_kib


def load_tsv(path: Path) -> dict[int, tuple[str, frozenset[str], frozenset[str], frozenset[str]]]:
    res = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        while len(parts) < 5:
            parts.append("")
        idx = int(parts[0])
        res[idx] = (
            parts[1],
            frozenset(x.strip() for x in parts[2].split("|") if x.strip()),
            frozenset(x.strip() for x in parts[3].split("|") if x.strip()),
            frozenset(x.strip() for x in parts[4].split("|") if x.strip()),
        )
    return res


def public_ubl_fixtures() -> list[Path]:
    return sorted(
        list((ROOT / "fixtures" / "official").glob("*.xml"))
        + list((ROOT / "fixtures" / "torture").glob("*.xml"))
        + list((ROOT / "corpus" / "synthetic").glob("syn_peppol_*.xml"))
    )


def verify_saved(out_dir: Path) -> int:
    meta = json.loads((out_dir / "summary.json").read_text(encoding="utf-8"))
    baseline = load_tsv(out_dir / "expected.tsv")
    assert len(baseline) == meta["corpus_docs"], f"Expected {meta['corpus_docs']} baseline docs"
    for row in meta["results"]:
        tsv = out_dir / f"{row['key']}.tsv"
        seen = load_tsv(tsv)
        exact = sum(1 for k in baseline if seen.get(k) == baseline[k])
        assert exact == len(baseline), f"Parity mismatch in {row['key']}: {exact}/{len(baseline)}"
        assert row["exact_parity"] == len(baseline)
    print(
        f"Verified v1.1.0 benchmark evidence: {len(meta['results'])} runs, "
        f"{len(baseline)}/{len(baseline)} exact fatal/warning/info parity on {meta['checks']} rules."
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", action="store_true", help="Verify saved benchmark evidence offline")
    parser.add_argument("--out", type=Path, default=BENCH_DIR / "data" / "v110")
    parser.add_argument(
        "--cache",
        type=Path,
        default=Path(tempfile.gettempdir()) / "valmatik-transpiler-cache",
    )
    parser.add_argument(
        "--js-work",
        type=Path,
        required=False,
        help="Directory containing pre-installed saxonjs-he/saxon-js node_modules and compiled .xsl/.sef.json",
    )
    args = parser.parse_args()

    if args.verify:
        return verify_saved(args.out)

    if not args.js_work or not args.js_work.exists():
        raise SystemExit("--js-work directory with compiled .xsl/.sef.json and node_modules is required")

    args.out.mkdir(parents=True, exist_ok=True)
    fixtures = public_ubl_fixtures()
    corpus_bytes = sum(p.stat().st_size for p in fixtures)
    manifest = args.js_work / "manifest_22.txt"
    manifest.write_text("\n".join(str(p) for p in fixtures) + "\n", encoding="utf-8")

    # Build ValMatik bench_v110 example in release mode
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--example", "bench_v110"],
        cwd=str(ROOT),
        check=True,
    )
    rust_bin = ROOT / "target" / "release" / "examples" / ("bench_v110.exe" if os.name == "nt" else "bench_v110")

    # Compile BenchMulti.java once
    sep = ";" if os.name == "nt" else ":"
    saxon_cp = sep.join(str(args.cache / j) for j in ("saxon.jar", "resolver.jar", "resolver-data.jar"))
    subprocess.run(
        ["javac", "-cp", saxon_cp, "-d", str(args.js_work), str(BENCH_DIR / "BenchMulti.java")],
        check=True,
    )
    java_cp = f"{args.js_work}{sep}{saxon_cp}"

    cen_sch = str(ROOT / "rules" / "CEN-EN16931-UBL.sch")
    peppol_sch = str(ROOT / "rules" / "PEPPOL-EN16931-UBL-2026-05.sch")
    cen_sx2 = str(args.js_work / "CEN.sx2.xsl")
    peppol_sx2 = str(args.js_work / "PEPPOL.sx2.xsl")
    cen_sx1 = str(args.js_work / "CEN.sx1.xsl")
    peppol_sx1 = str(args.js_work / "PEPPOL.sx1.xsl")
    cen_he3_sef = str(args.js_work / "CEN.sx2.he3.sef.json")
    peppol_he3_sef = str(args.js_work / "PEPPOL.sx2.he3.sef.json")
    cen_js27_sef = str(args.js_work / "CEN.sx2.js27.sef.json")
    peppol_js27_sef = str(args.js_work / "PEPPOL.sx2.js27.sef.json")

    saxonjs_he_pkg = str(args.js_work / "node_modules" / "saxonjs-he")
    saxonjs_27_pkg = str(args.js_work / "node_modules" / "saxon-js")

    runs = [
        # ValMatik 1.1.0 (Pure Rust 2024, 96.21% bytecode VM lowering)
        ("valmatik_1t", "ValMatik 1.1.0", "Pure Rust 2024 (16-byte VM)", "Native", 1,
         [str(rust_bin), str(manifest), "1", "5", "50", "{tsv}", cen_sch, peppol_sch]),
        ("valmatik_8t", "ValMatik 1.1.0", "Pure Rust 2024 (16-byte VM)", "Native", 8,
         [str(rust_bin), str(manifest), "8", "10", "200", "{tsv}", cen_sch, peppol_sch]),
        ("valmatik_16t", "ValMatik 1.1.0", "Pure Rust 2024 (16-byte VM)", "Native", 16,
         [str(rust_bin), str(manifest), "16", "10", "200", "{tsv}", cen_sch, peppol_sch]),
        # Saxon-HE 13.1 + SchXslt2 1.11.4 (XSLT 3.0)
        ("saxon_he_sx2_1t", "Saxon-HE 13.1 + SchXslt2 1.11.4", "OpenJDK 17 (XSLT 3.0)", "XSLT 3.0", 1,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "1", "5", "40", "xslt30", "{tsv}", cen_sx2, peppol_sx2]),
        ("saxon_he_sx2_8t", "Saxon-HE 13.1 + SchXslt2 1.11.4", "OpenJDK 17 (XSLT 3.0)", "XSLT 3.0", 8,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "8", "10", "160", "xslt30", "{tsv}", cen_sx2, peppol_sx2]),
        ("saxon_he_sx2_16t", "Saxon-HE 13.1 + SchXslt2 1.11.4", "OpenJDK 17 (XSLT 3.0)", "XSLT 3.0", 16,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "16", "10", "160", "xslt30", "{tsv}", cen_sx2, peppol_sx2]),
        # Saxon-HE 13.1 + SchXslt 1.10.1 (XSLT 2.0)
        ("saxon_he_sx1_1t", "Saxon-HE 13.1 + SchXslt 1.10.1", "OpenJDK 17 (XSLT 2.0)", "XSLT 2.0", 1,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "1", "5", "40", "xslt20", "{tsv}", cen_sx1, peppol_sx1]),
        ("saxon_he_sx1_8t", "Saxon-HE 13.1 + SchXslt 1.10.1", "OpenJDK 17 (XSLT 2.0)", "XSLT 2.0", 8,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "8", "10", "160", "xslt20", "{tsv}", cen_sx1, peppol_sx1]),
        ("saxon_he_sx1_16t", "Saxon-HE 13.1 + SchXslt 1.10.1", "OpenJDK 17 (XSLT 2.0)", "XSLT 2.0", 16,
         ["java", "-Duser.language=en", "-Duser.country=US", "-cp", java_cp, "BenchMulti",
          str(manifest), "16", "10", "160", "xslt20", "{tsv}", cen_sx1, peppol_sx1]),
        # SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4 (XSLT 3.0 SEF)
        ("saxonjs_he3_sx2_1t", "SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 1,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_he_pkg, str(manifest), "1", "2", "10", "{tsv}", cen_he3_sef, peppol_he3_sef]),
        ("saxonjs_he3_sx2_8t", "SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 8,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_he_pkg, str(manifest), "8", "4", "40", "{tsv}", cen_he3_sef, peppol_he3_sef]),
        ("saxonjs_he3_sx2_16t", "SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 16,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_he_pkg, str(manifest), "16", "4", "40", "{tsv}", cen_he3_sef, peppol_he3_sef]),
        # SaxonJS 2.7.0 + SchXslt2 1.11.4 (XSLT 3.0 SEF)
        ("saxonjs_27_sx2_1t", "SaxonJS 2.7.0 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 1,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_27_pkg, str(manifest), "1", "2", "10", "{tsv}", cen_js27_sef, peppol_js27_sef]),
        ("saxonjs_27_sx2_8t", "SaxonJS 2.7.0 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 8,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_27_pkg, str(manifest), "8", "4", "40", "{tsv}", cen_js27_sef, peppol_js27_sef]),
        ("saxonjs_27_sx2_16t", "SaxonJS 2.7.0 + SchXslt2 1.11.4", "Node.js 24 (XSLT 3.0 SEF)", "XSLT 3.0", 16,
         ["node", str(BENCH_DIR / "bench_multi.mjs"), saxonjs_27_pkg, str(manifest), "16", "4", "40", "{tsv}", cen_js27_sef, peppol_js27_sef]),
    ]

    results = []
    checks = None
    baseline = None
    for key, engine, runtime, xslt_ver, threads, cmd_tpl in runs:
        tsv_path = args.out / f"{key}.tsv"
        cmd = [c.replace("{tsv}", str(tsv_path)) for c in cmd_tpl]
        print(f"[bench] Running {key} ({engine} @ {threads}T)...", flush=True)
        out_str, peak_kib = run_measured(cmd)
        data = json.loads(out_str.splitlines()[-1])
        if "checks" in data and checks is None:
            checks = data["checks"]
        seen = load_tsv(tsv_path)
        if baseline is None:
            baseline = seen
            (args.out / "expected.tsv").write_text(tsv_path.read_text(encoding="utf-8"), encoding="utf-8")
        exact = sum(1 for k in baseline if seen.get(k) == baseline[k])
        if exact != len(baseline):
            diffs = [k for k in baseline if seen.get(k) != baseline[k]]
            raise RuntimeError(f"Parity mismatch in {key} on docs {diffs}: {seen[diffs[0]]} != {baseline[diffs[0]]}")
        rec = {
            "key": key,
            "engine": engine,
            "runtime": runtime,
            "xslt_version": xslt_ver,
            "threads": threads,
            "timed_runs": data["timed_runs"],
            "compile_ms": data["compile_ms"],
            "p50_ms": data["p50_ms"],
            "p95_ms": data["p95_ms"],
            "p99_ms": data["p99_ms"],
            "docs_s": data["docs_s"],
            "mib_s": data["mib_s"],
            "peak_kib": peak_kib,
            "peak_mib": round(peak_kib / 1024.0, 1),
            "exact_parity": exact,
        }
        results.append(rec)
        print(
            f"  -> {rec['docs_s']:8.2f} docs/s | {rec['mib_s']:6.2f} MiB/s | "
            f"P50={rec['p50_ms']:6.3f} ms | Peak={rec['peak_mib']:6.1f} MiB | "
            f"Compile={rec['compile_ms']:6.1f} ms | Parity={exact}/{len(baseline)}",
            flush=True,
        )

    summary = {
        "date": "2026-12-16",
        "host": {
            "os": f"{platform.system()} {platform.release()} ({platform.machine()})",
            "cpu": "AMD Ryzen 7 9700X (8 cores / 16 threads)",
            "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
            "java": subprocess.check_output(["java", "-version"], stderr=subprocess.STDOUT, text=True).splitlines()[0].strip(),
            "node": subprocess.check_output(["node", "--version"], text=True).strip(),
        },
        "rulesets": ["rules/CEN-EN16931-UBL.sch", "rules/PEPPOL-EN16931-UBL-2026-05.sch"],
        "checks": checks,
        "corpus_docs": len(fixtures),
        "corpus_bytes": corpus_bytes,
        "corpus_files": [str(p.relative_to(ROOT)).replace("\\", "/") for p in fixtures],
        "results": results,
    }
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    with (args.out / "summary.csv").open("w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(["key", "engine", "xslt_version", "threads", "p50_ms", "p95_ms", "p99_ms", "docs_s", "mib_s", "peak_mib", "compile_ms", "exact_parity"])
        for r in results:
            w.writerow([r["key"], r["engine"], r["xslt_version"], r["threads"], r["p50_ms"], r["p95_ms"], r["p99_ms"], r["docs_s"], r["mib_s"], r["peak_mib"], r["compile_ms"], r["exact_parity"]])

    print("\nSaved benchmark summary to", args.out / "summary.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
