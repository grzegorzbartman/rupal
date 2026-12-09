"""Inventory table from the status captures (inv/php, inv/rupal) and inventory.json."""
import json, os, glob, sys

here = os.path.dirname(os.path.abspath(__file__))
inv = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, 'inv')
rows = json.load(open(os.path.join(here, 'inventory.json')))


def load(side, who):
    out = {}
    for f in glob.glob(os.path.join(inv, side, f'inv-{who}', '*.status.json')):
        m = json.load(open(f))
        out[m['path']] = m
    return out


S = {(s, w): load(s, w) for s in ('php', 'rupal') for w in ('admin', 'anonymous')}


def cell(side, who, url):
    m = S[(side, who)].get(url)
    return str(m['status']) if m else '-'


def reason(url):
    for who in ('admin', 'anonymous'):
        m = S[('rupal', who)].get(url)
        if m and m['status'] == 501:
            r = m.get('not_implemented_reason') or ''
            return r
    return ''


mode = sys.argv[2] if len(sys.argv) > 2 else 'md'
n501 = set()
lines = []
for name, path, url, why in rows:
    if not url:
        lines.append(f'| `{name}` | `{path}` | skipped | | | | {why} |')
        continue
    pa, ra, pn, rn = (cell('php', 'admin', url), cell('rupal', 'admin', url),
                      cell('php', 'anonymous', url), cell('rupal', 'anonymous', url))
    r = reason(url)
    if '501' in (ra, rn):
        n501.add(name)
    note = r.replace('|', '\\|')
    if not r and (pa != ra or pn != rn):
        note = 'status differs'
    lines.append(f'| `{name}` | `{url}` | {pa} | {ra} | {pn} | {rn} | {note} |')
if mode == 'md':
    print('| Route | Path | PHP admin | Rupal admin | PHP anon | Rupal anon | Reason / note |')
    print('|---|---|---|---|---|---|---|')
    print('\n'.join(lines))
else:
    urls = [u for _, _, u, _ in rows if u]
    a501 = sorted({u for u in urls if '501' in (cell('rupal', 'admin', u), cell('rupal', 'anonymous', u))})
    print('routes with a Rupal 501:', len(n501), ' distinct URLs:', len(a501))
    diff = [u for u in urls if u not in a501 and (cell('php', 'admin', u) != cell('rupal', 'admin', u) or cell('php', 'anonymous', u) != cell('rupal', 'anonymous', u))]
    print('URLs with another status difference:', len(set(diff)))
    for u in a501:
        print('501', cell('php', 'admin', u), cell('php', 'anonymous', u), u, '|', reason(u))
    for u in sorted(set(diff)):
        print('DIFF', 'admin', cell('php', 'admin', u), cell('rupal', 'admin', u), 'anon', cell('php', 'anonymous', u), cell('rupal', 'anonymous', u), u)
