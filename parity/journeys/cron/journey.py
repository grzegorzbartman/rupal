"""Cron: the rows of PHP and Rupal after the same cron runs.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

PHP and Rupal serve the same scratch database (`scratch.sh up`, `Host: upd-scratch`).
`seed` puts a start state into the database (expired flood, key_value_expire and cache rows,
temporary files with and without a file on disk and with a usage, 120 log rows with
`dblog.settings:row_limit` 100, a stored security advisories response and a fresh announcements
fetch so that no feed is fetched) and dumps it. Each scenario starts from that dump, runs on PHP,
records the rows, starts from the dump again, runs on Rupal and records the rows. The script
compares the rows of the tables cron writes (watchdog, key_value, key_value_expire, flood,
semaphore, queue, file_managed, file_usage, the seeded cache items) and the files on disk.

Masked: the `@time` values of the cron log rows (timer milliseconds), `watchdog.timestamp` of the
rows written during the run (`LoggerChannel` uses `time()`, the wall clock, also under the parity
clock; Rupal's login/logout rows use the request time) and `watchdog.hostname` (PHP sees the DDEV
router address, Rupal 127.0.0.1), `%file`, `%line` and `@backtrace_string` of a logged exception
(PHP source locations), the CSRF token in `watchdog.location` (session-bound), `_info_file_ctime`
in the stored project data (`update_project_data`, `update_project_projects`, the
`update_fetch_tasks` queue items: PHP's is the change time of the `.info.yml` file, Rupal's the
change time of its binary, which holds the extension definitions).
The seed creates `key_value_expire` and `queue` with PHP's API when a fresh scratch site has
none, and deletes the `user.failed_login_*` flood rows of its failed login. Not compared: Rupal's
batch store (`key_value_expire` collection `rupal.batch`; PHP's `batch`
table is not compared either). Left out: the `access denied` rows (PHP's
`ExceptionLoggingSubscriber::on403()` is not ported; Rupal logs no 403). Not compared: the `sessions` table and the
cache items that the requests themselves write (Rupal's are its own, `serialized = 2`).
"""
import base64
import difflib
import hashlib
import hmac
import json
import os
import re
import subprocess
import sys
import time
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402

HOST = os.environ.setdefault("JOURNEY_HOST", "upd-scratch")
DB = HOST.replace("-", "_")
CLOCK = int(os.environ.get("UPD_CLOCK", "1767225600"))
FILES = "/home/dev/rupal-ref/web/sites/%s/files" % HOST
DUMP = "/tmp/rupal_cron_s0.sql"


def sql(statement):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-B", DB,
         "-e", statement], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError("%s: %s" % (statement, out.stderr))
    return [line.split("\t") for line in out.stdout.splitlines()]


def drush(args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (HOST, args)
    subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)


def ser(s):
    return 's:%d:"%s";' % (len(s.encode()), s)


