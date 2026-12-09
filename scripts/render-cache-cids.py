#!/usr/bin/env python3
"""Render cache cid parity: PHP rows vs Rupal rows of one cold request.

Inputs: PHP rows and Rupal rows from reference/render-cache-dump.php (RCACHE_RUPAL=1 for
Rupal's rows), and the stderr of `rupal serve` with RUPAL_RENDER_CACHE_LOG=1 (the logical
cids Rupal wrote). Compares normalizeCid(cid with PHP's host) with PHP's rows, and finds
Rupal's row by normalizeCid('rupal:' . cid).
Usage: render-cache-cids.py <php.json> <rupal-serve.log> <rupal-rows.json> <rupal-site> <php-site>
"""
import base64, hashlib, json, sys

php_rows = json.load(open(sys.argv[1]))
log = open(sys.argv[2]).read().splitlines()
rupal_rows = json.load(open(sys.argv[3]))
rupal_site, php_site = sys.argv[4], sys.argv[5]


def normalize(cid):
    try:
        cid.encode('ascii')
        ascii_ = True
    except UnicodeEncodeError:
        ascii_ = False
    if len(cid) <= 255 and ascii_:
        return cid
    h = base64.urlsafe_b64encode(hashlib.sha256(cid.encode()).digest()).decode().rstrip('=')
    if not ascii_:
        return h
    return cid[: 255 - len(h)] + h


logical = []
for line in log:
    if line.startswith('rupal render cache set: '):
        c = line[len('rupal render cache set: '):]
        if c not in logical:
            logical.append(c)
by_rupal_cid = {r['cid']: r for r in rupal_rows}
php_by_cid = {r['cid']: r for r in php_rows}
ok = True
seen = set()
for c in logical:
    row = by_rupal_cid.get(normalize('rupal:' + c))
    pc = normalize(c.replace(rupal_site, php_site))
    seen.add(pc)
    p = php_by_cid.get(pc)
    kind = 'R' if row and 'redirect' in row else 'I'
    if row is None:
        print('NO RUPAL ROW', c[:120]); ok = False; continue
    if p is None:
        print('ONLY RUPAL ', kind, c[:160]); ok = False; continue
    if kind == 'R':
        same = 'redirect' in p and sorted(p['redirect']) == sorted(row['redirect'])
        print('same' if same else 'DIFF', 'R', c[:100], '' if same else (p.get('redirect'), row['redirect']))
    else:
        pt = sorted(p['tags']); rt = sorted(row['tags'])
        pctx = sorted((p.get('cache') or {}).get('contexts') or [])
        rctx = sorted((row.get('cache') or {}).get('contexts') or [])
        pma = (p.get('cache') or {}).get('max-age'); rma = (row.get('cache') or {}).get('max-age')
        same = pt == rt and pctx == rctx and pma == rma and p['expire'] == row['expire']
        print('same' if same else 'DIFF', 'I', c[:100])
        if not same:
            ok = False
            print('   php tags', pt, 'ctx', pctx, 'max-age', pma, 'expire', p['expire'])
            print('   rup tags', rt, 'ctx', rctx, 'max-age', rma, 'expire', row['expire'])
for pc in php_by_cid:
    if pc not in seen:
        print('ONLY PHP   ', pc[:160]); ok = False
print('RESULT', 'equal' if ok else 'differences')
