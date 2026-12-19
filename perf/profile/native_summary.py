# Summarize a `perf record -e cpu-clock` capture by category (generated
# code, logi-sim runtime, game systems, audio, kernel...), thread and
# symbol, from the samples after the first SKIP seconds (the load and the
# tiered compile):
#
#   perf script -i perf.data -F comm,time,event,ip,sym,dso | c++filt \
#     | python3 perf/profile/native_summary.py SKIP RATE [TOP]
#
# RATE is the sampling frequency given to `perf record -F`. See
# perf/profile/README.md.
import sys, collections, re

skip=float(sys.argv[1]); rate=float(sys.argv[2])
rows=[]
for line in sys.stdin:
    m=re.match(r'\s*(.+?)\s+(\d+\.\d+):\s+\S+\s+[0-9a-f]+\s+(.*?)\s+\((.*)\)\s*$', line)
    if not m:
        continue
    rows.append((m.group(1).strip(), float(m.group(2)), m.group(3), m.group(4)))
t0=min(r[1] for r in rows); t1=max(r[1] for r in rows)
rows=[r for r in rows if r[1]-t0>=skip]
dur=t1-t0-skip
def cat(comm,sym,dso):
    if 'JIT' in dso or dso.startswith('/tmp/perf-'): return 'JIT code'
    if comm=='sim-compile' or 'cranelift' in sym: return 'JIT compile (cranelift)'
    if 'kernel' in dso: return 'kernel ('+comm+')'
    if comm=='audio' or '5audio' in sym: return 'audio'
    if 'logi_sim' in sym: return 'logi-sim runtime'
    if 'gate_quest' in sym: return 'game systems'
    if 'bevy' in sym: return 'bevy'
    return 'other ('+dso.split('/')[-1]+')'
c=collections.Counter(); s=collections.Counter(); th=collections.Counter()
for comm,t,sym,dso in rows:
    k=cat(comm,sym,dso); c[k]+=1; th[comm.split(' (')[0]]+=1
    if k!='JIT code': s[(comm.split(' (')[0],sym[:110])]+=1
n=len(rows)
print(f"window {dur:.1f}s, {n} samples = {n/rate:.2f} CPU-s ({n/rate/dur*100:.0f}% of one core)")
for k,v in c.most_common(): print(f"  {100*v/n:6.2f}%  {v/rate/dur*100:5.1f}% core  {k}")
print("threads:"); [print(f"  {100*v/n:6.2f}%  {k}") for k,v in th.most_common()]
print("top non-JIT symbols:")
for (comm,sym),v in s.most_common(int(sys.argv[3]) if len(sys.argv)>3 else 30): print(f"  {100*v/n:6.2f}%  {comm:12s} {sym}")
