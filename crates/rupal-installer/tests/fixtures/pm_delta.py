#!/usr/bin/env python3
"""Module install/uninstall parity: the database change of one
`pm:install` / `pm:uninstall`, from two `dump.php` dumps.

  pm_delta.py delta <before.json> <after.json>        print the delta JSON
  pm_delta.py compare <php-delta.json> <rupal-delta.json>
                                                      print the differences;
                                                      exit 1 if any

A delta has: tables added/removed (normalized `SHOW CREATE TABLE`), config
added/removed/changed (raw PHP `serialize()` data, the top-level `uuid`
masked), key_value rows added/removed/changed per collection (UUIDs in
`config.entity.key_store.*` masked), `menu_tree` ids added/removed, and row
counts of the runtime tables (router, watchdog, cache_*) as information.
"""

import json
import re
import sys

# PHP runtime data that a module install rebuilds in PHP (router, container,
# caches, log). Compared as information only.
RUNTIME_TABLES = re.compile(r'^(cache_.*|cachetags|router|watchdog|sessions|semaphore|flood|queue|batch)$')
RUNTIME_KV = {
    'state': {'router.path_roots', 'routing.menu_masks.router', 'system.css_js_query_string',
              'asset.css_js_query_string', 'system.cron_last', 'menu.local_tasks', 'views.view_route_names',
              'drupal_css_cache_files', 'drupal_js_cache_files', 'system.javascript_parsed', 'twig_extension_hash_prefix'},
}
RUNTIME_KV_COLLECTIONS = {'hook_data', 'entity.definitions.installed', 'entity.storage_schema.sql'}

UUID_RE = re.compile(rb's:4:"uuid";s:36:"[0-9a-f-]{36}";')


def mask_config(raw):
    # The top-level uuid only: `a:N:{s:4:"uuid";s:36:"...";` is the first key.
    b = raw.encode('utf-8', 'surrogateescape') if isinstance(raw, str) else raw
    m = re.match(rb'^(a:\d+:\{)' + UUID_RE.pattern, b)
    if m:
        b = m.group(1) + b's:4:"uuid";s:36:"<uuid>";' + b[m.end():]
    return b.decode('utf-8', 'surrogateescape')


def mask_kv(collection, name, value):
    if collection.startswith('config.entity.key_store.') and name.startswith('uuid:'):
        # The UUID is random: key the row by the config names it lists.
        return 'uuid:<' + json.dumps(value) + '>', value
    return name, value


def kv_map(dump):
    out = {}
    for c, rows in dump.get('key_value', {}).items():
        items = {}
        for n, v in rows.items():
            n2, v2 = mask_kv(c, n, v)
            items[n2] = v2
        out[c] = items
    return out


def delta(before, after):
    d = {'tables_added': {}, 'tables_removed': [], 'config_added': {}, 'config_removed': [],
         'config_changed': {}, 'key_value': {}, 'menu_tree_added': [], 'menu_tree_removed': [],
         'runtime_counts': {}, 'runtime_key_value': {}}
    bt, at = before['tables'], after['tables']
    for t in sorted(set(at) - set(bt)):
        if RUNTIME_TABLES.match(t):
            continue
        d['tables_added'][t] = at[t]
    d['tables_removed'] = sorted(t for t in set(bt) - set(at) if not RUNTIME_TABLES.match(t))
    # Existing tables whose DDL changed (workspaces adds a column to the
    # revision tables).
    d['tables_changed'] = {t: at[t] for t in sorted(set(at) & set(bt))
                           if at[t] != bt[t] and not RUNTIME_TABLES.match(t)}
    for t in sorted(set(at) | set(bt)):
        if RUNTIME_TABLES.match(t) or t == 'menu_tree':
            d['runtime_counts'][t] = [before['counts'].get(t), after['counts'].get(t)]
    bc, ac = before['config'], after['config']
    for n in sorted(set(ac) - set(bc)):
        d['config_added'][n] = mask_config(ac[n])
    d['config_removed'] = sorted(set(bc) - set(ac))
    for n in sorted(set(ac) & set(bc)):
        if ac[n] != bc[n]:
            d['config_changed'][n] = mask_config(ac[n])
    bk, ak = kv_map(before), kv_map(after)
    for c in sorted(set(bk) | set(ak)):
        x, y = bk.get(c, {}), ak.get(c, {})
        entry = {}
        for n in sorted(set(y) | set(x)):
            if x.get(n, '<none>') != y.get(n, '<none>'):
                entry[n] = y.get(n, '<removed>')
        if not entry:
            continue
        runtime = c in RUNTIME_KV_COLLECTIONS
        if c in RUNTIME_KV:
            rt = {n: v for n, v in entry.items() if n in RUNTIME_KV[c]}
            if rt:
                d['runtime_key_value'][c] = sorted(rt)
            entry = {n: v for n, v in entry.items() if n not in RUNTIME_KV[c]}
            if not entry:
                continue
        if runtime:
            d['runtime_key_value'][c] = sorted(entry)
        else:
            d['key_value'][c] = entry
    bm = {r['id'] for r in before.get('rows', {}).get('menu_tree', [])}
    am = {r['id'] for r in after.get('rows', {}).get('menu_tree', [])}
    d['menu_tree_added'] = sorted(am - bm)
    d['menu_tree_removed'] = sorted(bm - am)
    # Rows that are new or changed, all columns (mlid, has_children of the
    # parent, p1..p9).
    brows = {r['id']: r for r in before.get('rows', {}).get('menu_tree', [])}
    d['menu_tree_rows'] = {r['id']: r for r in after.get('rows', {}).get('menu_tree', [])
                           if brows.get(r['id']) != r}
    return d


