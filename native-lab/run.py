"""Run one window at a time, foreground, without simulated pointer input."""
import csv, sys, time, statistics, subprocess, json, math
from pathlib import Path
import psutil
root=Path(__file__).resolve().parent
out=root/'results'
out.mkdir(exist_ok=True)
def run(kind,idx):
    name=f'atelier-{kind}.exe'
    exe=root/kind/'target/release'/name
    if not exe.exists():exe=root/name
    assert exe.stat().st_size>1000000
    stamp=f'{kind}-{idx}'
    log=out/(stamp+'.csv')
    if log.exists(): raise FileExistsError(log)
    start=time.perf_counter()
    p=subprocess.Popen([str(exe),str(root/'sample'),str(log)],cwd=root)
    pr=psutil.Process(p.pid)
    mem=[]
    try:
        while p.poll() is None:
            try:
                t=time.perf_counter()-start
                m=pr.memory_info()
                ct=pr.cpu_times()
                mem.append([t,m.private/1048576,m.wset/1048576,m.peak_pagefile/1048576,ct.user+ct.system])
            except (psutil.NoSuchProcess,psutil.AccessDenied):break
            if t>100:raise TimeoutError(stamp)
            time.sleep(.04)
        if p.wait(4)!=0:raise RuntimeError(p.returncode)
    finally:
        if p.poll() is None:p.terminate()
    with (out/(stamp+'-mem.csv')).open('w',newline='') as fp:
        w=csv.writer(fp);w.writerow(['seconds','private_MiB','working_set_MiB','peak_private_MiB','cpu_seconds']);w.writerows(mem)
    rows=list(csv.DictReader(log.open()))
    assert len(rows)==624
    info=dict(name=stamp,exe_MiB=exe.stat().st_size/1048576,view=list(set((r['width'],r['height'],r['scale']) for r in rows)),
              private=statistics.median(r[1] for r in mem if 1.25<r[0]<1.77),
              peak=max(r[3] for r in mem),rss=max(r[2] for r in mem),
              cpu=mem[-1][-1],seconds=float(rows[-1]['elapsed_ms'])/1000)
    for phase in ['turn','warm','zoom','grid','select','bubble']:
        x=sorted(float(r['interval_ms']) for r in rows if r['phase']==phase)
        info[phase]=[round(statistics.median(x),2),round(x[math.ceil(len(x)*.95)-1],2),round(max(x),2)]
    (out/(stamp+'.json')).write_text(json.dumps(info,indent=2))
    print(info,flush=True)
if __name__=='__main__':
    for i in range(int(sys.argv[1]),int(sys.argv[2])+1):
        for k in (['cpu','gpu'] if i%2 else ['gpu','cpu']):
            run(k,i)
            time.sleep(.75)
