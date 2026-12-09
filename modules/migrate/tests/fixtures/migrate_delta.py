#!/usr/bin/env python3
"""Migrate parity: the database change of one step of
`migrate_parity.sh`, from two dumps of crates/rupal-recipe/tests/fixtures/
dump.php, and the comparison of a PHP (drush) delta with a Rupal delta.

A delta holds, per table, the rows added and removed (a changed row is one
removed and one added), the `SHOW CREATE TABLE` of tables created or dropped,
the config objects and key_value entries written or deleted.

Masked (both sides): `uuid` columns and UUIDs inside config values (each site
generates its own), the `last_imported` column of `migrate_map_*` tables
(`time()`, not the fixed clock of rupal_parity), the values of the key_value
collection `migrate_last_imported` (drush's `microtime()`), and the
` (<file>.php:<line>)` suffix that `MigrateExecutable::handleException()`
adds to the message of an exception (a PHP source path; Rupal has none).

Known differences (not counted as equal, listed): the
`key_value` rows that PHP writes for a field storage and Rupal does not:
`entity.definitions.installed` `<type>.field_storage_definitions` (PHP
objects) and `entity.storage_schema.sql` `<type>.field_schema_data.<field>`.

  migrate_delta.py delta <before.json> <after.json>
  migrate_delta.py compare <php-delta.json> <rupal-delta.json>
  migrate_delta.py output <php-output> <rupal-output>
"""

import json
import re
import sys

SKIP_TABLES = re.compile(
    r'^(cache_.*|cachetags|watchdog|sessions|semaphore|flood|queue|batch|router|'
    r'key_value|key_value_expire|config|menu_tree)$')
PHP_FILE = re.compile(r' \(/[^\s()]+\.php:\d+\)')
KNOWN_GAPS = [
    (re.compile(r'^entity\.definitions\.installed$'), re.compile(r'\.field_storage_definitions$')),
    (re.compile(r'^entity\.storage_schema\.sql$'), re.compile(r'\.field_schema_data\.')),
]
UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')


def mask_row(table, row):
    out = {}
    for k, v in row.items():
        if k == 'uuid' and v is not None:
            v = '<uuid>'
        elif table.startswith('migrate_map_') and k == 'last_imported':
            v = '<time>'
        elif table.startswith('migrate_message_') and k == 'message' and isinstance(v, str):
            v = PHP_FILE.sub('', v)
        out[k] = v
    return out


def row_key(row):
    return json.dumps(row, sort_keys=True, ensure_ascii=False)


# Runtime state that drush's container rebuild writes, not the migration.
SKIP_KV = {('state', 'twig_extension_hash_prefix')}


def mask_kv(collection, value):
    if collection == 'migrate_last_imported':
        return '<time>'
    return value


def delta(before, after):
    out = {'tables': {}, 'rows': {}, 'config': {}, 'key_value': {}}
    bt, at = before.get('tables', {}), after.get('tables', {})
    for t in sorted(set(bt) | set(at)):
        if bt.get(t) != at.get(t):
            out['tables'][t] = {'before': bt.get(t), 'after': at.get(t)}
    br, ar = before.get('rows', {}), after.get('rows', {})
    for t in sorted(set(br) | set(ar)):
        if SKIP_TABLES.match(t):
            continue
        b = {row_key(mask_row(t, r)) for r in br.get(t, [])}
        a = {row_key(mask_row(t, r)) for r in ar.get(t, [])}
        added, removed = sorted(a - b), sorted(b - a)
        if added or removed:
            out['rows'][t] = {'added': [json.loads(x) for x in added],
                              'removed': [json.loads(x) for x in removed]}
    bc, ac = before.get('config', {}), after.get('config', {})
    for n in sorted(set(bc) | set(ac)):
        if bc.get(n) != ac.get(n):
            out['config'][n] = None if n not in ac else UUID.sub('<uuid>', ac[n])
    bk, ak = before.get('key_value', {}), after.get('key_value', {})
    for c in sorted(set(bk) | set(ak)):
        bc_, ac_ = bk.get(c, {}), ak.get(c, {})
        changed = {}
        for n in sorted(set(bc_) | set(ac_)):
            if (c, n) in SKIP_KV:
                continue
            if bc_.get(n) != ac_.get(n) or n not in ac_:
                if n not in ac_:
                    v = '<deleted>'
                else:
                    v = mask_kv(c, ac_[n])
                changed.setdefault(UUID.sub('<uuid>', n), []).append(v)
        for n, values in changed.items():
            # Names that differ only by a UUID (the key store's
            # `uuid:<uuid>` entries) are one entry with the sorted values.
            if len(values) == 1:
                v = values[0]
            else:
                v = {'<several>': sorted(values, key=lambda x: json.dumps(x, sort_keys=True))}
            out['key_value'].setdefault(c, {})[n] = v
    return out


