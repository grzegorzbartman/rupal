#!/usr/bin/env python3
"""One step of cim_fields_menus.sh: PHP's and Rupal's database change.

  cim_compare.py <out dir> <step>

Compares `<step>-php-delta.json` with `<step>-rust-delta.json` (pm_delta.py:
tables added/removed/changed with their DDL, config added/removed/changed
with the top-level uuid masked, key_value rows, menu_tree ids and rows), the
row counts of every non-runtime table after the step, and prints the error
lines of both commands. Exit 1 on a difference.
"""

import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                '..', '..', '..', 'crates', 'rupal-installer', 'tests', 'fixtures'))
import pm_delta  # noqa: E402

MASKED_TABLE = 'config_import'


def errors(path):
    # drush wraps its error box: the output's words joined by one space.
    text = re.sub(r'\x1b\[[0-9;]*m', '', open(path, encoding='utf-8', errors='replace').read())
    text = ' '.join(text.split())
    return re.findall(r'Unexpected error during import with operation \S+ for \S+: .*?\.(?= [A-Z\[]|$)', text)


def main():
    out, step = sys.argv[1], sys.argv[2]
    load = lambda n: json.load(open(os.path.join(out, n)))
    deltas = [load(f'{step}-php-delta.json'), load(f'{step}-rust-delta.json')]
    for d in deltas:
        # Masked: drush's `ImportStorageTransformer` copy of the sync
        # directory (the `config_import` table; not ported).
        d['tables_added'].pop(MASKED_TABLE, None)
    status = pm_delta.compare(*deltas)
    php, rust = load(f'{step}-php-after.json'), load(f'{step}-rust-after.json')
    same, total = 0, 0
    for t in sorted(set(php['counts']) | set(rust['counts'])):
        # key_value: compared row by row above (runtime rows listed apart).
        if pm_delta.RUNTIME_TABLES.match(t) or t in (MASKED_TABLE, 'key_value'):
            continue
        total += 1
        if php['counts'].get(t) == rust['counts'].get(t):
            same += 1
        else:
            print(f'counts: {t}: PHP {php["counts"].get(t)} Rupal {rust["counts"].get(t)}')
            status = 1
    print(f'row counts after (non-runtime tables): {same}/{total} equal')
    # entity.storage_schema.sql: pm_delta lists it as runtime; its rows are
    # arrays, compared here. entity.definitions.installed holds PHP objects
    # (Rupal does not write them): reported, not compared.
    for c in ['entity.storage_schema.sql', 'entity.definitions.installed']:
        a, b = php['key_value'].get(c, {}), rust['key_value'].get(c, {})
        names = sorted(set(a) | set(b))
        diff = [n for n in names if a.get(n) != b.get(n)]
        print(f'{c} after: {len(names) - len(diff)}/{len(names)} equal {diff}')
        if diff and c == 'entity.storage_schema.sql':
            status = 1
    pe, re_ = errors(os.path.join(out, f'{step}-php.out')), errors(os.path.join(out, f'{step}-rust.out'))
    print('errors PHP:  ', json.dumps(pe))
    print('errors Rupal:', json.dumps(re_))
    if pe != re_:
        status = 1
    return status


if __name__ == '__main__':
    sys.exit(main())
