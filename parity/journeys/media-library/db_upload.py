"""Database rows of upload.js.

Usage:
  python3 -I db_upload.py baseline                      -> prints the max watchdog wid
  python3 -I db_upload.py snapshot <side> <nid> <wid>   -> JSON on stdout
  python3 -I db_upload.py compare <php.json> <rupal.json>
  python3 -I db_upload.py delete <nid>                  -> deletes the node, its media and file

The snapshot holds the rows of the node that the journey saved, of the media
item it references (media, media_field_data, media_revision,
media_field_revision, the source field tables of the image, document or
remote video type) and of that media's source file or, for a remote video,
its downloaded thumbnail (file_managed, file_usage with the thumbnail's
usage), plus the watchdog rows written after <wid>
(not `access denied`: the logout redirects to the scratch site's front
page, a 403, and Rupal does not port `ExceptionLoggingSubscriber::on403()`).
Masked: nid, mid, fid, vid, uuid, times, the side name in titles, names,
URIs, file names and alt texts, and in watchdog wid, hostname, referer,
location and timestamp. The two sides run one after the other on the
scratch site; `delete` removes the first side's entities through drush so
the second side's media library shows the same items (the library view
lists all media). `compare` prints `n/n equal` and exits 1 on a difference.
"""

import json
import os
import re
import subprocess
import sys

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
DB = HOST.replace("-", "_")
# The source field of core's media types.
SOURCE = {
    "image": "field_media_image",
    "document": "field_media_document",
    "remote_video": "field_media_oembed_video",
}


def source_file(mid):
    """The source field of the media item and its file: the source file, or
    for a remote video the downloaded thumbnail."""
    field = SOURCE[one(f"SELECT bundle FROM media WHERE mid = {mid}")]
    if field == "field_media_oembed_video":
        return field, one(f"SELECT thumbnail__target_id FROM media_field_data WHERE mid = {mid}")
    return field, one(f"SELECT {field}_target_id FROM media__{field} WHERE entity_id = {mid}")

TIME = {"created", "changed", "revision_created", "revision_timestamp", "timestamp"}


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


def one(query):
    rows = sql(query)
    return next(iter(rows[0].values())) if rows else None


def mask(rows, side, ids):
    out = []
    for r in rows:
        m = {}
        for k, v in r.items():
            if k == "uuid":
                v = "UUID"
            elif k in TIME:
                v = "TIME"
            elif k in ("vid", "revision_id") and v in ids.get("vid", ()):
                v = "VID"
            elif isinstance(v, str):
                for name, values in ids.items():
                    if name != "vid" and v in values and k in ("nid", "mid", "fid", "id", "entity_id", "target_id", "field_media_target_id", "thumbnail__target_id", "field_media_image_target_id", "field_media_document_target_id"):
                        v = name.upper()
                v = re.sub(rf"(upload-|Alt |ML upload ){side}", r"\1SIDE", v)
            m[k] = v
        out.append(m)
    return out


def snapshot(side, nid, wid):
    mid = one(f"SELECT field_media_target_id FROM node__field_media WHERE entity_id = {nid} AND delta = 0")
    field, fid = source_file(mid)
    vids = {r["vid"] for r in sql(f"SELECT vid FROM node_revision WHERE nid = {nid} UNION SELECT vid FROM media_revision WHERE mid = {mid}")}
    ids = {"nid": {nid}, "mid": {mid}, "fid": {fid}, "vid": vids}
    tables = {
        "node_field_data": f"SELECT * FROM node_field_data WHERE nid = {nid}",
        "node__field_media": f"SELECT * FROM node__field_media WHERE entity_id = {nid}",
        "node_revision__field_media": f"SELECT * FROM node_revision__field_media WHERE entity_id = {nid}",
        "media": f"SELECT * FROM media WHERE mid = {mid}",
        "media_field_data": f"SELECT * FROM media_field_data WHERE mid = {mid}",
        "media_revision": f"SELECT * FROM media_revision WHERE mid = {mid}",
        "media_field_revision": f"SELECT * FROM media_field_revision WHERE mid = {mid}",
        "media__source": f"SELECT * FROM media__{field} WHERE entity_id = {mid}",
        "media_revision__source": f"SELECT * FROM media_revision__{field} WHERE entity_id = {mid}",
        "file_managed": f"SELECT * FROM file_managed WHERE fid = {fid}",
        # The source file's usages and the media item's (its thumbnail: the
        # image, or a shared icon file of a document).
        "file_usage": f"SELECT * FROM file_usage WHERE fid = {fid} OR (type = 'media' AND id = {mid}) ORDER BY fid, type, id",
    }
    rows = {t: mask(sql(q), side, ids) for t, q in tables.items()}
    wd = sql(
        "SELECT type, message, variables, severity, link, uid FROM watchdog "
        f"WHERE wid > {wid} AND type NOT IN ('php', 'cron', 'access denied') ORDER BY wid"
    )
    for r in wd:
        r["variables"] = re.sub(rf's:\d+:"ML upload {side}"', 's:N:"ML upload SIDE"', r["variables"])
        r["link"] = r["link"].replace(f"/node/{nid}", "/node/NID")
    rows["watchdog"] = wd
    return rows


def compare(a, b):
    php, rupal = json.load(open(a, encoding="utf-8")), json.load(open(b, encoding="utf-8"))
    equal = 0
    for t in php:
        if php[t] == rupal.get(t):
            equal += 1
            print(f"{t}: equal ({len(php[t])} rows)")
        else:
            print(f"{t}: DIFFERENT\n  php:   {php[t]}\n  rupal: {rupal.get(t)}")
    print(f"{equal}/{len(php)} tables equal")
    return equal == len(php)


def delete(nid):
    mid = one(f"SELECT field_media_target_id FROM node__field_media WHERE entity_id = {nid} AND delta = 0")
    field, fid = source_file(mid)
    code = (
        "$m = \\Drupal::entityTypeManager();"
        f'$m->getStorage("node")->load({int(nid)})?->delete();'
        f'$m->getStorage("media")->load({int(mid)})?->delete();'
        f'$m->getStorage("file")->load({int(fid)})?->delete();'
    )
    subprocess.run(
        ["su", "-", "dev", "-c", f"cd ~/rupal-ref && ddev drush --uri=http://{HOST} php:eval '{code}'"],
        check=True,
    )


cmd = sys.argv[1]
if cmd == "baseline":
    print(one("SELECT COALESCE(MAX(wid), 0) FROM watchdog"))
elif cmd == "snapshot":
    print(json.dumps(snapshot(sys.argv[2], sys.argv[3], sys.argv[4]), indent=1, sort_keys=True))
elif cmd == "compare":
    sys.exit(0 if compare(sys.argv[2], sys.argv[3]) else 1)
elif cmd == "delete":
    delete(sys.argv[2])
