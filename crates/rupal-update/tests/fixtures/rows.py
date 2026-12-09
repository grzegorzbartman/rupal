#!/usr/bin/env python3
"""Prints the rows that `updatedb` writes, as JSON (raw PHP serialize() text).

- key_value: `system.schema`, `post_update`, `core.equivalent_updates`, and the
  `state` keys the scenario touches (`routing.non_admin_routes`,
  `system.maintenance_mode`, `install_task`);
- config: `system.performance`, `system.site` without `uuid`/`_core` changes
  (raw rows; the UUIDs of the two installs differ and are masked);
- whether the `sequences` table exists.
Usage: rows.py <upd_database>
"""
import json
import re
import subprocess
import sys

STATE_KEYS = ['install_task', 'routing.non_admin_routes', 'system.maintenance_mode']
CONFIG = ['system.performance', 'system.site', 'field.settings']


def sql(db, query):
    out = subprocess.run(
        ['docker', 'exec', 'ddev-rupal-ref-db', 'mysql', '-uroot', '-proot', '-N', '-B', '--raw', db, '-e', query],
        check=True, capture_output=True, text=True)
    return [line.split('\t') for line in out.stdout.splitlines()]


def main():
    db = sys.argv[1]
    if not db.startswith('upd_'):
        sys.exit(f'refusing database {db}')
    out = {'key_value': {}, 'config': {}}
    for coll in ['system.schema', 'post_update', 'core.equivalent_updates']:
        rows = sql(db, f"SELECT name, value FROM key_value WHERE collection = '{coll}' ORDER BY name")
        out['key_value'][coll] = {r[0]: r[1] for r in rows}
    keys = ', '.join(f"'{k}'" for k in STATE_KEYS)
    rows = sql(db, f"SELECT name, value FROM key_value WHERE collection = 'state' AND name IN ({keys}) ORDER BY name")
    out['key_value']['state'] = {r[0]: r[1] for r in rows}
    names = ', '.join(f"'{k}'" for k in CONFIG)
    for name, data in sql(db, f"SELECT name, data FROM config WHERE collection = '' AND name IN ({names}) ORDER BY name"):
        # Mask the site UUID (random per install).
        out['config'][name] = re.sub(r's:4:"uuid";s:36:"[0-9a-f-]{36}";', 's:4:"uuid";s:36:"<uuid>";', data)
    out['sequences_table'] = bool(sql(db, "SHOW TABLES LIKE 'sequences'"))
    print(json.dumps(out, indent=1, sort_keys=True))


if __name__ == '__main__':
    main()
