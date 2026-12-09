"""Remove what a Field UI journey left on the reference database.

python3 -I cleanup.py <baseline.json> [--dry-run]

Deletes by name, never by time:
- config rows of the journey (node.type.rjourney, field.storage.node.field_rj_*, *.node.rjourney.*),
  also their cache_config rows
- the dedicated tables node(_revision)__field_rj_* (when a failed run left them)
- key_value rows: entity.storage_schema.sql node.field_schema_data.field_rj_*,
  config.entity.key_store.* rows naming rjourney / field_rj_*, the field_rj_* entries are not
  removed from bundle_field_map / installed definitions (reported only: PHP rewrites them)
- key_value_expire: tempstore.private.field_ui rows of field_rj_*, and the table itself when
  the baseline had none and no other row is left
- cachetags rows are kept: an invalidation counter must only grow. Deleting the rows reset
  the counters to 0, the next run counted up to the same values again, and cache items of the
  previous run (PHP's bundle field definitions with the old title label) became valid
. The new tags are printed only.
- watchdog rows after the baseline wid of type node naming "R Journey"
- Rupal cache rows (serialized = 2) in every cache_* table
Prints the counts against the baseline afterwards.
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fui_rows as rows  # noqa: E402

JOURNEY_TAGS = (
    "config:node_type_list", "entity_bundles", "entity_field_info", "views_data",
    "config:entity_form_display_list", "config:entity_view_display_list",
    "config:base_field_override_list", "config:field_config_list", "config:field_storage_config_list",
)


def main():
    with open(sys.argv[1]) as f:
        base = json.load(f)
    dry = "--dry-run" in sys.argv
    q = []
    names = ("(name LIKE 'node.type.rjourney' OR name LIKE 'field.storage.node.field_rj\\_%' "
             "OR name LIKE '%.node.rjourney.%')")
    q.append("DELETE FROM config WHERE " + names)
    q.append("DELETE FROM cache_config WHERE cid LIKE '%rjourney%' OR cid LIKE '%field_rj\\_%'")
    for t in rows.TABLES:
        q.append("DROP TABLE IF EXISTS `%s`" % t)
    q.append("DELETE FROM key_value WHERE collection='entity.storage_schema.sql' AND name LIKE 'node.field_schema_data.field_rj\\_%'")
    q.append("DELETE FROM key_value WHERE collection LIKE 'config.entity.key_store.%' AND "
             "(CAST(value AS CHAR) LIKE '%rjourney%' OR CAST(value AS CHAR) LIKE '%field_rj\\_%')")
    if rows.sql("SHOW TABLES LIKE 'key_value_expire'"):
        q.append("DELETE FROM key_value_expire WHERE collection='tempstore.private.field_ui' AND name LIKE '%:node:field_rj\\_%'")
    base_tags = set(base["cachetags"])
    now = {r[0] for r in rows.sql("SELECT tag FROM cachetags")}
    new_tags = [t for t in sorted(now - base_tags)
                if "rjourney" in t or "field_rj_" in t or t in JOURNEY_TAGS]
    print("new journey cachetags (kept):", new_tags)
    wid = base["counts"]["max_wid"]
    q.append("DELETE FROM watchdog WHERE wid > %d AND type = 'node' AND CAST(variables AS CHAR) LIKE '%%R Journey%%'" % wid)
    for (t,) in rows.sql("SELECT table_name FROM information_schema.tables WHERE table_schema='db' AND table_name LIKE 'cache\\_%'"):
        q.append("DELETE FROM `%s` WHERE serialized = 2" % t)
    for s in q:
        print(s)
        if not dry:
            rows.sql(s)
    if not dry and base["counts"].get("key_value_expire") == 0 and rows.sql("SHOW TABLES LIKE 'key_value_expire'"):
        left = rows.sql("SELECT collection, name FROM key_value_expire")
        if left:
            print("key_value_expire kept, rows of others:", left)
        else:
            print("DROP TABLE key_value_expire (created by the journey)")
            rows.sql("DROP TABLE key_value_expire")
    c = rows.counts()
    print("baseline", json.dumps(base["counts"]))
    print("now     ", json.dumps(c))
    left = rows.dump(wid)
    print("left: config", sorted(left["config"]), "tables", sorted(left["tables"]),
          "key_value", sorted(k for k in left["key_value"] if not k.startswith("entity.definitions")),
          "bundle map / installed entries", {k: sorted(v) for k, v in left["key_value"].items() if k.startswith("entity.definitions")},
          "tempstore", left["tempstore"])


if __name__ == "__main__":
    main()