def seed(php):
    drush("cset -y automated_cron.settings interval 0")
    drush("cset -y dblog.settings row_limit 100")
    drush("cr")
    # PHP rebuilds some state rows on its first request after a cache clear
    # (`system.theme.files`, `twig_extension_hash_prefix`): warm it first.
    for path in ("/user/login", "/admin/config/system/cron"):
        Client(php).get(path)
    if not sql("SHOW TABLES LIKE 'flood'"):
        # PHP creates `flood` on first use: a failed login.
        c = Client(php)
        st, h, page = c.get("/user/login")
        f = c.form_fields(page, "user-login-form")
        f.update({"name": "admin", "pass": "wrong", "op": "Log in"})
        c.post("/user/login", f)
    # The failed login's rows are keyed to PHP's client IP (the DDEV router): PHP clears the user
    # row at its next login and logs "Flood control blocked login attempt" on its probe, Rupal's
    # requests come from 127.0.0.1. The start state has none.
    sql("DELETE FROM flood WHERE event LIKE 'user.failed_login_%'")
    # PHP creates `key_value_expire` and `queue` on first use too: make them with PHP's own API
    # (a fresh `scratch.sh up` has neither).
    if not sql("SHOW TABLES LIKE 'key_value_expire'"):
        drush("php:eval '\\Drupal::keyValueExpirable(\"rupal_cron_seed\")->setWithExpire(\"a\", 1, 60); "
              "\\Drupal::keyValueExpirable(\"rupal_cron_seed\")->delete(\"a\");'")
    if not sql("SHOW TABLES LIKE 'queue'"):
        drush("php:eval '\\Drupal::queue(\"rupal_cron_seed\")->createItem(1); "
              "\\Drupal::queue(\"rupal_cron_seed\")->deleteQueue();'")
    old, new = CLOCK - 3600, CLOCK + 3600
    sql("DELETE FROM flood WHERE event = 'rupal_cron'")
    sql("INSERT INTO flood (event, identifier, timestamp, expiration) VALUES "
        "('rupal_cron', 'old', %d, %d), ('rupal_cron', 'new', %d, %d)" % (old - 3600, old, old, new))
    sql("DELETE FROM key_value_expire WHERE collection IN ('rupal_cron', 'system')")
    sql("INSERT INTO key_value_expire (collection, name, value, expire) VALUES "
        "('rupal_cron', 'old', '%s', %d), ('rupal_cron', 'new', '%s', %d), "
        "('system', 'advisories_response', 'a:0:{}', %d)"
        % (ser("old"), old, ser("new"), new, CLOCK + 86400 * 365))
    sql("DELETE FROM key_value WHERE collection = 'state' AND name = 'system.cron_last'")
    # The update module starts without data.
    sql("DELETE FROM key_value_expire WHERE collection IN ('update', 'update_available_releases')")
    sql("DELETE FROM key_value WHERE collection = 'update_fetch_task' OR (collection = 'state' AND name "
        "IN ('update.last_check', 'update.last_email_notification'))")
    sql("DELETE FROM queue WHERE name = 'update_fetch_tasks'")
    sql("DELETE FROM key_value WHERE collection = 'announcements_feed'")
    sql("INSERT INTO key_value (collection, name, value) VALUES "
        "('announcements_feed', 'last_fetch', 'i:%d;')" % CLOCK)
    for (t,) in sql("SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
                    "AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"):
        sql("DELETE FROM %s WHERE cid LIKE 'rupal_cron:%%'" % t)
        sql("INSERT INTO %s (cid, data, expire, created, serialized, tags, checksum) VALUES "
            "('rupal_cron:old', 'x', %d, %d, 0, '', '0'), ('rupal_cron:permanent', 'x', -1, %d, 0, '', '0'), "
            "('rupal_cron:new', 'x', %d, %d, 0, '', '0')" % (t, old, old, old, new, old))
    sql("DELETE FROM watchdog WHERE type = 'rupal_cron'")
    values = ", ".join(
        "(0, 'rupal_cron', 'Seed row %d', 'a:0:{}', 6, '', 'http://%s/', '', '127.0.0.1', %d)"
        % (i, HOST, CLOCK - 7200) for i in range(120))
    sql("INSERT INTO watchdog (uid, type, message, variables, severity, link, location, referer, "
        "hostname, timestamp) VALUES " + values)
    sql("DELETE FROM file_usage WHERE fid IN (SELECT fid FROM file_managed WHERE uri LIKE 'public://rupal-cron-%')")
    sql("DELETE FROM file_managed WHERE uri LIKE 'public://rupal-cron-%'")
    rows = []
    # (name, status, changed): unused and old, missing on disk and old, used and old, new.
    for n, changed in ((1, CLOCK - 30000), (2, CLOCK - 30000), (3, CLOCK - 30000), (4, CLOCK - 60)):
        rows.append("(UUID(), 'en', 1, 'rupal-cron-%d.txt', 'public://rupal-cron-%d.txt', 'text/plain', 5, 0, %d, %d)"
                    % (n, n, changed, changed))
    sql("INSERT INTO file_managed (uuid, langcode, uid, filename, uri, filemime, filesize, status, "
        "created, changed) VALUES " + ", ".join(rows))
    fid3 = sql("SELECT fid FROM file_managed WHERE uri = 'public://rupal-cron-3.txt'")[0][0]
    sql("INSERT INTO file_usage (fid, module, type, id, count) VALUES (%s, 'rupal_cron', 'node', '1', 1)" % fid3)
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysqldump -uroot -proot --single-transaction %s > %s" % (DB, DUMP)],
                   capture_output=True, check=True)


