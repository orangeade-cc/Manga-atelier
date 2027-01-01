"""Report medians of paired release runs; no third-party packages required."""
import json
from statistics import median
from pathlib import Path
import sys
base=Path(__file__).resolve().parent/'results'
lo,hi=map(int,sys.argv[1:3])
pairs={}
for backend in ['cpu','gpu']:
    rows=[json.loads((base/f'{backend}-{i}.json').read_text()) for i in range(lo,hi+1)]
    assert len({str(x['view']) for x in rows})==1
    pairs[backend]=rows
assert pairs['cpu'][0]['view']==pairs['gpu'][0]['view']
print(pairs['cpu'][0]['view'])
for key in ['exe_MiB','private','peak','rss','cpu','seconds','turn','warm','zoom','grid','select','bubble']:
    print(key,end='  ')
    for items in pairs.values():
        vals=[item[key] for item in items]
        if isinstance(vals[0],list):print([round(median(v),2) for v in zip(*vals)],end='  ')
        else: print(f'{median(vals):.2f} ({min(vals):.2f}..{max(vals):.2f})',end='  ')
    print()