def compare(php, rust):
    diffs = []

    def keyed(name):
        a, b = php[name], rust[name]
        if isinstance(a, list):
            for x in sorted(set(a) - set(b)):
                diffs.append(f'{name}: only PHP: {x}')
            for x in sorted(set(b) - set(a)):
                diffs.append(f'{name}: only Rupal: {x}')
            return len(set(a) & set(b)), len(a)
        same = 0
        for k in sorted(set(a) | set(b)):
            if k not in b:
                diffs.append(f'{name}: only PHP: {k}')
            elif k not in a:
                diffs.append(f'{name}: only Rupal: {k}')
            elif a[k] != b[k]:
                diffs.append(f'{name}: differs: {k}\n    PHP:   {json.dumps(a[k])[:600]}\n    Rupal: {json.dumps(b[k])[:600]}')
            else:
                same += 1
        return same, len(a)

    summary = {}
    if 'tables_changed' in php:
        rust.setdefault('tables_changed', {})
        summary['tables_changed'] = keyed('tables_changed')
    for name in ['tables_added', 'tables_removed', 'config_added', 'config_removed', 'config_changed',
                 'menu_tree_added', 'menu_tree_removed', 'menu_tree_rows']:
        summary[name] = keyed(name)
    kv_same, kv_total = 0, 0
    for c in sorted(set(php['key_value']) | set(rust['key_value'])):
        a, b = php['key_value'].get(c, {}), rust['key_value'].get(c, {})
        for n in sorted(set(a) | set(b)):
            kv_total += n in a
            if n not in b:
                diffs.append(f'key_value {c}: only PHP: {n}')
            elif n not in a:
                diffs.append(f'key_value {c}: only Rupal: {n}')
            elif a[n] != b[n]:
                diffs.append(f'key_value {c}: differs: {n}\n    PHP:   {json.dumps(a[n])[:600]}\n    Rupal: {json.dumps(b[n])[:600]}')
            else:
                kv_same += 1
    summary['key_value'] = (kv_same, kv_total)
    for line in diffs:
        print(line)
    print('summary (equal/PHP total):', json.dumps(summary))
    print('runtime counts PHP:  ', json.dumps(php['runtime_counts']))
    print('runtime counts Rupal:', json.dumps(rust['runtime_counts']))
    print('runtime key_value PHP:  ', json.dumps(php['runtime_key_value']))
    print('runtime key_value Rupal:', json.dumps(rust['runtime_key_value']))
    return 1 if diffs else 0


def main():
    if sys.argv[1] == 'delta':
        before = json.load(open(sys.argv[2]))
        after = json.load(open(sys.argv[3]))
        print(json.dumps(delta(before, after), indent=1, sort_keys=True))
        return 0
    if sys.argv[1] == 'compare':
        return compare(json.load(open(sys.argv[2])), json.load(open(sys.argv[3])))
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main())