def write_files():
    for n in (1, 3, 4):
        path = os.path.join(FILES, "rupal-cron-%d.txt" % n)
        with open(path, "w") as f:
            f.write("hello")
        os.chmod(path, 0o666)
    missing = os.path.join(FILES, "rupal-cron-2.txt")
    if os.path.exists(missing):
        os.remove(missing)


def restore():
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysql -uroot -proot %s < %s" % (DB, DUMP)], capture_output=True, check=True)
    write_files()


TIME = re.compile(r's:5:"@time";s:\d+:"[^"]*";')
# The PHP source location of a logged exception (Error::logException()).
WHERE = [
    (re.compile(r's:5:"%file";s:\d+:"[^"]*";'), 's:5:"%file";MASKED;'),
    (re.compile(r's:5:"%line";i:\d+;'), 's:5:"%line";MASKED;'),
    (re.compile(r's:17:"@backtrace_string";s:\d+:".*";}$', re.S), 's:17:"@backtrace_string";MASKED;}'),
]


CTIME = re.compile(r's:16:"_info_file_ctime";i:\d+;')


def mask_ctime(v):
    return CTIME.sub('s:16:"_info_file_ctime";MASKED;', v) if v is not None else v


def mask_vars(v):
    v = TIME.sub('s:5:"@time";MASKED', v)
    for pattern, repl in WHERE:
        v = pattern.sub(repl, v)
    return v


def unhex(h):
    return bytes.fromhex(h).decode("utf-8", "replace") if h != "NULL" else None


def rows():
    out = {}
    seeded = int(sql("SELECT MAX(wid) FROM watchdog WHERE type = 'rupal_cron'")[0][0] or 0)
    out["watchdog"] = [
        [r[0], r[1], r[2], r[3], mask_vars(unhex(r[4]) or ""), r[5], r[6],
         re.sub(r"token=[^&]*", "token=TOKEN", r[7]), r[8],
         "RUN" if int(r[0]) > seeded else r[9]]
        for r in sql("SELECT wid, uid, type, message, HEX(variables), severity, link, location, referer, "
                     "timestamp FROM watchdog WHERE type <> 'access denied' ORDER BY wid")]
    out["key_value"] = [[r[0], r[1], mask_ctime(unhex(r[2]))] for r in sql(
        "SELECT collection, name, HEX(value) FROM key_value ORDER BY collection, name")]
    out["key_value_expire"] = [[r[0], r[1], mask_ctime(unhex(r[2])), r[3]] for r in sql(
        "SELECT collection, name, HEX(value), expire FROM key_value_expire WHERE collection <> 'rupal.batch' "
        "ORDER BY collection, name")]
    out["flood"] = sql("SELECT fid, event, identifier, timestamp, expiration FROM flood ORDER BY fid")
    out["semaphore"] = sql("SELECT name, value FROM semaphore ORDER BY name")
    out["queue"] = [[r[0], r[1], mask_ctime(unhex(r[2])), r[3], r[4]] for r in sql(
        "SELECT item_id, name, HEX(data), expire, created FROM queue ORDER BY item_id")]
    out["file_managed"] = sql("SELECT fid, uri, status, changed FROM file_managed ORDER BY fid")
    out["file_usage"] = sql("SELECT fid, module, type, id, count FROM file_usage ORDER BY fid, module")
    out["users"] = sql("SELECT uid, access, login FROM users_field_data ORDER BY uid")
    caches = {}
    for (t,) in sql("SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
                    "AND table_name LIKE 'cache%' AND table_name <> 'cachetags' ORDER BY table_name"):
        caches[t] = [r[0] for r in sql("SELECT cid FROM %s WHERE cid LIKE 'rupal_cron:%%' ORDER BY cid" % t)]
    out["cache"] = caches
    out["disk"] = sorted(f for f in os.listdir(FILES) if f.startswith("rupal-cron-") or f == ".htaccess")
    return out


def cron_key():
    v = sql("SELECT value FROM key_value WHERE collection = 'state' AND name = 'system.cron_key'")[0][0]
    return re.match(r's:\d+:"(.*)";', v).group(1)


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", x)).strip() for x in m]


