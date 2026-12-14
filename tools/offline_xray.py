# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""Build a dependency-free offline inspector from a WASM module and a rule pack."""
import base64, json, sys, tomllib
from pathlib import Path

def uleb(n):
    b=bytearray()
    while n>=128:
        b.append(128|(n&127))
        n>>=7
    b.append(n)
    return bytes(b)

def read(b,p):
    n=0
    shift=0
    while True:
        v=b[p]
        p+=1
        n|=(v&127)<<shift
        if v<128:
            return n,p
        shift+=7
        assert shift<=35

def browser_exports(b):
    """Expose only the three safe entry points and the instance memory."""
    assert b[:8]==b'\x00asm\x01\x00\x00\x00'
    result=bytearray(b[:8])
    p=8
    symbols=set()
    while p<len(b):
        tag=b[p]
        size,p=read(b,p+1)
        body=b[p:p+size]
        p+=size
        if tag==7:
            count,i=read(body,0)
            keep=bytearray()
            for _ in range(count):
                length,i=read(body,i)
                name=body[i:i+length].decode()
                i+=length
                kind=body[i]
                index,i=read(body,i+1)
                for alias in ['memory','vm_inspect_size','vm_inspect_run','vm_inspect_reserve']:
                    if (alias=='memory' and name==alias and kind==2) or (alias!='memory' and name.endswith(alias) and kind==0):
                        assert alias not in symbols
                        symbols.add(alias)
                        keep.extend(uleb(len(alias))+alias.encode()+bytes([kind])+uleb(index))
            body=uleb(len(symbols))+keep
        result.extend(bytes([tag])+uleb(len(body))+body)
    assert len(symbols)==4,'Build with -C link-arg=--export-all'
    return result

def encode(b):
    return base64.b64encode(b).decode('ascii')

wasm,pack,sample,dest=map(Path,sys.argv[1:5])
version=tomllib.loads(Path('Cargo.toml').read_text())['workspace']['package']['version']
html=Path('crates/valmatik/src/xray.html').read_text().replace('__ENGINE__',version)
extra=Path('tools/offline_xray.js').read_text()
for name,b in [('MODULE',browser_exports(wasm.read_bytes())),('PACK',pack.read_bytes()),('EXAMPLE',sample.read_bytes())]:
    extra=extra.replace('__'+name+'__',encode(b))
html=html.replace('__STATES__','[]').replace("script-src 'unsafe-inline'","script-src 'unsafe-inline' 'wasm-unsafe-eval'")
html=html.replace('show();\n</script>',extra+'\n</script>')
assert 'vm_inspect_run' in html
dest.write_text(html)
