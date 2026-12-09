#!/usr/bin/env python3
"""PHP's and Rupal's snapshots of run.sh, step by step.

  compare.py <out dir>

For each step (UI-0 the base, UI-1 after the Field UI delete, UI-2 and UI-3
after cron; CIM-1 after the config import, CIM-2 and CIM-3 after cron) the
parts of snapshot.php are compared: tables (name, DDL with the name masked,
rows), state (the decoded deleted fields repository), config, the
entity.storage_schema.sql row, the bundle_field_map entry. The
entity.definitions.installed entry is printed, not compared (PHP objects;
Rupal does not write the collection).
Exit 1 on a difference.
"""

import json
import os
import sys

PARTS = ['tables', 'state', 'config', 'storage_schema', 'bundle_field_map', 'file_usage']
STEPS = ['UI-0', 'UI-1', 'UI-2', 'UI-3', 'CIM-1', 'CIM-2', 'CIM-3']


def main():
    out = sys.argv[1]
    status = 0
    same = total = 0
    for step in STEPS:
        php = json.load(open(os.path.join(out, f'{step}-php.json')))
        rust = json.load(open(os.path.join(out, f'{step}-rust.json')))
        for snap in (php, rust):
            # PHP's json_encode() writes an empty array as a list.
            for part in ('tables', 'state', 'config'):
                snap[part] = snap[part] or {}
            for key, entries in snap['state'].items():
                snap['state'][key] = entries or ({} if entries is not None else None)
        diffs = []
        for part in PARTS:
            total += 1
            if php[part] == rust[part]:
                same += 1
            else:
                diffs.append(part)
                print(f'{step} {part}:\n  PHP   {json.dumps(php[part], sort_keys=True)[:1500]}\n'
                      f'  Rupal {json.dumps(rust[part], sort_keys=True)[:1500]}')
        tables = ', '.join(f'{t} ({len(v["rows"])} rows)' for t, v in php['tables'].items()) or 'none'
        print(f'{step}: {len(PARTS) - len(diffs)}/{len(PARTS)} parts equal; tables {tables}; '
              f'state fields {len(php["state"].get("field.field.deleted") or {})}, '
              f'storages {len(php["state"].get("field.storage.deleted") or {})}; '
              f'installed entry PHP {php["installed"]} Rupal {rust["installed"]}')
        if diffs:
            status = 1
    print(f'total: {same}/{total} parts equal')
    return status


if __name__ == '__main__':
    sys.exit(main())