def known_gap(collection, name):
    return any(c.search(collection) and n.search(name) for c, n in KNOWN_GAPS)


def compare(php, rust):
    ok = total = 0
    diffs = []
    known = []

    def check(label, a, b):
        nonlocal ok, total
        if label.startswith('key_value '):
            c, _, n = label[len('key_value '):].partition(':')
            if known_gap(c, n):
                if a != b:
                    known.append(label)
                return
        total += 1
        if a == b:
            ok += 1
        else:
            diffs.append((label, a, b))

    for t in sorted(set(php['tables']) | set(rust['tables'])):
        check(f'DDL {t}', php['tables'].get(t), rust['tables'].get(t))
    for t in sorted(set(php['rows']) | set(rust['rows'])):
        pa = php['rows'].get(t, {'added': [], 'removed': []})
        ra = rust['rows'].get(t, {'added': [], 'removed': []})
        check(f'rows {t} added', pa['added'], ra['added'])
        check(f'rows {t} removed', pa['removed'], ra['removed'])
    for n in sorted(set(php['config']) | set(rust['config'])):
        check(f'config {n}', php['config'].get(n, '<unchanged>'), rust['config'].get(n, '<unchanged>'))
    for c in sorted(set(php['key_value']) | set(rust['key_value'])):
        pc, rc = php['key_value'].get(c, {}), rust['key_value'].get(c, {})
        for n in sorted(set(pc) | set(rc)):
            check(f'key_value {c}:{n}', pc.get(n, '<unchanged>'), rc.get(n, '<unchanged>'))
    for label, a, b in diffs:
        print(f'DIFF {label}')
        print('  php :', json.dumps(a, ensure_ascii=False)[:2000])
        print('  rust:', json.dumps(b, ensure_ascii=False)[:2000])
    for label in known:
        print(f'KNOWN {label}')
    print(f'{ok}/{total} equal' + (f'; {len(known)} known differences' if known else ''))
    return 0 if ok == total else 1


def normalize_output(text):
    """Drush and Rupal console output: no colors, no timings."""
    text = re.sub(r'\x1b\[[0-9;]*m', '', text)
    text = re.sub(r'in [0-9.]+ seconds \([0-9.]+/min\)', 'in <t> seconds (<r>/min)', text)
    text = re.sub(r'"last_imported": "[^"]*"', '"last_imported": "<time>"', text)
    text = PHP_FILE.sub('', text)
    lines = []
    for ln in text.splitlines():
        # Drush's progress bar (a notice can follow it on the same line).
        ln = re.sub(r'^\s*\d+/\d+ \[[^\]]*\]\s+\d+%', '', ln).strip()
        # Symfony console's exception frame and drush's process wrapper.
        if not ln or re.match(r'^In \S+\.php line \d+:$', ln) or ln.startswith('Failed to run drush'):
            continue
        lines.append(ln)
    return lines


def main():
    cmd = sys.argv[1]
    if cmd == 'delta':
        with open(sys.argv[2]) as f:
            before = json.load(f)
        with open(sys.argv[3]) as f:
            after = json.load(f)
        json.dump(delta(before, after), sys.stdout, indent=1, sort_keys=True, ensure_ascii=False)
        print()
        return 0
    if cmd == 'compare':
        with open(sys.argv[2]) as f:
            php = json.load(f)
        with open(sys.argv[3]) as f:
            rust = json.load(f)
        return compare(php, rust)
    if cmd == 'output':
        with open(sys.argv[2], errors='replace') as f:
            php = normalize_output(f.read())
        with open(sys.argv[3], errors='replace') as f:
            rust = normalize_output(f.read())
        if php == rust:
            print(f'output equal ({len(php)} lines)')
            return 0
        print('OUTPUT DIFF')
        print('  php :', json.dumps(php, ensure_ascii=False))
        print('  rust:', json.dumps(rust, ensure_ascii=False))
        return 1
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main())
