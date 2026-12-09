"""Row dumps for the user journeys.

Usage (as root, `python3 -I`):
  rows.py users <uid,...> [--mask-pass]  users_field_data + user__roles rows of the users
  rows.py flood [after fid]          flood rows (event, identifier with IPs masked, timestamp, expiration)
  rows.py log <after wid>            watchdog rows of type user after a wid (type, message, variables, severity, uid, location path)
  rows.py maxwid                     max(wid)
  rows.py maxfid / delete-flood <fid>  max(fid); delete the flood rows after it
  rows.py restore <dump.json>        writes back the users_field_data values of a users dump
  rows.py reset-temp <uid>           sets login = access = 0 of a temporary user and deletes its entity cache item
Output is JSON on stdout.
"""
import json
import re
import subprocess
import sys


def mysql(sql):
    out = subprocess.run(
        ["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev mysql -N -B -e %s" % shq(sql)],
        check=True, capture_output=True, text=True,
    ).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def shq(s):
    return "'" + s.replace("'", "'\\''") + "'"


def main():
    cmd = sys.argv[1]
    if cmd == "users":
        ids = ",".join(str(int(u)) for u in sys.argv[2].split(","))
        cols = ("uid,langcode,preferred_langcode,preferred_admin_langcode,name,pass,mail,timezone,"
                "status,created,changed,access,login,init,default_langcode")
        rows = mysql("SELECT %s FROM users_field_data WHERE uid IN (%s) ORDER BY uid" % (cols, ids))
        roles = mysql("SELECT entity_id, roles_target_id FROM user__roles WHERE entity_id IN (%s) ORDER BY entity_id, delta" % ids)
        users = mysql("SELECT uid, uuid, langcode FROM users WHERE uid IN (%s) ORDER BY uid" % ids)
        out = {"users_field_data": [dict(zip(cols.split(","), r)) for r in rows],
               "user__roles": roles, "users": users}
        if len(sys.argv) > 3 and sys.argv[3] == "--mask-pass":
            # A new hash has a random salt: keep the algorithm and its options.
            for r in out["users_field_data"]:
                r["pass"] = "$".join(r["pass"].split("$")[:4]) + "$SALT$HASH"
    elif cmd == "flood":
        after = int(sys.argv[2]) if len(sys.argv) > 2 else 0
        rows = mysql("SELECT event, identifier, timestamp, expiration FROM flood WHERE fid > %d ORDER BY fid" % after)
        # The client IP differs (Rupal: 127.0.0.1, PHP: the DDEV router).
        out = [[r[0], re.sub(r"^[0-9a-f.:]+$", "IP", r[1]) if "." in r[1] or ":" in r[1] else r[1], r[2], r[3]] for r in rows]
    elif cmd == "log":
        rows = mysql("SELECT type, message, variables, severity, uid, location FROM watchdog "
                     "WHERE wid > %d AND type = 'user' ORDER BY wid" % int(sys.argv[2]))
        out = [[r[0], r[1], r[2], r[3], r[4], re.sub(r"^https?://[^/]+", "", r[5])] for r in rows]
    elif cmd == "maxfid":
        out = int(mysql("SELECT COALESCE(MAX(fid), 0) FROM flood")[0][0])
    elif cmd == "delete-flood":
        mysql("DELETE FROM flood WHERE fid > %d" % int(sys.argv[2]))
        out = "deleted flood rows after fid %d" % int(sys.argv[2])
    elif cmd == "maxwid":
        out = int(mysql("SELECT MAX(wid) FROM watchdog")[0][0])
    elif cmd == "restore":
        # Writes back the users_field_data values of a `users` dump (and deletes the
        # entity cache items); user__roles must be unchanged.
        dump = json.load(open(sys.argv[2]))
        for r in dump["users_field_data"]:
            uid = int(r["uid"])
            sets = ", ".join(
                "%s = %s" % (c, "NULL" if r[c] == "NULL" else "'" + r[c].replace("\\", "\\\\").replace("'", "''") + "'")
                for c in ("name", "pass", "mail", "timezone", "status", "changed", "access", "login", "init"))
            mysql("UPDATE users_field_data SET %s WHERE uid = %d; DELETE FROM cache_entity WHERE cid = 'values:user:%d'" % (sets, uid, uid))
        out = "restored %d users" % len(dump["users_field_data"])
    elif cmd == "new-user":
        # The rows of a user made by a journey (name must start with "ureset-"), without the
        # values that differ by run: uid, uuid, the password salt and hash.
        name = sys.argv[2]
        if not name.startswith("ureset-"):
            raise SystemExit("refusing a name without the ureset- prefix")
        rows = mysql("SELECT uid FROM users_field_data WHERE name = '%s'" % name)
        if not rows:
            out = None
        else:
            uid = int(rows[0][0])
            cols = ("langcode,preferred_langcode,preferred_admin_langcode,name,pass,mail,timezone,"
                    "status,created,changed,access,login,init,default_langcode")
            r = dict(zip(cols.split(","), mysql("SELECT %s FROM users_field_data WHERE uid = %d" % (cols, uid))[0]))
            r["pass"] = "$".join(r["pass"].split("$")[:4]) + "$SALT$HASH"
            users = mysql("SELECT langcode, LENGTH(uuid) FROM users WHERE uid = %d" % uid)
            roles = mysql("SELECT bundle, deleted, langcode, delta, roles_target_id FROM user__roles WHERE entity_id = %d" % uid)
            out = {"uid": uid, "users_field_data": r, "users": users, "user__roles": roles}
    elif cmd == "delete-user":
        # Deletes a journey user by uid (name must start with "ureset-") with all its rows.
        uid = int(sys.argv[2])
        rows = mysql("SELECT name FROM users_field_data WHERE uid = %d" % uid)
        if uid <= 1 or not rows or not rows[0][0].startswith("ureset-"):
            raise SystemExit("refusing to delete uid %d" % uid)
        mysql("DELETE FROM user__roles WHERE entity_id = %d; DELETE FROM users_field_data WHERE uid = %d; "
              "DELETE FROM users WHERE uid = %d; DELETE FROM sessions WHERE uid = %d; "
              "DELETE FROM cache_entity WHERE cid = 'values:user:%d'" % (uid, uid, uid, uid, uid))
        out = "deleted user %d" % uid
    elif cmd == "reset-temp":
        uid = int(sys.argv[2])
        if uid <= 1:
            raise SystemExit("refusing to reset uid %d" % uid)
        mysql("UPDATE users_field_data SET login = 0, access = 0 WHERE uid = %d; "
              "DELETE FROM cache_entity WHERE cid = 'values:user:%d'" % (uid, uid))
        out = "reset %d" % uid
    else:
        raise SystemExit(__doc__)
    json.dump(out, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
