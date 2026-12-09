"""Row dumps and cleanup for the file upload journey.

Usage (as root, `python3 -I`):
  rows.py rupal-cache                    deletes Rupal's cache rows (serialized = 2, `rupal:` cids)
  rows.py maxfid                         max(fid) of file_managed
  rows.py counts                         row counts of the tables the journey can touch, max ids
  rows.py files <after fid> <uid>        file_managed rows after a fid (fid, uuid, uri masked), their
                                         file_usage rows, user__user_picture of the user, sha256 of each file
  rows.py users <uid>                    users_field_data row (timezone, changed) of a user
  rows.py cleanup <after fid> <uid>      deletes the journey's files: file rows after the fid (only
                                         `upl-` file names), their usage rows, the user's picture rows,
                                         the files on disk and their image style derivatives (by exact path)
Output is JSON on stdout.
"""
import hashlib
import json
import os
import subprocess
import sys

FILES = "/home/dev/rupal-ref/web/sites/default/files"
STYLES = ("thumbnail", "medium", "large", "wide")


def mysql(sql):
    out = subprocess.run(
        ["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev mysql -N -B -e %s" % shq(sql)],
        check=True, capture_output=True, text=True,
    ).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def shq(s):
    return "'" + s.replace("'", "'\\''") + "'"


def local(uri):
    if not uri.startswith("public://"):
        raise SystemExit("not a public uri: %s" % uri)
    path = os.path.normpath(os.path.join(FILES, uri[len("public://"):]))
    if not path.startswith(FILES + "/"):
        raise SystemExit("outside the files directory: %s" % uri)
    return path


def sha(path):
    try:
        return hashlib.sha256(open(path, "rb").read()).hexdigest()
    except OSError:
        return None


def journey_files(after):
    cols = "fid,uuid,langcode,uid,filename,uri,filemime,filesize,status,created,changed"
    rows = mysql("SELECT %s FROM file_managed WHERE fid > %d ORDER BY fid" % (cols, after))
    return [dict(zip(cols.split(","), r)) for r in rows]


def main():
    cmd = sys.argv[1]
    if cmd == "counts":
        out = {}
        for t in ("file_managed", "file_usage", "user__user_picture", "node__field_image", "users_field_data",
                  "sessions", "watchdog", "cachetags", "config"):
            out[t] = int(mysql("SELECT COUNT(*) FROM %s" % t)[0][0])
        out["max_fid"] = int(mysql("SELECT COALESCE(MAX(fid), 0) FROM file_managed")[0][0])
        out["max_wid"] = int(mysql("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0])
        out["rupal_cache_rows"] = sum(
            int(mysql("SELECT COUNT(*) FROM %s WHERE serialized = 2 OR cid LIKE 'rupal:%%'" % t)[0][0])
            for (t,) in mysql("SHOW TABLES LIKE 'cache%'") if t != "cachetags")
        out["pictures"] = sorted(os.listdir(os.path.join(FILES, "pictures", "2026-01"))) \
            if os.path.isdir(os.path.join(FILES, "pictures", "2026-01")) else None
    elif cmd == "files":
        after, uid = int(sys.argv[2]), int(sys.argv[3])
        files = journey_files(after)
        fids = [int(f["fid"]) for f in files]
        usage = mysql("SELECT fid, module, type, id, count FROM file_usage WHERE fid IN (%s) ORDER BY fid, type, id"
                      % ",".join(map(str, fids))) if fids else []
        pic = mysql("SELECT bundle, deleted, entity_id, revision_id, langcode, delta, user_picture_target_id, "
                    "user_picture_alt, user_picture_title, user_picture_width, user_picture_height "
                    "FROM user__user_picture WHERE entity_id = %d ORDER BY delta" % uid)
        # The journey's ids differ by side (auto increment): number them in order.
        rank = {f["fid"]: "FID%d" % (i + 1) for i, f in enumerate(files)}
        for f in files:
            f["sha256"] = sha(local(f["uri"]))
            f["fid"] = rank[f["fid"]]
            f["uuid"] = "UUID" if len(f["uuid"]) == 36 else f["uuid"]
        for u in usage:
            u[0] = rank.get(u[0], u[0])
        for p in pic:
            p[6] = rank.get(p[6], "OTHER")
        out = {"file_managed": files, "file_usage": usage, "user__user_picture": pic}
    elif cmd == "rupal-cache":
        # Rupal's cache rows; never cachetags.
        out = {}
        for (t,) in mysql("SHOW TABLES LIKE 'cache%'"):
            if t == "cachetags":
                continue
            n = int(mysql("SELECT COUNT(*) FROM %s WHERE serialized = 2 OR cid LIKE 'rupal:%%'" % t)[0][0])
            if n:
                mysql("DELETE FROM %s WHERE serialized = 2 OR cid LIKE 'rupal:%%'" % t)
                out[t] = n
    elif cmd == "maxfid":
        out = int(mysql("SELECT COALESCE(MAX(fid), 0) FROM file_managed")[0][0])
    elif cmd == "users":
        uid = int(sys.argv[2])
        out = mysql("SELECT uid, name, mail, timezone, status, changed FROM users_field_data WHERE uid = %d" % uid)
    elif cmd == "cleanup":
        after, uid = int(sys.argv[2]), int(sys.argv[3])
        files = journey_files(after)
        removed = []
        for f in files:
            if not f["filename"].startswith("upl-"):
                raise SystemExit("refusing to delete fid %s (%s)" % (f["fid"], f["filename"]))
        for f in files:
            path = local(f["uri"])
            target = f["uri"][len("public://"):]
            for p in [path] + [os.path.join(FILES, "styles", s, "public", target) for s in STYLES] \
                    + [os.path.join(FILES, "styles", s, "public", target + ext) for s in STYLES for ext in (".webp", ".avif")]:
                if os.path.isfile(p):
                    os.remove(p)
                    removed.append(p)
            fid = int(f["fid"])
            mysql("DELETE FROM file_usage WHERE fid = %d; DELETE FROM file_managed WHERE fid = %d; "
                  "DELETE FROM user__user_picture WHERE user_picture_target_id = %d; "
                  "DELETE FROM cache_entity WHERE cid IN ('values:file:%d', 'values:user:%d')" % (fid, fid, fid, fid, uid))
        out = {"deleted_fids": [f["fid"] for f in files], "removed_paths": removed}
    else:
        raise SystemExit(__doc__)
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
