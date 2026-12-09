"""Visitor self-registration on PHP and Rupal.

Runs the cases of `crates/rupal-cli/tests/user_register.rs` over HTTP on a
scratch site (never the shared `db`) and writes one JSON file per side:
the form fields, the responses, the status messages, the rows
(`users`, `users_field_data`, `user__roles`, `sessions`), the `user` log rows
and the mails of the test mail collector.

Usage (as root, `python3 -I`):
  journey.py php <out.json>
  journey.py rupal <out.json> <rupal binary> <port>
  journey.py compare <php.json> <rupal.json>

Setup and cleanup: README.md in this folder.
"""
import json
import os
import re
import signal
import subprocess
import sys
import time

import requests

SITE = "ureg-scratch"
DB = "ureg_scratch"
DOCROOT = "/home/dev/rupal-ref/web"
SETTINGS = DOCROOT + "/sites/" + SITE + "/settings.php"

# name, user.settings:register, verify_mail, posted values (None: GET only)
CASES = [
    ("admin_only", "admin_only", True, None),
    ("visitors_noverify", "visitors", False,
     {"mail": "reg-a@example.com", "name": "reg-a", "pass[pass1]": "reg-pass-1", "pass[pass2]": "reg-pass-1"}),
    ("visitors_verify", "visitors", True, {"mail": "reg-b@example.com", "name": "reg-b"}),
    ("approval_verify", "visitors_admin_approval", True, {"mail": "reg-c@example.com", "name": "reg-c"}),
    ("approval_noverify", "visitors_admin_approval", False,
     {"mail": "reg-d@example.com", "name": "reg-d", "pass[pass1]": "reg-pass-4", "pass[pass2]": "reg-pass-4"}),
    ("taken", "visitors", False,
     {"mail": "ADMIN@example.com", "name": "Admin", "pass[pass1]": "x1", "pass[pass2]": "x1"}),
    ("invalid", "visitors", False,
     {"mail": "not-a-mail", "name": "bad<name>", "pass[pass1]": "x1", "pass[pass2]": "x2"}),
    # The installer's `Etc/UTC` (the hidden time zone's value) is not an allowed zone.
    ("etc_utc", "visitors", False,
     {"mail": "reg-z@example.com", "name": "reg-z", "pass[pass1]": "x1", "pass[pass2]": "x1"}),
]
NAMES = ["reg-a", "reg-b", "reg-c", "reg-d", "reg-z"]


def mysql(sql):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", DB, "-N", "-B", "-e", sql],
        check=True, capture_output=True, text=True,
    ).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def drush(*args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (SITE, " ".join(shq(a) for a in args))
    return subprocess.run(["su", "-", "dev", "-c", cmd], check=True, capture_output=True, text=True).stdout


def shq(s):
    return "'" + s.replace("'", "'\\''") + "'"


def web_port():
    out = subprocess.run(["docker", "port", "ddev-rupal-ref-web", "80/tcp"], check=True,
                         capture_output=True, text=True).stdout
    return out.strip().splitlines()[0].rsplit(":", 1)[1]


def configure(case):
    name, register, verify = case[0], case[1], case[2]
    drush("cset", "system.date", "timezone.default", "Etc/UTC" if name == "etc_utc" else "UTC", "-y")
    drush("cset", "user.settings", "register", register, "-y")
    drush("cset", "user.settings", "verify_mail", "1" if verify else "0", "--input-format=yaml", "-y")
    mysql("DELETE FROM key_value WHERE collection = 'state' AND name = 'system.test_mail_collector'")
    drush("cr")


def messages(html):
    """The status and error messages of a page (Olivero's markup on both sides)."""
    out = []
    for m in re.finditer(r'<div class="messages__content">\s*(.*?)\s*</div>', html, re.S):
        content = m.group(1)
        items = re.findall(r'<li class="messages__item">(.*?)</li>', content, re.S)
        for text in items or [content]:
            out.append(re.sub(r"\s+", " ", text.strip()))
    return out


def form_fields(html):
    form = re.search(r'<form[^>]*id="user-register-form".*?</form>', html, re.S)
    if not form:
        return None
    names = re.findall(r'<(?:input|select|textarea)[^>]*\sname="([^"]*)"', form.group(0))
    return sorted(set(names))


def hidden(html, name):
    m = re.search(r'<input[^>]*name="%s"[^>]*value="([^"]*)"' % re.escape(name), html)
    return m.group(1).replace("&amp;", "&") if m else None


def mails():
    # `-r`: the value as stored (batch mode escapes newlines and backslashes).
    raw = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", DB, "-N", "-B", "-r", "-e",
         "SELECT value FROM key_value WHERE collection = 'state' AND name = 'system.test_mail_collector'"],
        check=True, capture_output=True, text=True,
    ).stdout.rstrip("\n")
    if not raw:
        return []
    if raw.startswith("[") or raw.startswith("{"):
        data = json.loads(raw)
    else:
        data = json.loads(drush("php:eval",
                                "echo json_encode(\\Drupal::state()->get('system.test_mail_collector'));"))
    keep = ["id", "module", "key", "to", "from", "reply-to", "langcode", "send", "subject", "body", "headers"]
    return [{k: m.get(k) for k in keep} for m in data]