def location(h):
    return re.sub(r"^https?://[^/]+", "", h.get("Location") or h.get("location") or "")


def run_cron_key(base, php):
    st, h, body = Client(base).get("/cron/" + cron_key())
    return {"status": st, "body": body}


def run_cron_bad_key(base, php):
    st, h, body = Client(base).get("/cron/not-the-key")
    return {"status": st}


def run_cron_button(base, php):
    c = Client(base)
    c.login()
    try:
        st, h, page = c.get("/admin/config/system/cron")
        f = c.form_fields(page, "system-cron-settings")
        f["op"] = "Run cron"
        st, h, _ = c.post("/admin/config/system/cron", f)
        loc = location(h)
        st2, _, page2 = c.get(loc) if loc else (None, None, "")
        return {"status": st, "location": loc, "messages": messages(page2)}
    finally:
        c.logout()


def csrf_token(c, value):
    """`CsrfTokenGenerator::get($value)` of the client's session: the HMAC of `value` with the
    session's CSRF seed, the private key and the hash salt (the status page that prints the
    link answers 501 in Rupal)."""
    sid = next(k.value for k in c.jar if k.name.startswith("SESS"))
    sid_hash = base64.urlsafe_b64encode(hashlib.sha256(sid.encode()).digest()).rstrip(b"=").decode()
    data = unhex(sql("SELECT HEX(session) FROM sessions WHERE sid = '%s'" % sid_hash)[0][0])
    # PHP's session format, or Rupal's JSON.
    seed = re.search(r's:1:"s";s:\d+:"([^"]*)"|"s":"([^"]*)"', data)
    seed = seed.group(1) or seed.group(2)
    key = re.match(r's:\d+:"(.*)";', sql(
        "SELECT value FROM key_value WHERE collection = 'state' AND name = 'system.private_key'")[0][0]).group(1)
    with open("/home/dev/rupal-ref/web/sites/%s/settings.php" % HOST) as f:
        salt = re.search(r"^\$settings\['hash_salt'\] = '([^']*)';", f.read(), re.M).group(1)
    mac = hmac.new((seed + key + salt).encode(), value.encode(), hashlib.sha256).digest()
    return base64.urlsafe_b64encode(mac).rstrip(b"=").decode()


def run_cron_status_link(base, php):
    """system.run_cron (`/admin/reports/status/run-cron?token=...`), with a wrong token first."""
    c = Client(base)
    c.login()
    try:
        # A form token sets the session's CSRF seed.
        c.get("/admin/config/system/cron")
        token = csrf_token(c, "admin/reports/status/run-cron")
        st, h, _ = c.get("/admin/reports/status/run-cron?token=" + token)
        return {"status": st, "location": location(h)}
    finally:
        c.logout()


def run_cron_status_link_bad_token(base, php):
    """No logout: PHP's `access denied` row (not compared) would shift the next `wid`. The
    session goes with the next restore of the dump."""
    c = Client(base)
    c.login()
    st, _, _ = c.get("/admin/reports/status/run-cron?token=wrong")
    return {"status": st}


def run_cron_maintenance(base, php):
    sql("INSERT INTO key_value (collection, name, value) VALUES ('state', 'system.maintenance_mode', 'b:1;')")
    # PHP's State is a cache collector (`cache_bootstrap:state`) behind the APCu fast chain:
    # without the last write timestamp, every APCu item of the bin is outdated.
    sql("DELETE FROM cache_bootstrap WHERE cid IN ('state', 'last_write_timestamp_cache_bootstrap')")
    st, h, body = Client(base).get("/cron/" + cron_key())
    # Rows only: PHP answers 503 (MaintenanceModeSubscriber renders the maintenance page on the
    # access exception), Rupal 403 (the maintenance mode page is not ported).
    return {"status": "403 or 503" if st in (403, 503) else st}


def run_cron_locked(base, php):
    """Another cron run holds the lock: `Cron::run()` logs a warning and returns FALSE."""
    # The lock's expiry is `microtime(TRUE)`, the wall clock (not the parity clock).
    sql("INSERT INTO semaphore (name, value, expire) VALUES ('cron', 'other', %d)" % (time.time() + 900))
    st, h, body = Client(base).get("/cron/" + cron_key())
    return {"status": st, "body": body}


