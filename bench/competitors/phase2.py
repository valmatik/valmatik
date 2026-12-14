# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Run after replay.sh from its directory, or pass --verify to audit saved evidence."""
import argparse, csv, os, subprocess, sys
from pathlib import Path
parser = argparse.ArgumentParser()
parser.add_argument('--verify',action='store_true')
parser.add_argument('--out', type=Path, default=Path('phase2-run'))
parser.add_argument('--old', default='../valmatik-v5.0.0/target/release/examples/lab')
parser.add_argument('--new', default='../valmatik-v5.1.0/target/release/examples/lab')
parser.add_argument('--cpu', default=os.environ.get('CPU','1'))
args=parser.parse_args()
out=args.out
keys=['js','v500','he','v510']
def records(file):
    result={}
    for i,row in enumerate(file.read_text().splitlines()):
        name,status,errors,warnings=row.split('\t')
        index=i if file.name=='expected.tsv' else int(Path(name).stem)
        assert index not in result
        result[index]=(status,*[frozenset(a.strip() for a in b.split('|') if a.strip()) for b in [errors,warnings]])
    assert set(result)==set(range(100))
    return result

if not args.verify:
    out.mkdir(parents=True,exist_ok=False)
    layers=['../valmatik-v5.1.0/rules/'+s+'-EN16931-UBL.sch' for s in ['CEN','PEPPOL']]
    for filename in layers:
        for other in ('4.1.0','5.0.0'):
            assert Path(filename).read_bytes()==Path(filename.replace('5.1.0',other)).read_bytes()
    (out/'expected.tsv').write_bytes(Path('expected.tsv').read_bytes())
    for k,exe in [('v500',args.old),('v510',args.new)]:
        (out/(k+'.tsv')).write_bytes(subprocess.check_output([exe,'audit','bench.tar',*layers]))
    commands=[['node','bench.js','10'],[args.old,'bench','bench.tar',*layers],
              ['java','-cp','../saxon/*','Bench.java','10'],[args.new,'bench','bench.tar',*layers]]
    for key,cmd in zip(keys,commands):
        print('Running',key,flush=True)
        with (out/(key+'.log')).open('wb') as log:
            child=subprocess.Popen(['taskset','-c',args.cpu,*cmd],stdout=log)
            pid,status,usage=os.wait4(child.pid,0)
            child.returncode=os.waitstatus_to_exitcode(status)
            if child.returncode:
                sys.exit(child.returncode)
        (out/(key+'.rss')).write_text(str(usage.ru_maxrss)+'\n')
        if key in ('he','js'):
            (out/(key+'.tsv')).write_bytes(Path(key+'.tsv').read_bytes())
        print(key,(out/(key+'.log')).read_text().strip(),usage.ru_maxrss,flush=True)
expected=records(out/'expected.tsv')
assert sum(r[0]=='PASS' for r in expected.values())==50
assert sum(len(r[1]) for r in expected.values())==147
w=csv.writer(sys.stdout)
w.writerow('engine p50_ms p95_ms p99_ms docs_s MiB_s peak_KiB exact'.split())
for k in keys:
    row=(out/(k+'.log')).read_text().strip().split(',')
    assert row[0]=='1276'
    if k in ('he','js'):
        assert row[5]=='2000'
    seen=records(out/(k+'.tsv'))
    exact=sum(expected[idx]==seen[idx] for idx in expected)
    w.writerow([k,*[int(x)/1e6 for x in row[1:4]],row[4],round(674676/100/1048576*float(row[4]),3),int((out/(k+'.rss')).read_text()),exact])
    assert exact==100