def user_rows(name):
    cols = ("uid,langcode,preferred_langcode,preferred_admin_langcode,name,pass,mail,timezone,"
            "status,created,changed,access,login,init,default_langcode")
    rows = mysql("SELECT %s FROM users_field_data WHERE name = '%s'" % (cols, name))
    if not rows:
        return None
    row = dict(zip(cols.split(","), rows[0]))
    uid = row["uid"]
    return {
        "users_field_data": row,
        "users": mysql("SELECT uid, uuid, langcode FROM users WHERE uid = %s" % uid),
        "user__roles": mysql("SELECT roles_target_id FROM user__roles WHERE entity_id = %s" % uid),
        "sessions": sessions(uid),
    }


def sessions(uid):
    """The session rows of a user (PHP creates `sessions` with the first session)."""
    if not mysql("SHOW TABLES LIKE 'sessions'"):
        return 0
    return int(mysql("SELECT COUNT(*) FROM sessions WHERE uid = %s" % uid)[0][0])


def log_rows(after):
    rows = mysql("SELECT type, message, variables, severity, link, uid, location, referer, hostname, timestamp "
                 "FROM watchdog WHERE wid > %d AND type = 'user' ORDER BY wid" % after)
    keys = ["type", "message", "variables", "severity", "link", "uid", "location", "referer", "hostname",
            "timestamp"]
    return [dict(zip(keys, r)) for r in rows]