def run_cron_no_logging(base, php):
    """`system.cron:logging` off: no per-module rows."""
    v = sql("SELECT HEX(data) FROM config WHERE collection = '' AND name = 'system.cron'")[0][0]
    data = bytes.fromhex(v).decode().replace('s:7:"logging";b:1;', 's:7:"logging";b:0;')
    sql("UPDATE config SET data = UNHEX('%s') WHERE collection = '' AND name = 'system.cron'"
        % data.encode().hex())
    for (t,) in sql("SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
                    "AND table_name IN ('cache_config', 'cache_bootstrap')"):
        sql("DELETE FROM %s" % t)
    st, h, body = Client(base).get("/cron/" + cron_key())
    return {"status": st}


def set_config(name, old, new):
    """Replaces `old` with `new` in the stored config `name` (serialized) and empties the config
    and bootstrap bins (APCu fast chain, see run_cron_no_logging())."""
    v = sql("SELECT HEX(data) FROM config WHERE collection = '' AND name = '%s'" % name)[0][0]
    data = bytes.fromhex(v).decode()
    if old not in data:
        raise RuntimeError("%s: %s not found" % (name, old))
    data = data.replace(old, new)
    sql("UPDATE config SET data = UNHEX('%s') WHERE collection = '' AND name = '%s'"
        % (data.encode().hex(), name))
    for t in ("cache_config", "cache_bootstrap"):
        sql("DELETE FROM %s" % t)


def fetch_url(scenario):
    url = "http://172.17.0.1:8516/current"
    set_config("update.settings", ser(url), ser("http://172.17.0.1:8516/" + scenario))


def report(base, scenario):
    """The available updates report as admin: a fetch from the fixture `scenario`."""
    fetch_url(scenario)
    c = Client(base)
    c.login()
    try:
        st, h, page = c.get("/admin/reports/updates")
        return {"status": st, "messages": messages(page),
                "not_implemented": h.get("X-Rupal-Not-Implemented", "")}
    finally:
        c.logout()


def run_update_report_current(base, php):
    return report(base, "current")


def run_update_report_security(base, php):
    return report(base, "security")


def run_update_report_missing(base, php):
    return report(base, "missing")


def run_update_cron_security(base, php):
    """Cron with `update.last_check` older than the interval: refresh and fetch."""
    fetch_url("security")
    st, h, body = Client(base).get("/cron/" + cron_key())
    return {"status": st}


def run_update_cron_fresh(base, php):
    """Cron with a recent `update.last_check`: `getAvailable(TRUE)` only."""
    sql("DELETE FROM key_value WHERE collection = 'state' AND name = 'update.last_check'")
    sql("INSERT INTO key_value (collection, name, value) VALUES ('state', 'update.last_check', 'i:%d;')"
        % (CLOCK - 60))
    sql("DELETE FROM cache_bootstrap WHERE cid IN ('state', 'last_write_timestamp_cache_bootstrap')")
    st, h, body = Client(base).get("/cron/" + cron_key())
    return {"status": st}


def run_update_settings(base, php):
    """UpdateSettingsForm: weekly checks, uninstalled extensions off, two addresses (PHP's reset() never runs)."""
    c = Client(base)
    c.login()
    try:
        # A report first: rows that reset() deletes.
        c.get("/admin/reports/updates")
        st, h, page = c.get("/admin/reports/updates/settings")
        f = c.form_fields(page, "update-settings")
        f.update({"update_check_frequency": "7", "update_notify_emails": " a@example.com\nb@example.com ",
                  "update_notification_threshold": "security", "op": "Save configuration"})
        f.pop("update_check_disabled", None)
        st, h, _ = c.post("/admin/reports/updates/settings", f)
        loc = location(h)
        st2, _, page2 = c.get(loc) if loc else (None, None, "")
        config = unhex(sql("SELECT HEX(data) FROM config WHERE collection = '' AND name = 'update.settings'")[0][0])
        return {"status": st, "location": loc, "messages": messages(page2), "config": config}
    finally:
        c.logout()


NO_DATA = re.compile(r"(No update information available\..*?check manually</a>\.)", re.S)


