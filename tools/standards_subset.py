# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Fixed, narrow W3C conformance probes. Run from workspace root.
python3 tools/standards_subset.py target/release/valmatik /path/to/zips
"""
import collections, csv, hashlib, json, posixpath, subprocess, sys, tempfile, zipfile
from pathlib import Path
import xml.etree.ElementTree as ET
from xml.sax.saxutils import quoteattr

exe=Path(sys.argv[1]).resolve()
root=Path(sys.argv[2])
dest=Path('docs/lab/phase2')
dest.mkdir(exist_ok=True,parents=True)
matrix=collections.defaultdict(collections.Counter)
def check(doc,flag,file):
    try:
        r=subprocess.run([exe,'validate','--xpath20-strict',flag,file,doc],capture_output=True,timeout=5)
        if r.returncode:
            return 'unresolved',r.stderr.decode(errors='replace')[:150]
        j=json.loads(r.stdout)
        if 'error' in j:return 'unresolved',j['error'][:150]
        errors=j['errors']['fatal']
        if flag=='--sch' and any(x['id']!='T' for x in errors):return 'unresolved',str([x['id'] for x in errors])
        return ('valid' if j['isValid'] else 'invalid'),''
    except (subprocess.TimeoutExpired,ValueError,KeyError) as e:
        return 'unresolved',str(e)[:150]
def record(group,name,want,got,why=''):
    result=got if got in ('skipped','unresolved') else 'pass' if want==got else 'fail'
    matrix[group][result]+=1
    w.writerow([group,name,want,got,result,why.replace(str(d),'TEMP').replace('\n',' ')])
def versioned(z,revision):
    assert z.comment.decode()==revision,z.comment
    return z.namelist()[0].split('/')[0]
with tempfile.TemporaryDirectory() as folder,(dest/'standards.csv').open('w',newline='') as fh:
    d=Path(folder)
    w=csv.writer(fh)
    w.writerow(['group','case','expected','actual','outcome','note'])
    doc=d/'input.xml';doc.write_text('<root/>')
    schematron=d/'check.sch'
    with zipfile.ZipFile(root/'qt3tests.zip') as z:
        base=versioned(z,'201a6e466940cdfc727f4babfedcde5332b9f578')
        for name in ['contains','starts-with','ends-with','matches','empty','exists','boolean','not','deep-equal']:
            xml=ET.fromstring(z.read(f'{base}/fn/{name}.xml'))
            group='QT3 fn:'+name
            for t in xml.findall('{*}test-case'):
                test=t.find('{*}test');result=t.find('{*}result');case=t.get('name')
                if test is None or not test.text or result is None or len(result)!=1 or t.find('{*}environment') is not None or t.find('{*}dependency') is not None or test.get('file') or '$' in test.text or result[0].tag.split('}')[-1] not in ('assert-true','assert-false'):
                    record(group,case,'','skipped','Outside direct boolean subset')
                    continue
                want='valid' if result[0].tag.endswith('assert-true') else 'invalid'
                exp=quoteattr(test.text)
                schematron.write_text(f'<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt2"><ns prefix="fn" uri="http://www.w3.org/2005/xpath-functions"/><ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/><pattern><rule context="root"><assert id="T" flag="fatal" test={exp}>predicate</assert></rule></pattern></schema>')
                record(group,case,want,*check(doc,'--sch',schematron))
    with zipfile.ZipFile(root/'xsdtests.zip') as z:
        base=versioned(z,'7bc3365c652a322f3d762021b3879eb92dae7e30')
        def href(el):
            return posixpath.normpath(f"{base}/msMeta/"+el.get('{http://www.w3.org/1999/xlink}href'))
        def expect(el):
            if el is None or el.get('version','1.0') not in ('1.0','1.0 1.1'):return None
            status=el.find('{*}current')
            if status is None or status.get('status')!='accepted':return None
            states=[v.get('validity') for v in el.findall('{*}expected') if v.get('version','1.0') in ('1.0','1.0 1.1')]
            return states[0] if len(states)==1 else None
        for name in ['DataTypes','Regex']:
            xml=ET.fromstring(z.read(f'{base}/msMeta/{name}_w3c.xml'))
            group='XSTS '+name
            n=0
            for g in xml.findall('{*}testGroup'):
                schema=g.find('{*}schemaTest')
                if expect(schema)!='valid' or len(schema.findall('{*}schemaDocument'))!=1:continue
                path=href(schema.find('{*}schemaDocument'))
                for instance in g.findall('{*}instanceTest'):
                    want=expect(instance)
                    if want not in ('valid','invalid'):continue
                    uri=href(instance.find('{*}instanceDocument'))
                    if n>=250:break
                    n+=1
                    schema_file=d/'schema.xsd'
                    if path not in z.NameToInfo or uri not in z.NameToInfo:
                        record(group,instance.get('name'),want,'unresolved','Missing referenced input')
                        continue
                    schema_file.write_bytes(z.read(path))
                    doc.write_bytes(z.read(uri))
                    record(group,instance.get('name'),want,*check(doc,'--xsd',schema_file))
                if n>=250:break
for k,v in matrix.items():print(k,dict(v))
with (dest/'standards-summary.csv').open('w',newline='') as fp:
    wr=csv.writer(fp);wr.writerow(['group','passed','failed','unresolved','skipped'])
    for k,v in matrix.items():wr.writerow([k,v['pass'],v['fail'],v['unresolved'],v['skipped']])
