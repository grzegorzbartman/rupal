#!/usr/bin/env python3
"""Simulates pending updates on a scratch database (`upd_*`) of a minimal install.

The same edits run on the PHP-installed and on the Rupal-installed database:
- `system.schema`: system 12002 -> 11999 (12000, 12001, 12002 pending),
  text 11001 -> 11000 (text_update_11001 pending);
- `post_update.existing_updates`: the names in REMOVED are taken out (pending);
- state `routing.non_admin_routes` is added (system_post_update_remove_non_admin_routes_state
  deletes it).

All values are PHP serialize() data, like the rows the install wrote.
Usage: simulate.py <upd_database>
"""
import re
import subprocess
import sys

REMOVED = [
    'block_post_update_remove_syndicate_blocks',
    'field_post_update_clear_purge_batch_size',
    'filter_post_update_sort_allowed_html',
    'system_post_update_clear_admin_compact_mode_config',
    'system_post_update_mark_installation_finished',
    'system_post_update_migrate_compress_setting',
    'system_post_update_remove_non_admin_routes_state',
    'text_post_update_update_field_storage_dependencies',
    'text_post_update_update_view_dependencies',
    'update_post_update_clear_disk_cache_again',
    'user_post_update_add_created_to_display',
]


def sql(db, query):
    out = subprocess.run(
        ['docker', 'exec', 'ddev-rupal-ref-db', 'mysql', '-uroot', '-proot', '-N', '-B', db, '-e', query],
        check=True, capture_output=True, text=True)
    return out.stdout


def php_list(names):
    body = ''.join(f'i:{i};s:{len(n)}:"{n}";' for i, n in enumerate(names))
    return f'a:{len(names)}:{{{body}}}'


def main():
    db = sys.argv[1]
    if not db.startswith('upd_'):
        sys.exit(f'refusing database {db}: scratch names start with upd_')
    sql(db, "UPDATE key_value SET value = 'i:11999;' WHERE collection = 'system.schema' AND name = 'system'")
    sql(db, "UPDATE key_value SET value = 'i:11000;' WHERE collection = 'system.schema' AND name = 'text'")
    raw = sql(db, "SELECT value FROM key_value WHERE collection = 'post_update' AND name = 'existing_updates'").strip()
    names = re.findall(r's:\d+:"([^"]*)";', raw)
    missing = [n for n in REMOVED if n not in names]
    if missing:
        sys.exit(f'not in existing_updates: {missing}')
    kept = [n for n in names if n not in REMOVED]
    value = php_list(kept).replace("'", "''")
    sql(db, f"UPDATE key_value SET value = '{value}' WHERE collection = 'post_update' AND name = 'existing_updates'")
    sql(db, "INSERT INTO key_value (collection, name, value) VALUES ('state', 'routing.non_admin_routes', 'a:1:{i:0;s:10:\"user.login\";}')")
    print(f'{db}: system 11999, text 11000, {len(REMOVED)} post updates pending')


if __name__ == '__main__':
    main()
