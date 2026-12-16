# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Offline regression tests for both benchmark evidence formats."""

import hashlib
import json
import shutil
import tempfile
import unittest
from pathlib import Path

import bench_v110 as bench


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.out = Path(temp.name) / "evidence"
        shutil.copytree(bench.ARCHIVE, self.out)

    def test_archive(self):
        bench.verify_saved(self.out)

    def test_csv_drift(self):
        path = self.out / "summary.csv"
        path.write_text(path.read_text().replace("861.74", "862.74"), encoding="utf8")
        with self.assertRaisesRegex(ValueError, "CSV"):
            bench.verify_saved(self.out)

    def test_rates_must_agree_even_if_both_summaries_were_edited(self):
        for name in ("summary.csv", "summary.json"):
            path = self.out / name
            path.write_text(path.read_text().replace("861.74", "862.74"), encoding="utf8")
        with self.assertRaisesRegex(ValueError, "bandwidth"):
            bench.verify_saved(self.out)

    def test_duplicate_tsv_index(self):
        path = self.out / "valmatik_1t.tsv"
        with path.open("a") as f:
            f.write("0\tPASS\t\t\t\n")
        with self.assertRaisesRegex(ValueError, "duplicate"):
            bench.verify_saved(self.out)

    def test_missing_configuration(self):
        path = self.out / "summary.json"
        meta = json.loads(path.read_text())
        meta["results"].pop()
        path.write_text(json.dumps(meta))
        with self.assertRaisesRegex(ValueError, "Missing"):
            bench.verify_saved(self.out)

    def test_trial_duration_rate_and_startup(self):
        sample = dict(docs=22, timed_runs=440, warmup_s=3, warmup_runs=220,
                      wall_s=5, engine_sef_load_ms=60, peak_kib=10240, docs_s=88,
                      mib_s=round(4 * 229684 / 1048576, 3), p50_ms=1, p95_ms=2, p99_ms=3)
        bench.check_metrics(sample, "saxonjs_27_sx2_1t", 22, 229684)
        for change in (dict(warmup_s=2.9), dict(wall_s=4.9), dict(wall_s=6),
                       dict(p50_ms=4), dict(compile_ms=2), dict(timed_runs=441)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                bench.check_metrics(sample | change, "saxonjs_27_sx2_1t", 22, 229684)

    def test_median_and_inclusive_iqr(self):
        samples = [dict(docs_s=rate, peak_kib=1024, p50_ms=1, p95_ms=2, p99_ms=3,
                        mib_s=1, compile_ms=2) for rate in (97, 101, 99)]
        result = bench.aggregate(samples)
        self.assertEqual((result["docs_s"], result["docs_s_iqr"]), (99, 2))
        self.assertIsNone(result["engine_sef_load_ms"])

    def test_provenance(self):
        meta = dict(commit="a" * 40, sha256={r: "1" * 64 for r in bench.RULES})
        with self.assertRaises(FileNotFoundError):
            bench.verify_provenance(self.out, meta)
        (self.out / "commit.txt").write_text(meta["commit"])
        tools = self.out / "prepared.json"
        tools.write_text(json.dumps({Path(r).name: d for r, d in meta["sha256"].items()}))
        meta["prepared_sha256"] = hashlib.sha256(tools.read_bytes()).hexdigest()
        bench.verify_provenance(self.out, meta)
        with self.assertRaisesRegex(ValueError, "Commit"):
            bench.verify_provenance(self.out, meta | {"commit": "b" * 40})
        tools.write_text("{}")
        with self.assertRaisesRegex(ValueError, "Tool manifest"):
            bench.verify_provenance(self.out, meta)

    def test_archives_are_read_only(self):
        with self.assertRaisesRegex(ValueError, "read-only"):
            bench.prepare(self.out, bench.ARCHIVE)


if __name__ == "__main__":
    unittest.main()
