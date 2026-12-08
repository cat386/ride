import json, sys, statistics as st
from collections import defaultdict
rows = defaultdict(list)
for f in sys.argv[1:]:
    for l in open(f, encoding='utf-8'):
        if l.startswith('{'):
            d = json.loads(l); rows[d['scenario']].append(d)
print(f"{'сценарий':28} {'ед.':>14} {'медиана мкс':>12} {'разброс медиан':>18} {'p95':>9} {'CPU%':>5} {'аллок/оп':>10} {'КБ/оп':>9} {'пик кучи МБ':>11} {'пик RSS МБ':>10}")
for k, v in rows.items():
    m = [x['median_us'] for x in v]
    g = lambda key: st.median(x[key] for x in v)
    print(f"{k:28} {v[0]['unit']:>14} {st.median(m):12.1f} {min(m):8.1f}–{max(m):<9.1f} {g('p95_us'):9.1f} {g('cpu_pct'):5.0f} {g('allocs_per_op'):10.1f} {g('kb_per_op'):9.1f} {g('peak_live_mb'):11.2f} {g('peak_rss_mb'):10.1f}")
