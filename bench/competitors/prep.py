# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
from pathlib import Path
import io,csv,tarfile
d=Path("xml")
d.mkdir(exist_ok=True)
with tarfile.open('../qa/EU/EU-BIS-3.1.tar') as t,tarfile.open('bench.tar','w',format=tarfile.USTAR_FORMAT) as out,open('names','w') as fp,open('expected.tsv','w') as ep:
 expect={i['file']:i for i in csv.DictReader(open('../qa/EU/EU-BIS-3.1.csv',encoding='utf-8-sig'),delimiter=';')}
 for i in range(100):
  name=('OK' if i%2==0 else 'MULTI')+f'/{i//2+1:04}.xml'
  row=expect[name];fn=f'{i:03}.xml'
  x=t.extractfile('EU-BIS-3.1/'+name).read()
  (d/fn).write_bytes(x)
  print(name,file=fp)
  print(name,row['result'],row['error_ids_or_parser_code'],row['warnings_or_info'],file=ep,sep='\t')
  # lab bench selects /OK/ entries, so this temporary TAR uses a common directory for the mixed inputs.
  info=tarfile.TarInfo('sample/OK/'+fn)
  info.size=len(x)
  out.addfile(info,io.BytesIO(x))
