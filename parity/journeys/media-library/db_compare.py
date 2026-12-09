"""Compare the database rows of the nodes that journey.js saved on each side.

Usage: python3 -I db_compare.py <php nid> <rupal nid>

Tables: node, node_field_data, node_revision, node_field_revision, the
field tables of the article (field_media, body, field_tags, field_image,
comment), comment_entity_statistics, taxonomy_index, node_access, history,
file_usage of the node, and the `content` watchdog row of the save. Masked:
nid, vid, uuid, times (created, changed, revision_timestamp, timestamp,
last_comment_timestamp), the title suffix (php/rupal), and in watchdog wid,
hostname, referer, location, timestamp and the node link. Prints `n/n
equal` and exits 1 on a difference.
"""

import os
import re
import subprocess
import sys

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
DB = HOST.replace("-", "_")
php_nid, rupal_nid = sys.argv[1], sys.argv[2]


def sql(query):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-B", DB, "-e", query],
        capture_output=True, text=True, check=True,
    ).stdout
    lines = out.splitlines()
    if not lines:
        return []
    head = lines[0].split("\t")
    return [dict(zip(head, line.split("\t"))) for line in lines[1:]]


TIME = {"created", "changed", "revision_timestamp", "timestamp", "last_comment_timestamp"}


def mask(rows, nid, side):
    out = []
    for r in rows:
        m = {}
        for k, v in r.items():
            if k in ("nid", "entity_id", "id") and v == nid:
                v = "NID"
            elif k in ("vid", "revision_id"):
                v = "VID"
            elif k == "uuid":
                v = "UUID"
            elif k in TIME:
                v = "TIME"
            elif isinstance(v, str):
                v = v.replace(f"ML journey {side}", "ML journey X")
            m[k] = v
        out.append(m)
    return out


def node_rows(nid, side):
    tables = {
        "node": f"SELECT * FROM node WHERE nid = {nid}",
        "node_field_data": f"SELECT * FROM node_field_data WHERE nid = {nid}",
        "node_revision": f"SELECT * FROM node_revision WHERE nid = {nid}",
        "node_field_revision": f"SELECT * FROM node_field_revision WHERE nid = {nid}",
        "comment_entity_statistics": f"SELECT * FROM comment_entity_statistics WHERE entity_id = {nid} AND entity_type = 'node'",
        "taxonomy_index": f"SELECT * FROM taxonomy_index WHERE nid = {nid}",
        "node_access": f"SELECT * FROM node_access WHERE nid = {nid}",
        "history": f"SELECT * FROM history WHERE nid = {nid}",
        "file_usage": f"SELECT * FROM file_usage WHERE type = 'node' AND id = {nid}",
    }
    for t in ["field_media", "body", "field_tags", "field_image", "comment"]:
        for prefix in ["node__", "node_revision__"]:
            name = prefix + t
            if sql(f"SHOW TABLES LIKE '{name}'"):
                tables[name] = f"SELECT * FROM {name} WHERE entity_id = {nid}"
    rows = {
        t: mask(sql(q), nid, side)
        for t, q in tables.items()
        if sql(f"SHOW TABLES LIKE '{t}'")
    }
    wd = sql(
        "SELECT type, message, variables, severity, link, uid FROM watchdog "
        f"WHERE type = 'content' AND link LIKE '%\"/node/{nid}\"%' ORDER BY wid"
    )
    for r in wd:
        r["variables"] = re.sub(r's:\d+:"ML journey \w+"', 's:N:"ML journey X"', r["variables"])
        r["link"] = r["link"].replace(f"/node/{nid}", "/node/NID")
    rows["watchdog"] = wd
    return rows


php = node_rows(php_nid, "php")
rupal = node_rows(rupal_nid, "rupal")
equal = 0
for t in php:
    if php[t] == rupal[t]:
        equal += 1
        print(f"{t}: equal ({len(php[t])} rows)")
    else:
        print(f"{t}: DIFFERENT\n  php:   {php[t]}\n  rupal: {rupal[t]}")
print(f"{equal}/{len(php)} tables equal")
sys.exit(0 if equal == len(php) else 1)