def run_case(base, case):
    name, register, verify, values = case
    s = requests.Session()
    s.trust_env = False
    headers = {"Host": SITE}
    out = {"case": name, "register": register, "verify_mail": verify}
    wid = int(mysql("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0])
    page = s.get(base + "/user/register", headers=headers, allow_redirects=False)
    out["get_status"] = page.status_code
    if values is None or page.status_code != 200:
        return out
    out["form_fields"] = form_fields(page.text)
    post = {k: hidden(page.text, k) for k in ("form_build_id", "form_token", "form_id") if hidden(page.text, k)}
    post.update(values)
    post["op"] = "Create new account"
    r = s.post(base + "/user/register", data=post, headers=headers, allow_redirects=False)
    out["post_status"] = r.status_code
    out["location"] = re.sub(r"^https?://[^/]+", "", r.headers.get("Location", ""))
    out["post_messages"] = messages(r.text) if r.status_code == 200 else []
    if r.status_code in (302, 303):
        front = s.get(base + "/", headers=headers, allow_redirects=False)
        out["front_messages"] = messages(front.text)
        out["front_logged_in"] = "/user/logout" in front.text
    out["user"] = user_rows(values["name"]) if r.status_code in (302, 303) else None
    out["users_count"] = int(mysql("SELECT COUNT(*) FROM users")[0][0])
    out["log"] = log_rows(wid)
    out["mails"] = mails()
    if out["user"] and out["user"]["sessions"]:
        uid = out["user"]["users_field_data"]["uid"]
        mysql("DELETE FROM sessions WHERE uid = %s" % uid)
    return out


def delete_users():
    """Deletes the users of the cases by uid (rows, sessions, the entity caches)."""
    for name in NAMES:
        rows = mysql("SELECT uid FROM users_field_data WHERE name = '%s'" % name)
        for (uid,) in rows:
            for table, col in (("users", "uid"), ("users_field_data", "uid"), ("user__roles", "entity_id"),
                               ("user__user_picture", "entity_id"), ("users_data", "uid"), ("sessions", "uid")):
                if table == "sessions" and not mysql("SHOW TABLES LIKE 'sessions'"):
                    continue
                mysql("DELETE FROM %s WHERE %s = %s" % (table, col, uid))


def start_rupal(binary, port):
    salt = drush("php:eval", "echo \\Drupal\\Core\\Site\\Settings::getHashSalt();").strip()
    db_port = subprocess.run(["docker", "port", "ddev-rupal-ref-db", "3306/tcp"], check=True,
                             capture_output=True, text=True).stdout.strip().splitlines()[0].rsplit(":", 1)[1]
    env = dict(os.environ, RUPAL_HASH_SALT=salt,
               RUPAL_DATABASE_URL="mysql://root:root@127.0.0.1:%s/%s" % (db_port, DB))
    proc = subprocess.Popen([binary, "--settings", SETTINGS, "serve", "--site-root", DOCROOT,
                             "--listen", "127.0.0.1:%s" % port], env=env,
                            stdout=subprocess.DEVNULL, stderr=open("/tmp/ureg-rupal-serve.log", "a"))
    for _ in range(120):
        try:
            requests.get("http://127.0.0.1:%s/user/login" % port, headers={"Host": SITE}, timeout=2,
                         proxies={"http": None})
            return proc
        except requests.RequestException:
            time.sleep(0.5)
    proc.kill()
    raise SystemExit("rupal serve did not start")


def capture(side, out_path, binary=None, port=None):
    results = []
    delete_users()
    try:
        for case in CASES:
            configure(case)
            proc = None
            if side == "php":
                base = "http://127.0.0.1:%s" % web_port()
            else:
                proc = start_rupal(binary, port)
                base = "http://127.0.0.1:%s" % port
            try:
                results.append(run_case(base, case))
            finally:
                if proc:
                    proc.send_signal(signal.SIGTERM)
                    proc.wait(timeout=30)
                    # Rupal's cache rows.
                    for (table,) in mysql("SHOW TABLES LIKE 'cache%'"):
                        if table != "cachetags":
                            mysql("DELETE FROM %s WHERE serialized = 2" % table)
    finally:
        delete_users()
        drush("cset", "system.date", "timezone.default", "Etc/UTC", "-y")
        drush("cr")
    with open(out_path, "w") as f:
        json.dump(results, f, indent=1, sort_keys=True)
    print("wrote %d cases to %s" % (len(results), out_path))


def mask(results):
    """Masks what differs by design: uids, uuids, password hashes, one-time link
    hashes and timestamps, the client IP, the request times (`0` stays `0`)."""
    results = json.loads(json.dumps(results))

    def ts(v):
        return v if v in ("0", None, "") else "<ts>"
    for c in results:
        user = c.get("user")
        uid = user["users_field_data"]["uid"] if user else None
        if user:
            row = user["users_field_data"]
            row["uid"] = "<uid>"
            row["pass"] = "$".join(row["pass"].split("$")[:2]) + "$<hash>" if row["pass"] else ""
            user["users"] = [["<uid>", "<uuid>", r[2]] for r in user["users"]]
            for k in ("created", "changed", "access", "login"):
                row[k] = ts(row[k])
        for row in c.get("log", []):
            if uid and row["uid"] == uid:
                row["uid"] = "<uid>"
            row["hostname"] = "<ip>"
            row["timestamp"] = ts(row["timestamp"])
        for m in c.get("mails", []):
            if isinstance(m.get("body"), str):
                m["body"] = re.sub(r"/user/reset/\d+/\d+/[A-Za-z0-9_-]+", "/user/reset/<uid>/<ts>/<hash>", m["body"])
                m["body"] = re.sub(r"/user/\d+/edit", "/user/<uid>/edit", m["body"])
    return results


def compare(php_path, rupal_path):
    php = mask(json.load(open(php_path)))
    rupal = mask(json.load(open(rupal_path)))
    equal = 0
    total = 0
    for p, r in zip(php, rupal):
        for key in sorted(set(p) | set(r)):
            sub_p, sub_r = p.get(key), r.get(key)
            if key in ("user", "mails", "log") and isinstance(sub_p, (dict, list)):
                items = flatten(sub_p, key)
                items_r = flatten(sub_r, key)
                for k in sorted(set(items) | set(items_r)):
                    total += 1
                    if items.get(k) == items_r.get(k):
                        equal += 1
                    else:
                        print("DIFF %s %s\n  php:   %r\n  rupal: %r" % (p["case"], k, items.get(k), items_r.get(k)))
                continue
            total += 1
            if sub_p == sub_r:
                equal += 1
            else:
                print("DIFF %s %s\n  php:   %r\n  rupal: %r" % (p["case"], key, sub_p, sub_r))
    print("%d/%d fields equal (%d cases)" % (equal, total, len(php)))
    return equal == total


def flatten(v, prefix):
    out = {}
    if isinstance(v, dict):
        for k, x in v.items():
            out.update(flatten(x, "%s.%s" % (prefix, k)))
    elif isinstance(v, list) and v and all(isinstance(x, (dict, list)) for x in v):
        for i, x in enumerate(v):
            out.update(flatten(x, "%s[%d]" % (prefix, i)))
        out[prefix + ".count"] = len(v)
    else:
        out[prefix] = v
    return out


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "php":
        capture("php", sys.argv[2])
    elif cmd == "rupal":
        capture("rupal", sys.argv[2], sys.argv[3], sys.argv[4])
    elif cmd == "compare":
        sys.exit(0 if compare(sys.argv[2], sys.argv[3]) else 1)
    else:
        raise SystemExit(__doc__)