def run_update_report_nodata(base, php):
    """The report without update data (`fetch.timeout` 0: `fetchData()` stops at once): the
    `noData()` message with its two links; the tokens masked."""
    set_config("update.settings", 's:7:"timeout";i:30;', 's:7:"timeout";i:0;')
    c = Client(base)
    c.login()
    try:
        st, h, page = c.get("/admin/reports/updates")
        m = NO_DATA.search(page)
        text = re.sub(r"token=[A-Za-z0-9_-]+", "token=TOKEN", m.group(1)) if m else None
        return {"status": st, "messages": messages(page), "no_data": text,
                "not_implemented": h.get("X-Rupal-Not-Implemented", "")}
    finally:
        c.logout()


def run_update_manual(base, php):
    """"Check manually" (`update.manual_status`): the batch of
    `fetchDataBatch()` through the no-JS batch pages, then the report's messages."""
    c = Client(base)
    c.login()
    try:
        # A form token sets the session's CSRF seed.
        c.get("/admin/config/system/cron")
        token = csrf_token(c, "admin/reports/updates/check")
        st, h, _ = c.get("/admin/reports/updates/check?destination=/admin/reports/updates&token=" + token)
        chain = [st]
        loc = location(h)
        page = ""
        for _ in range(8):
            if not loc:
                break
            st, h, page = c.get(loc)
            chain.append(st)
            nxt = location(h)
            if not nxt:
                m = re.search(r'URL=([^"]+)"', page)
                nxt = m.group(1).replace("&amp;", "&") if m and st == 200 else ""
            if nxt.startswith("/admin/reports/updates"):
                st, h, page = c.get(nxt)
                chain.append(st)
                break
            loc = nxt
        return {"chain": chain, "messages": messages(page),
                "not_implemented": h.get("X-Rupal-Not-Implemented", "")}
    finally:
        c.logout()


SCENARIOS = {
    "cron-key": run_cron_key,
    "cron-bad-key": run_cron_bad_key,
    "cron-button": run_cron_button,
    "cron-status-link": run_cron_status_link,
    "cron-status-link-bad-token": run_cron_status_link_bad_token,
    "cron-maintenance": run_cron_maintenance,
    "cron-locked": run_cron_locked,
    "cron-no-logging": run_cron_no_logging,
    "update-report-current": run_update_report_current,
    "update-report-security": run_update_report_security,
    "update-report-missing": run_update_report_missing,
    "update-cron-security": run_update_cron_security,
    "update-cron-fresh": run_update_cron_fresh,
    "update-settings": run_update_settings,
    "update-report-nodata": run_update_report_nodata,
    "update-manual": run_update_manual,
}


def diff(a, b, path=""):
    out = []
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            out += diff(a.get(k), b.get(k), "%s.%s" % (path, k))
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b) and not (
            a and isinstance(a[0], list)):
        for i, (x, y) in enumerate(zip(a, b)):
            out += diff(x, y, "%s[%d]" % (path, i))
    elif isinstance(a, list) and isinstance(b, list):
        lines = difflib.unified_diff([json.dumps(x) for x in a], [json.dumps(x) for x in b],
                                     "php", "rupal", lineterm="", n=0)
        lines = list(lines)
        if lines:
            out.append("%s\n  %s" % (path, "\n  ".join(lines[:40])))
    elif a != b:
        out.append("%s\n  php:   %s\n  rupal: %s" % (path, json.dumps(a)[:600], json.dumps(b)[:600]))
    return out


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    names = sys.argv[4:] or list(SCENARIOS)
    os.makedirs(out, exist_ok=True)
    seed(php)
    total = 0
    for name in names:
        result = {}
        for side, base in (("php", php), ("rupal", rupal)):
            restore()
            response = SCENARIOS[name](base, php)
            result[side] = {"response": response, "rows": rows()}
        with open(os.path.join(out, name + ".json"), "w") as f:
            json.dump(result, f, indent=1)
        d = diff(result["php"], result["rupal"])
        total += len(d)
        print("%s: %d differences" % (name, len(d)))
        for line in d[:40]:
            print("  " + line)
    restore()
    print("TOTAL %d differences in %d scenarios" % (total, len(names)))
    sys.exit(1 if total else 0)


if __name__ == "__main__":
    main()
