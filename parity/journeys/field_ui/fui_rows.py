"""Dump what the Field UI journey writes on the reference database.

python3 -I rows.py <out.json> [<baseline.json>]

- config: node.type.rjourney, field.storage.node.field_rj_*, field.field.node.rjourney.*,
  core.entity_(form|view)_display.node.rjourney.*, core.base_field_override.node.rjourney.*
  (unserialized)
- tables: SHOW CREATE TABLE of the dedicated field tables (sql_mode '')
- key_value: entity.storage_schema.sql node.field_schema_data.field_rj_*,
  entity.definitions.bundle_field_map node (the field_rj_* entries),
  entity.definitions.installed node.field_storage_definitions (the field_rj_* entries),
  config.entity.key_store.* rows that name rjourney/field_rj, state rows naming field_rj
- key_value_expire: tempstore.private.field_ui rows (names only)
- cachetags: all rows (the compare script diffs against the previous step)
- watchdog: rows after the baseline wid (type, message, variables)
- counts: the baseline counts
"""
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from phpser import unserialize  # noqa: E402

DB = os.environ.get("FUI_DB_CONTAINER", "ddev-rupal-ref-db")
# A scratch database (for example std_php, std_rust of the standard install).
DB_NAME = os.environ.get("FUI_DB_NAME", "db")
DB_USER = os.environ.get("FUI_DB_USER", "db")
FIELDS = ("field_rj_text", "field_rj_int")
TABLES = [p + f for f in FIELDS for p in ("node__", "node_revision__")]


def sql(query):
    out = subprocess.run(
        ["docker", "exec", DB, "mysql", "-u" + DB_USER, "-p" + DB_USER, DB_NAME, "-N", "-B", "-e", query],
        capture_output=True, check=True,
    ).stdout.decode()
    return [line.split("\t") for line in out.splitlines() if line]


def unhex(h):
    return bytes.fromhex(h) if h != "NULL" else b""


def has_table(name):
    """A fresh install has no `cachetags` or `sessions` table yet (created on first use)."""
    return bool(sql("SHOW TABLES LIKE '%s'" % name))


def counts():
    lazy = {t: ("SELECT COUNT(*) FROM %s" % t if has_table(t) else "SELECT 0") for t in ("cachetags", "sessions")}
    q = ("SELECT 'config',COUNT(*) FROM config UNION ALL SELECT 'key_value',COUNT(*) FROM key_value "
         "UNION ALL SELECT 'cachetags',(" + lazy["cachetags"] + ") UNION ALL "
         "SELECT 'tables',COUNT(*) FROM information_schema.tables WHERE table_schema='" + DB_NAME + "' UNION ALL "
         "SELECT 'watchdog',COUNT(*) FROM watchdog UNION ALL SELECT 'sessions',(" + lazy["sessions"] + ") UNION ALL "
         "SELECT 'max_wid',COALESCE(MAX(wid), 0) FROM watchdog UNION ALL "
         "SELECT 'key_value_expire',COUNT(*) FROM information_schema.tables WHERE table_schema='" + DB_NAME + "' AND table_name='key_value_expire'")
    return {k: int(v) for k, v in sql(q)}


def dump(baseline_wid):
    out = {"config": {}, "tables": {}, "key_value": {}, "cachetags": {}, "watchdog": [], "tempstore": []}
    for name, data in sql(
        "SELECT name, HEX(data) FROM config WHERE collection='' AND (name LIKE '%rjourney%' "
        "OR name LIKE 'field.storage.node.field_rj_%')"
    ):
        out["config"][name] = unserialize(unhex(data))
    existing = {r[0] for r in sql("SHOW TABLES LIKE 'node%field_rj_%'")}
    for t in TABLES:
        if t in existing:
            r = sql("SET SESSION sql_mode=''; SHOW CREATE TABLE `%s`" % t)
            out["tables"][t] = r[0][1].replace("\\n", "\n")
    kv = out["key_value"]
    for coll, name, value in sql(
        "SELECT collection, name, HEX(value) FROM key_value WHERE "
        "(collection='entity.storage_schema.sql' AND name LIKE 'node.field_schema_data.field_rj_%') OR "
        "(collection='entity.definitions.bundle_field_map' AND name='node') OR "
        "(collection='entity.definitions.installed' AND name='node.field_storage_definitions') OR "
        "(collection LIKE 'config.entity.key_store.%' AND (CAST(value AS CHAR) LIKE '%rjourney%' OR CAST(value AS CHAR) LIKE '%field_rj_%')) OR "
        "(collection='state' AND (name LIKE '%field_rj%' OR name LIKE 'field.%deleted%' OR CAST(value AS CHAR) LIKE '%field_rj_%'))"
    ):
        raw = unhex(value)
        try:
            v = unserialize(raw)
        except Exception:  # noqa: BLE001 - Rupal JSON rows
            try:
                v = {"__json": json.loads(raw)}
            except Exception:  # noqa: BLE001
                v = {"__raw": raw.decode("utf-8", "replace")}
        if coll == "entity.definitions.bundle_field_map":
            v = {k: x for k, x in v.items() if k in FIELDS}
        if coll == "entity.definitions.installed":
            v = {k: x for k, x in v.items() if k in FIELDS}
        kv["%s|%s" % (coll, name)] = v
    if sql("SHOW TABLES LIKE 'key_value_expire'"):
        out["tempstore"] = [r[0] + "|" + r[1] for r in sql(
            "SELECT collection, name FROM key_value_expire WHERE collection LIKE 'tempstore.private.field_ui%'")]
    for tag, inv in (sql("SELECT tag, invalidations FROM cachetags") if has_table("cachetags") else []):
        out["cachetags"][tag] = int(inv)
    for wid, typ, msg, var in sql(
        "SELECT wid, type, message, HEX(variables) FROM watchdog WHERE wid > %d ORDER BY wid" % baseline_wid
    ):
        try:
            v = unserialize(unhex(var))
        except Exception:  # noqa: BLE001
            v = None
        out["watchdog"].append({"wid": int(wid), "type": typ, "message": msg, "variables": v})
    out["counts"] = counts()
    return out


if __name__ == "__main__":
    base = {}
    if len(sys.argv) > 2:
        with open(sys.argv[2]) as f:
            base = json.load(f)
    d = dump(base.get("counts", {}).get("max_wid", 0))
    with open(sys.argv[1], "w") as f:
        json.dump(d, f, indent=1, sort_keys=True)
    print(json.dumps(d["counts"]), len(d["config"]), "config", len(d["tables"]), "tables")
