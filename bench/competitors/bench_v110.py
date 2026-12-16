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

Run `--verify` to audit saved CSV/JSON/TSV results offline.
"""

from __future__ import annotations

import argparse
import csv
import ctypes
import hashlib
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import zipfile
from datetime import datetime, timezone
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


ARCHIVE = BENCH_DIR / "data" / "v110"
WORK = ROOT / "target" / "v110-work"
RULES = ["rules/CEN-EN16931-UBL.sch", "rules/PEPPOL-EN16931-UBL-2026-05.sch"]
JARS = ("saxon.jar", "resolver.jar", "resolver-data.jar")
JS = {"he3": ("saxonjs-he", "xslt3-he"), "js27": ("saxon-js", "xslt3")}
THREADS = (1, 8, 16)


def prepare(cache: Path, work: Path) -> None:
    """Stage locked dependencies outside the source tree and compile both public rule sets."""
    sys.path.insert(0, str(ROOT / "tools"))
    from transpiler_parity import ensure_tools, run_saxon

    require(not work.is_relative_to(BENCH_DIR / "data"), "Archived evidence is read-only")
    if work.exists() and any(work.iterdir()):
        marker = work / "package.json"
        require(marker.is_file() and marker.read_bytes() == (BENCH_DIR / "v110-tools/package.json").read_bytes(),
                "Use a dedicated, empty --js-work directory")
    ensure_tools(cache)
    work.mkdir(parents=True, exist_ok=True)
    for name in ("package.json", "package-lock.json"):
        shutil.copyfile(BENCH_DIR / "v110-tools" / name, work / name)
    npm = shutil.which("npm.cmd" if os.name == "nt" else "npm")
    if not npm:
        raise SystemExit("npm is required for --prepare")
    subprocess.run([npm, "ci", "--ignore-scripts", "--no-fund", "--no-audit"], cwd=work, check=True)
    # Re-extract from the checked archives. Ignore pre-existing extracted cache entries.
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        sheets = Path(tmp)
        with zipfile.ZipFile(cache / "schxslt.zip") as zf:
            zf.extractall(sheets)
        with zipfile.ZipFile(cache / "schxslt2.jar") as zf:
            zf.extract("content/transpile.xsl", sheets)
        for tag, rule in zip(("CEN", "PEPPOL"), RULES):
            run_saxon(cache, ROOT / rule, sheets / "schxslt-1.10.1/2.0/compile-for-svrl.xsl",
                      work / f"{tag}.sx1.xsl")
            xsl = work / f"{tag}.sx2.xsl"
            run_saxon(cache, ROOT / rule, sheets / "content/transpile.xsl", xsl)
            for suffix, (_, compiler) in JS.items():
                sef = work / f"{tag}.sx2.{suffix}.sef.json"
                subprocess.run(["node", str(work / "node_modules" / compiler / "xslt3.js"),
                                f"-xsl:{xsl}", f"-export:{sef}", "-nogo"], cwd=work, check=True)
    (work / "prepared.json").write_text(json.dumps(prepared_digests(cache, work), indent=2) + "\n",
                                        encoding="utf8")
    print("Prepared benchmark tools in", work)


def prepared_digests(cache, work):
    files = [ROOT / name for name in RULES]
    files.extend(cache / jar for jar in JARS)
    files.extend(BENCH_DIR / "v110-tools" / name for name in ("package.json", "package-lock.json"))
    for tag in ("CEN", "PEPPOL"):
        files.extend(work / f"{tag}.{suffix}" for suffix in
                     ("sx1.xsl", "sx2.xsl", "sx2.he3.sef.json", "sx2.js27.sef.json"))
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in files}



def run_measured(cmd: list[str]) -> tuple[dict, int]:
    """Measure the whole child process, including startup, parity and warmup."""
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        with subprocess.Popen(cmd, cwd=ROOT, stdout=stdout, stderr=stderr) as proc:
            if os.name == "nt":
                proc.wait()
                pmc = PROCESS_MEMORY_COUNTERS()
                pmc.cb = ctypes.sizeof(pmc)
                get_info = ctypes.WinDLL("psapi", use_last_error=True).GetProcessMemoryInfo
                get_info.argtypes = (ctypes.c_void_p, ctypes.POINTER(PROCESS_MEMORY_COUNTERS), ctypes.c_uint32)
                get_info.restype = ctypes.c_int
                if not get_info(int(proc._handle), ctypes.byref(pmc), pmc.cb):
                    raise ctypes.WinError(ctypes.get_last_error())
                peak = pmc.PeakWorkingSetSize // 1024
            else:
                _, status, usage = os.wait4(proc.pid, 0)
                proc.returncode = os.waitstatus_to_exitcode(status)
                peak = usage.ru_maxrss // 1024 if sys.platform == "darwin" else usage.ru_maxrss
            if proc.returncode:
                stderr.seek(0)
                raise RuntimeError(f"{cmd[0]} exited {proc.returncode}: " + stderr.read().decode("utf8", "replace")[-1800:])
        stdout.seek(0)
        return json.loads(stdout.read().splitlines()[-1]), int(peak)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def load_tsv(path):
    rows = {}
    for line in path.read_text(encoding="utf8").splitlines():
        parts = line.split("\t")
        require(len(parts) == 5, f"Malformed row in {path}")
        idx = int(parts[0])
        require(idx == len(rows), f"Missing, duplicate or reordered index {idx} in {path}")
        ids = tuple(frozenset(x.strip() for x in col.split("|") if x.strip()) for col in parts[2:])
        require(parts[1] == ("FAIL" if ids[0] else "PASS"), f"Inconsistent verdict in {path}:{idx}")
        rows[idx] = ids
    return rows


def host_info():
    cpu = platform.processor() or platform.machine()
    if os.name == "nt":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as key:
            cpu = winreg.QueryValueEx(key, "ProcessorNameString")[0].strip()
    elif Path("/proc/cpuinfo").exists():
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.partition(":")[2].strip()
                break
    elif sys.platform == "darwin":
        cpu = subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip()

    def version(*cmd):
        return subprocess.check_output(cmd, text=True, stderr=subprocess.STDOUT).splitlines()[0].strip()

    return dict(os=platform.platform(), cpu=cpu, logical_cpus=os.cpu_count(),
                rust=version("rustc", "--version"), java=version("java", "-version"),
                node=version("node", "--version"))


def engines(work, cache, host):
    manifest = str(work / "manifest_22.txt")
    rust = ROOT / "target/release/examples" / ("bench_v110.exe" if os.name == "nt" else "bench_v110")
    cp = os.pathsep.join(str(cache / j) for j in JARS)
    subprocess.run(["cargo", "build", "--locked", "--release", "--example", "bench_v110"], cwd=ROOT, check=True)
    subprocess.run(["javac", "-cp", cp, "-d", str(work), str(BENCH_DIR / "BenchMulti.java")], check=True)
    java = ["java", "-Duser.language=en", "-Duser.country=US", "-cp", str(work) + os.pathsep + cp, "BenchMulti"]
    for cmd in ([str(rust)], java, ["node", str(BENCH_DIR / "bench_multi.mjs")]):
        raw = subprocess.check_output([*cmd, "--ranks", "1", "22", "44"], text=True)
        require([json.loads(line) for line in raw.splitlines()] ==
                [[0, 0, 0], [10, 20, 21], [21, 41, 43]], f"Nearest-rank mismatch for {cmd[0]}")
    print("Nearest-rank vectors passed for Rust, Java and Node")
    for n in THREADS:
        yield ("valmatik", n, "ValMatik 1.1.0", host["rust"], "Native",
               [str(rust), manifest, str(n), "10", "50", "{tsv}", *RULES])
        for tag, release, xslt in [("sx2", "SchXslt2 1.11.4", "3.0"), ("sx1", "SchXslt 1.10.1", "2.0")]:
            sheets = [str(work / f"{name}.{tag}.xsl") for name in ("CEN", "PEPPOL")]
            yield (f"saxon_he_{tag}", n, "Saxon-HE 13.1 + " + release, host["java"], "XSLT " + xslt,
                   [*java, manifest, str(n), "5", "10", "xslt" + xslt.replace(".", ""), "{tsv}", *sheets])
        for suffix, (pkg, _) in JS.items():
            sheets = [str(work / f"{name}.sx2.{suffix}.sef.json") for name in ("CEN", "PEPPOL")]
            version = json.loads((work / "node_modules" / pkg / "package.json").read_text("utf8"))["version"]
            require(version == ("3.0.0-beta2" if suffix == "he3" else "2.7.0"), f"Unexpected {pkg} version")
            engine = "SaxonJS-HE" if suffix == "he3" else "SaxonJS"
            key = "saxonjs_he3_sx2" if suffix == "he3" else "saxonjs_27_sx2"
            yield (key, n, f"{engine} {version} + SchXslt2 1.11.4", host["node"], "XSLT 3.0",
                   ["node", str(BENCH_DIR / "bench_multi.mjs"), str(work / "node_modules" / pkg),
                    manifest, str(n), "1", "1", "{tsv}", *sheets])


LEGACY_FIELDS = "key engine xslt_version threads p50_ms p95_ms p99_ms docs_s mib_s peak_mib compile_ms exact_parity".split()
FIELDS = LEGACY_FIELDS + ["engine_sef_load_ms", "docs_s_iqr", "trial_count"]


def aggregate(samples):
    def median(field):
        return statistics.median(r[field] for r in samples)
    q1, _, q3 = statistics.quantiles([r["docs_s"] for r in samples], method="inclusive")
    result = {k: median(k) for k in ("p50_ms", "p95_ms", "p99_ms", "docs_s", "mib_s", "peak_kib")}
    result.update(peak_mib=round(result["peak_kib"] / 1024, 1), docs_s_iqr=round(q3 - q1, 4),
                  trial_count=len(samples))
    for k in ("compile_ms", "engine_sef_load_ms"):
        result[k] = median(k) if k in samples[0] else None
    return result


def verify_provenance(out, meta):
    commit = (out / "commit.txt").read_text().strip()
    require(len(commit) == 40 and all(c in "0123456789abcdef" for c in commit)
            and meta["commit"] == commit, "Commit mismatch")
    tools = (out / "prepared.json").read_bytes()
    require(hashlib.sha256(tools).hexdigest() == meta["prepared_sha256"], "Tool manifest mismatch")
    for rule in RULES:
        require(json.loads(tools)[Path(rule).name] == meta["sha256"][rule], "Rule digest mismatch")


def measure(work, cache, out, trials):
    require(trials >= 3 and trials % 2 == 1, "Use an odd number of trials >= 3")
    manifest = work / "prepared.json"
    require(manifest.is_file(), "Run --prepare first")
    require(json.loads(manifest.read_text("utf8")) == prepared_digests(cache, work),
            "Rules or prepared tools changed. Run --prepare again")
    require(not out.is_relative_to(BENCH_DIR / "data"), "Archived evidence is read-only")
    require(not out.exists() or not any(out.iterdir()), "Choose a new or empty --out directory")
    out.mkdir(parents=True, exist_ok=True)
    archive = json.loads((ARCHIVE / "summary.json").read_text("utf8"))
    files = archive["corpus_files"]
    paths = [ROOT / f for f in files]
    (work / "manifest_22.txt").write_text("".join(str(p) + "\n" for p in paths), encoding="utf8")
    shutil.copyfile(ARCHIVE / "expected.tsv", out / "expected.tsv")
    baseline = load_tsv(out / "expected.tsv")
    host = host_info()
    cases = list(engines(work, cache, host))
    rows = {}
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    (out / "commit.txt").write_text(commit + "\n", encoding="ascii")
    shutil.copyfile(manifest, out / "prepared.json")
    meta = dict(format_version=3, commit=commit, prepared_sha256=hashlib.sha256(manifest.read_bytes()).hexdigest(),
                percentile_method="nearest-rank", date=datetime.now(timezone.utc).date().isoformat(), host=host,
                rulesets=RULES, checks=1141, corpus_docs=len(files), corpus_files=files,
                corpus_bytes=sum(p.stat().st_size for p in paths), trials=trials,
                sha256={f: hashlib.sha256((ROOT / f).read_bytes()).hexdigest() for f in files + RULES})
    for i in range(trials):
        # Rotate the first engine and the first thread count on successive rounds.
        offset = (i * 6) % len(cases)
        for kind, threads, engine, runtime, xslt, command in cases[offset:] + cases[:offset]:
            key = f"{kind}_{threads}t"
            row = rows.setdefault(key, dict(key=key, threads=threads, engine=engine, runtime=runtime,
                                            xslt_version=xslt, exact_parity=len(baseline), samples=[]))
            tsv = out / f"{key}.{i + 1}.tsv"
            sample, peak = run_measured([str(tsv) if arg == "{tsv}" else arg for arg in command])
            require(load_tsv(tsv) == baseline, f"Parity mismatch in {tsv}")
            sample.update(peak_kib=peak)
            check_metrics(sample, key, len(files), meta["corpus_bytes"])
            row["samples"].append(sample)
            tsv.with_suffix(".json").write_text(json.dumps(sample, indent=2) + "\n", encoding="utf8")
            print(f"[{i + 1}/{trials}] {key} {sample['docs_s']} docs/s, {peak / 1024:.1f} MiB, {len(baseline)} matched", flush=True)
    for row in rows.values():
        row.update(aggregate(row["samples"]))
    meta["results"] = list(rows.values())
    (out / "summary.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf8")
    with (out / "summary.csv").open("w", newline="", encoding="utf8") as f:
        writer = csv.DictWriter(f, fieldnames=FIELDS, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(rows.values())


def check_metrics(sample, key, docs, size, legacy=False):
    for field in ("docs_s", "mib_s", "peak_kib", "timed_runs", "p50_ms", "p95_ms", "p99_ms"):
        x = sample[field]
        require(type(x) in (int, float) and math.isfinite(x) and x > 0, f"{key}: invalid {field}")
    require(sample["p50_ms"] <= sample["p95_ms"] <= sample["p99_ms"], f"{key}: percentile order")
    count = sample["timed_runs"]
    require(type(count) is int and count % docs == 0, f"{key}: fractional corpus pass")
    # Historical rows stored rounded rates but no elapsed time.
    factor = size / docs / 1048576
    require(abs(sample["mib_s"] - sample["docs_s"] * factor) <= 0.000501 + 0.005 * factor,
            f"{key}: bandwidth mismatch")
    if legacy:
        require(sample["peak_mib"] == round(sample["peak_kib"] / 1024, 1), f"{key}: peak memory")
    else:
        require(sample["docs"] == docs and sample["warmup_runs"] >= docs and
                sample["warmup_runs"] % docs == 0, f"{key}: invalid document count")
        require(3 <= sample["warmup_s"] < math.inf and 5 <= sample["wall_s"] < math.inf,
                f"{key}: insufficient duration")
        rate = count / sample["wall_s"]
        require(abs(rate - sample["docs_s"]) <= 0.00501 and
                abs(rate * factor - sample["mib_s"]) <= 0.000501, f"{key}: throughput mismatch")
        is_js = key.startswith("saxonjs_")
        require(("engine_sef_load_ms" in sample) == is_js and ("compile_ms" in sample) != is_js,
                f"{key}: unexpected startup metric")
        if key.startswith("saxon_he_"):
            require(sample.get("mode") == ("xslt30" if "_sx2_" in key else "xslt20"),
                    f"{key}: Java transform mode mismatch")
        if key.startswith("valmatik_"):
            require(sample["checks"] == 1141, f"{key}: unexpected rule count")
    startup = sample.get("engine_sef_load_ms", sample.get("compile_ms"))
    require(startup is not None and 0 < startup < math.inf, f"{key}: invalid startup time")


def verify_saved(out):
    meta = json.loads((out / "summary.json").read_text("utf8"))
    legacy = "format_version" not in meta
    require(legacy or meta["format_version"] in (2, 3), "Unknown evidence format")
    docs, size = meta["corpus_docs"], meta["corpus_bytes"]
    require(docs == 22 and meta["rulesets"] == RULES and meta["checks"] == 1141, "Workload mismatch")
    files = meta["corpus_files"]
    actual = sorted([*ROOT.glob("fixtures/official/*.xml"), *ROOT.glob("fixtures/torture/*.xml"),
                     *ROOT.glob("corpus/synthetic/syn_peppol_*.xml")],
                    key=lambda p: p.relative_to(ROOT).as_posix().lower())
    require(files == [p.relative_to(ROOT).as_posix() for p in actual] and len(files) == docs,
            "Unexpected fixture set or order")
    if legacy:
        require(size == 229684, "Archived corpus size changed")
    else:
        require(size == sum(p.stat().st_size for p in actual), "Corpus bytes changed")
        require(meta["sha256"] == {f: hashlib.sha256((ROOT / f).read_bytes()).hexdigest()
                                   for f in files + RULES}, "Input digest mismatch")
        require(meta["trials"] >= 3 and meta["trials"] % 2 == 1, "Invalid number of trials")
        if meta["format_version"] == 3:
            require(meta["percentile_method"] == "nearest-rank", "Unexpected percentile method")
            verify_provenance(out, meta)
    recorded = (out / "expected.tsv").read_text(encoding="utf8")
    require(hashlib.sha256(recorded.encode()).hexdigest() ==
            "2123f2c8848d4e7070ad3229357c0c514395109ec141af61d5114d7b938b82d4",
            "Golden verdicts changed")
    baseline = load_tsv(out / "expected.tsv")
    require(len(baseline) == docs and baseline == load_tsv(ARCHIVE / "expected.tsv"), "Baseline mismatch")
    keys = {f"{name}_{n}t" for n in THREADS for name in
            ("valmatik", "saxon_he_sx2", "saxon_he_sx1", "saxonjs_he3_sx2", "saxonjs_27_sx2")}
    results = meta["results"]
    require(len(results) == len(keys) and {r["key"] for r in results} == keys, "Missing or duplicate runs")
    fields = LEGACY_FIELDS if legacy else FIELDS
    with (out / "summary.csv").open(newline="", encoding="utf8") as f:
        rows = list(csv.reader(f))
    require(rows == [fields] + [["" if r[k] is None else str(r[k]) for k in fields] for r in results],
            "CSV and JSON disagree")
    for row in results:
        key = row["key"]
        require(key.endswith(f"_{row['threads']}t") and row["exact_parity"] == docs, f"{key}: metadata")
        if legacy:
            require(load_tsv(out / f"{key}.tsv") == baseline, f"{key}: parity")
            check_metrics(row, key, docs, size, legacy=True)
            continue
        name = key.rsplit("_", 1)[0]
        expected = {
            "valmatik": ("ValMatik 1.1.0", "Native"),
            "saxon_he_sx1": ("Saxon-HE 13.1 + SchXslt 1.10.1", "XSLT 2.0"),
            "saxon_he_sx2": ("Saxon-HE 13.1 + SchXslt2 1.11.4", "XSLT 3.0"),
            "saxonjs_he3_sx2": ("SaxonJS-HE 3.0.0-beta2 + SchXslt2 1.11.4", "XSLT 3.0"),
            "saxonjs_27_sx2": ("SaxonJS 2.7.0 + SchXslt2 1.11.4", "XSLT 3.0")
        }
        require((row["engine"], row["xslt_version"]) == expected[name], f"{key}: wrong engine label")
        samples = row["samples"]
        require(len(samples) == meta["trials"], f"{key}: trial count")
        for i, sample in enumerate(samples, 1):
            name = f"{key}.{i}"
            require(sample == json.loads((out / f"{name}.json").read_text("utf8")), f"{name}: raw data")
            require(load_tsv(out / f"{name}.tsv") == baseline, f"{name}: parity")
            require(sample["threads"] == row["threads"], f"{name}: threads")
            check_metrics(sample, key, docs, size)
        for field, value in aggregate(samples).items():
            require(row[field] == value, f"{key}: wrong aggregate {field}")
    print(f"Verified {len(results)} configurations x {meta.get('trials', 1)} trials, "
          f"{docs}/{docs} fatal/warning/info ID parity, 1141 checks.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--verify", action="store_true", help="Verify evidence offline (defaults to data/v110)")
    mode.add_argument("--prepare", action="store_true", help="Install pinned tools and compile XSLT and SEF only")
    parser.add_argument("--out", type=Path, help="Evidence directory (new runs default to a fresh directory in target)")
    parser.add_argument("--cache", type=Path, default=Path(tempfile.gettempdir()) / "valmatik-transpiler-cache")
    parser.add_argument("--js-work", type=Path, default=WORK, help="Dedicated tool directory for preparation and runs")
    parser.add_argument("--trials", type=int, default=3, help="Odd number of complete rounds, minimum 3")
    args = parser.parse_args()
    work, cache = args.js_work.resolve(), args.cache.resolve()
    if args.verify:
        verify_saved((args.out or ARCHIVE).resolve())
    elif args.prepare:
        prepare(cache, work)
    else:
        out = (args.out or ROOT / "target" / datetime.now(timezone.utc).strftime("v110-%Y%m%dT%H%M%SZ")).resolve()
        print(f"Results: {out}", flush=True)
        measure(work, cache, out, args.trials)
        verify_saved(out)


if __name__ == "__main__":
    main()
