"""Measure time to a fully composited page, independent of window refresh FPS."""
from pathlib import Path
import subprocess,sys,psutil,time,csv,statistics as stats,math
base=Path(__file__).resolve().parent
exe=base/'cpu/target/release/atelier-reader.exe'
if not exe.exists():exe=base/'atelier-reader.exe'
folder=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2]).resolve()
assert not out.exists()
start=time.monotonic()
p=subprocess.Popen([exe,folder,'--walk',out])
proc=psutil.Process(p.pid)
samples=[]
try:
    while p.poll() is None:
        try:m=proc.memory_info()
        except (psutil.NoSuchProcess,psutil.AccessDenied):break
        samples.append((time.monotonic()-start,m.private,m.peak_pagefile,m.wset))
        if samples[-1][0]>110:raise TimeoutError()
        time.sleep(.04)
    assert p.wait(5)==0
finally:
    if p.poll() is None:p.terminate()
with out.with_suffix('.memory.csv').open('x',newline='') as f:
    wr=csv.writer(f)
    wr.writerow(['time_s','private','peak_private','working_set'])
    wr.writerows(samples)
rows=list(csv.DictReader(out.open()))
assert all(r['missing']=='false' for r in rows)
def report(data):
    v=sorted(float(r['ready_ms']) for r in data)
    return sum(r['warm']=='true' for r in data),len(data),stats.median(v),v[math.ceil(len(v)*.95)-1],max(v)
print('first',rows[0])
print('seq',report(rows[1:-6]),'jump',report(rows[-6:]))
print('cache MiB',max(int(r['cache_bytes']) for r in rows)/2**20,'peak private MiB',max(r[2] for r in samples)/2**20,'last',rows[-1])
