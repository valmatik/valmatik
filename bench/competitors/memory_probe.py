"""Compare the v110 launcher and the Linux process high-water mark."""
import json
import os
import tempfile
from pathlib import Path

from bench_v110 import ARCHIVE, ROOT, RULES, THREADS, run_measured

binary = str(ROOT / "target/release/examples/bench_v110")
os.environ["BENCH_MEMORY_PROBE"] = "1"
with tempfile.TemporaryDirectory() as tmp:
    manifest = Path(tmp) / "corpus.txt"
    paths = json.loads((ARCHIVE / "summary.json").read_text())["corpus_files"]
    manifest.write_text("".join(f"{ROOT / p}\n" for p in paths))
    # Change only the parent footprint. Touch every page before spawning.
    for size in (0, 64):
        ballast = b"x" * (size * 1024 * 1024)
        for threads in (0, *THREADS):
            args = ([str(manifest), str(threads), "10", "50", str(Path(tmp) / "out.tsv"), *RULES]
                    if threads else ["--memory-control"])
            result, peak = run_measured([binary, *args])
            hwm = result["vmhwm_kib"]
            if min(peak, hwm) <= 0:
                raise ValueError("Invalid peak")
            print(f"parent_extra_mib={size} threads={threads} wait4_kib={peak} vmhwm_kib={hwm}")
