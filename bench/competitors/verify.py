# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Audit per-document decisions and distinct diagnostic IDs, then show the measured percentiles."""
from pathlib import Path
from statistics import median
import sys, csv
data = Path(sys.argv[1]) if len(sys.argv) > 1 else Path('data')
def load(engine):
    vals = {}
    for ix, line in enumerate((data / (engine+'.tsv')).read_text().splitlines()):
        key, status, err, warn = line.split('\t')
        if engine in ('rust','v5'):
            ix = int(Path(key).stem)
        elif engine in ('he', 'js'):
            ix = int(key)
        assert ix not in vals
        sets = tuple(frozenset(x.strip() for x in s.split('|') if x.strip()) for s in (err, warn))
        vals[ix] = (status, *sets)
    assert set(vals) == set(range(100))
    return vals
expected = load('expected')
assert sum(x[0]=='PASS' for x in expected.values())==50
print('Expected error IDs summed per document',sum(len(x[1]) for x in expected.values()))
for key in ['rust','js','he']:
    observations = load(key)
    diff = [idx for idx, obs in observations.items() if obs != expected[idx]]
    print(key, 'mismatches', len(diff),diff[:5])
    assert not diff
print('Engine,P50_ms,P95_ms,P99_ms,docs_per_second')
for key in ['rust','js','he']:
    samples=[]
    for n in (1,):
        raw = (data / f'{key}{n}.log').read_text().strip().splitlines()[-1].split(',')
        assert int(raw[0]) == 1276
        if key != 'rust':
            assert int(raw[5])==2000
        samples.append([int(x) / 1e6 for x in raw[1:4]] + [float(raw[4])])
    print(key, *[f'{median(col):.4f}' for col in zip(*samples)], sep=',')
if (data/'v5.tsv').exists():
    assert load('v5')==expected
    for key in ['v41','v5']:
        samples=[]
        for n in (1,2,3):
            raw=(data/f'{key}{n}.log').read_text().strip().split(',')
            assert raw[0]=='1276'
            samples.append([int(x)/1e6 for x in raw[1:4]]+[float(raw[4]),int(raw[6])])
        print(key,*[f'{median(col):.4f}' for col in zip(*samples)],sep=',')
