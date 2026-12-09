#!/usr/bin/env python3
"""Recipe parity: the database change of one `recipe` run, from two
`dump.php` dumps. Extends the module install delta of
`crates/rupal-installer/tests/fixtures/pm_delta.py` (tables, config,
key_value, menu_tree) with:

- checkpoints: the collections `config.checkpoint.<id>` and the state
  `config.checkpoints` are keyed by the position of the checkpoint (the first
  ID is random, the next ones hash it); timestamps are masked;
- content rows: rows added, changed or removed in every content table
  (keyed by primary key, all columns); masked: `uuid` columns with a
  generated UUID, the time columns of a save (`changed`, `revision_timestamp`,
  `revision_created`, `timestamp`, and `created`/`access`/`login` when they
  hold the current time);
- nested UUIDs (image effects, navigation components, the UUIDs of the
  config copied into `config_snapshot`): each site generates its own, so at
  compare time a UUID that one side's value has and the other side's does
  not is numbered in order of appearance (same length, `s:36:` stays valid).

  recipe_delta.py delta <before.json> <after.json>
  recipe_delta.py compare <php-delta.json> <rupal-delta.json>
  recipe_delta.py message <php-output.txt> <rupal-output.txt>
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                '..', '..', '..', 'rupal-installer', 'tests', 'fixtures'))
import pm_delta  # noqa: E402

CHECKPOINT_RE = re.compile(r'^config\.checkpoint\.(?:(.+)\.)?([0-9a-f]{40})$')
FIXTURE_UUID = re.compile(r'^0b0c1d2e-')
TIME_COLUMNS = {'changed', 'revision_timestamp', 'revision_created', 'timestamp'}
NOW_COLUMNS = {'created', 'access', 'login'}
# Tables whose rows pm_delta compares (menu_tree) or that are runtime data.
SKIP_ROWS = {'menu_tree'}


def checkpoint_ids(dump):
    cps = dump.get('key_value', {}).get('state', {}).get('config.checkpoints')
    return list(cps.keys()) if isinstance(cps, dict) else []


def mask_checkpoints(dump):
    ids = checkpoint_ids(dump)
    index = {cid: f'#{i}' for i, cid in enumerate(ids)}
    kv = dump.get('key_value', {})
    for c in list(kv):
        m = CHECKPOINT_RE.match(c)
        if m:
            name = 'config.checkpoint.' + (m.group(1) + '.' if m.group(1) else '') + index.get(m.group(2), '#?')
            kv[name] = kv.pop(c)
    state = kv.get('state', {})
    cps = state.get('config.checkpoints')
    if isinstance(cps, dict):
        masked = {}
        for cid, cp in cps.items():
            cp = dict(cp)
            cp['id'] = index.get(cp.get('id'), cp.get('id'))
            if cp.get('parent') is not None:
                cp['parent'] = index.get(cp['parent'], '#?')
            cp['timestamp'] = '<time>'
            masked[index[cid]] = cp
        state['config.checkpoints'] = masked


def mask_row(row, now):
    out = {}
    for k, v in row.items():
        if k in TIME_COLUMNS and v is not None:
            v = '<time>'
        elif k in NOW_COLUMNS and v is not None and str(v).isdigit() and abs(int(v) - now) < 86400:
            v = '<now>'
        elif k == 'uuid' and v is not None and not FIXTURE_UUID.match(v):
            v = '<uuid>'
        out[k] = v
    return out


def row_key(table, row, pk):
    return '|'.join(str(row.get(c)) for c in pk) if pk else json.dumps(row, sort_keys=True)


def primary_key(ddl):
    m = re.search(r'PRIMARY KEY \(([^)]*)\)', ddl or '')
    return [c.strip().strip('`"') for c in m.group(1).split(',')] if m else []


def content_rows(before, after):
    now = max((int(r.get('created') or 0) for r in after.get('rows', {}).get('users_field_data', [])), default=0)
    out = {}
    for t, rows in after.get('rows', {}).items():
        if t in SKIP_ROWS:
            continue
        pk = primary_key(after['tables'].get(t))
        b = {row_key(t, r, pk): r for r in before.get('rows', {}).get(t, [])}
        a = {row_key(t, r, pk): r for r in rows}
        entry = {}
        for k in sorted(set(a) | set(b), key=lambda x: (len(x), x)):
            if a.get(k) != b.get(k):
                entry[k] = mask_row(a[k], now) if k in a else '<removed>'
        if entry:
            out[t] = entry
    return out


def delta(before, after):
    mask_checkpoints(before)
    mask_checkpoints(after)
    d = pm_delta.delta(before, after)
    d['content_rows'] = content_rows(before, after)
    return d


def mask_checkpoint_uuids(d):
    """The original data in a checkpoint holds the UUIDs that each site's
    install generated: masked at compare time."""
    for c, rows in d.get('key_value', {}).items():
        if c.startswith('config.checkpoint.') and isinstance(rows, dict):
            for v in rows.values():
                if isinstance(v, dict) and isinstance(v.get('uuid'), str):
                    v['uuid'] = '<uuid>'


# State that ThemeExtensionList caches (`system.theme.files`, written and
# deleted by extension list rebuilds): runtime data, not compared.
RUNTIME_STATE = {'system.theme.files'}


def drop_runtime_state(d):
    state = d.get('key_value', {}).get('state', {})
    for k in RUNTIME_STATE:
        state.pop(k, None)
    if 'state' in d.get('key_value', {}) and not state:
        del d['key_value']['state']


UUID_RE = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')


def number_uuids(a, b):
    """The values `a` and `b` with the UUIDs that only one of them has
    replaced by `00000000-0000-0000-0000-<n>` in order of appearance."""
    ja, jb = json.dumps(a), json.dumps(b)
    ua, ub = set(UUID_RE.findall(ja)), set(UUID_RE.findall(jb))

    def numbered(text, own, other):
        seen = {}

        def sub(m):
            u = m.group(0)
            if u in other or FIXTURE_UUID.match(u):
                return u
            if u not in seen:
                seen[u] = f'00000000-0000-0000-0000-{len(seen) + 1:012d}'
            return seen[u]
        return json.loads(UUID_RE.sub(sub, text))
    return numbered(ja, ua, ub), numbered(jb, ub, ua)


def mask_nested_uuids(php, rust):
    pairs = [(php.get(s, {}), rust.get(s, {})) for s in ('config_added', 'config_changed')]
    for c in set(php.get('key_value', {})) & set(rust.get('key_value', {})):
        pairs.append((php['key_value'][c], rust['key_value'][c]))
    for t in set(php.get('content_rows', {})) & set(rust.get('content_rows', {})):
        pairs.append((php['content_rows'][t], rust['content_rows'][t]))
    for a, b in pairs:
        if not isinstance(a, dict) or not isinstance(b, dict):
            continue
        for k in set(a) & set(b):
            if a[k] != b[k]:
                a[k], b[k] = number_uuids(a[k], b[k])


def compare(php, rust):
    mask_checkpoint_uuids(php)
    mask_checkpoint_uuids(rust)
    mask_nested_uuids(php, rust)
    drop_runtime_state(php)
    drop_runtime_state(rust)
    status = pm_delta.compare(php, rust)
    a, b = php.get('content_rows', {}), rust.get('content_rows', {})
    same = total = 0
    diffs = []
    for t in sorted(set(a) | set(b)):
        x, y = a.get(t, {}), b.get(t, {})
        for k in sorted(set(x) | set(y)):
            total += k in x
            if k not in y:
                diffs.append(f'rows {t}: only PHP: {k} {json.dumps(x[k])[:300]}')
            elif k not in x:
                diffs.append(f'rows {t}: only Rupal: {k} {json.dumps(y[k])[:300]}')
            elif x[k] != y[k]:
                cols = sorted(c for c in set(x[k]) | set(y[k]) if x[k].get(c) != y[k].get(c)) \
                    if isinstance(x[k], dict) and isinstance(y[k], dict) else []
                detail = ', '.join(f'{c}: {x[k].get(c)!r} / {y[k].get(c)!r}' for c in cols)
                diffs.append(f'rows {t}: differs: {k}: {detail or (x[k], y[k])}'[:600])
            else:
                same += 1
    for line in diffs:
        print(line)
    print(f'content rows (equal/PHP total): [{same}, {total}]')
    return 1 if diffs or status else 0


def error_text(raw):
    """The error message of a `drush recipe` / `rupal recipe` run: the lines
    of the `[ERROR]` block (Symfony style) or after `Error: `, joined."""
    text = re.sub(r'\x1b\[[0-9;]*m', '', raw)
    lines = [ln.strip() for ln in text.splitlines()]
    out = []
    capture = False
    for ln in lines:
        m = re.match(r'^(?:\[[A-Za-z\\]*(?:Exception|Error)[A-Za-z]*\]|In \S+ line \d+:|\[ERROR\]|Error:)\s*(.*)$', ln)
        if m:
            capture = True
            if m.group(1):
                out.append(m.group(1))
            continue
        if capture:
            if not ln:
                if out:
                    break
                continue
            out.append(ln)
    text = ' '.join(' '.join(out).split())
    # The test recipes live in a different folder on each side (masked).
    return re.sub(r'\S*/recipes/', '<recipes>/', text)


def message(php_file, rust_file):
    a = error_text(open(php_file, encoding='utf-8', errors='replace').read())
    b = error_text(open(rust_file, encoding='utf-8', errors='replace').read())
    if a == b and a:
        print('message equal:', a[:300])
        return 0
    print('PHP:  ', a)
    print('Rupal:', b)
    return 1


def main():
    if sys.argv[1] == 'delta':
        before = json.load(open(sys.argv[2]))
        after = json.load(open(sys.argv[3]))
        print(json.dumps(delta(before, after), indent=1, sort_keys=True))
        return 0
    if sys.argv[1] == 'compare':
        return compare(json.load(open(sys.argv[2])), json.load(open(sys.argv[3])))
    if sys.argv[1] == 'message':
        return message(sys.argv[2], sys.argv[3])
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main())
