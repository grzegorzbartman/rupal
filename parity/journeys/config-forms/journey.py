"""Simple settings forms (ConfigFormBase): the saved rows of PHP and Rupal.

JOURNEY_HOST=cov-scratch python3 -I journey.py <php base url> <rupal base url> <out dir>

PHP and Rupal serve the same scratch database (`scratch.sh up`). The script keeps the rows of
the config objects and key value rows in NAMES/KEY_VALUE, runs the steps as admin on PHP, records the
rows after each step, the redirect and the status message of the next page, puts the rows
back, empties the cache bins (never `cachetags`), then does the same on Rupal and
compares (bytes of the serialized rows).
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import fields_of  # noqa: E402

URI = "http://" + os.environ.get("JOURNEY_HOST", "cov-scratch")
NAMES = (
    "system.logging", "dblog.settings", "system.feature_flags", "system.maintenance",
    "system.site", "system.cron", "system.image.gd", "system.image", "system.file",
    "system.date", "user.role.administrator", "user.role.content_editor",
    "views.settings", "user.settings", "system.performance", "automated_cron.settings",
    "file.settings", "user.mail", "user.role.anonymous", "user.role.authenticated",
    "navigation.settings",
)
# (collection, name) rows of `key_value`.
KEY_VALUE = (
    ("state", "system.maintenance_mode"),
    ("development_settings", "twig_debug"),
    ("development_settings", "twig_cache_disable"),
    ("development_settings", "disable_rendered_output_cache_bins"),
)

# (step, path, form id (HTML), overrides, op)
STEPS = [
    ("logging", "/admin/config/development/logging", "system-logging-settings",
     {"error_level": "verbose", "dblog_row_limit": "10000"}, "Save configuration"),
    ("logging-back", "/admin/config/development/logging", "system-logging-settings",
     {"error_level": "hide", "dblog_row_limit": "0"}, "Save configuration"),
    ("linkset", "/admin/config/services/linkset", "menu-linkset-settings",
     {"enable_endpoint": "1"}, "Save configuration"),
    ("maintenance-on", "/admin/config/development/maintenance", "system-site-maintenance-mode",
     {"maintenance_mode": "1", "maintenance_mode_message": "Back soon <b>@site</b>"}, "Save configuration"),
    ("maintenance-off", "/admin/config/development/maintenance", "system-site-maintenance-mode",
     {"maintenance_mode": None}, "Save configuration"),
    ("cron-logging-on", "/admin/config/system/cron", "system-cron-settings",
     {"logging": "1", "interval": "21600"}, "Save configuration"),
    ("cron-logging-off", "/admin/config/system/cron", "system-cron-settings",
     {"logging": None}, "Save configuration"),
    ("image-toolkit", "/admin/config/media/image-toolkit", "system-image-toolkit-settings",
     {"gd[image_jpeg_quality]": "80"}, "Save configuration"),
    ("image-toolkit-invalid", "/admin/config/media/image-toolkit", "system-image-toolkit-settings",
     {"gd[image_jpeg_quality]": "150"}, "Save configuration"),
    ("file-system", "/admin/config/media/file-system", "system-file-system-settings",
     {"temporary_maximum_age": "86400", "filename_sanitization[replacement_character]": "_",
      "filename_sanitization[lowercase]": "1", "filename_sanitization[transliterate]": None},
     "Save configuration"),
    # Coverage part 2.
    ("site-information", "/admin/config/system/site-information", "system-site-information-settings",
     {"site_name": "Journey <site>", "site_slogan": "Slogan & co", "site_mail": "journey@example.com",
      "site_frontpage": "/user/login", "site_403": "/user/login", "site_404": "/node"},
     "Save configuration"),
    ("site-information-invalid", "/admin/config/system/site-information",
     "system-site-information-settings",
     {"site_frontpage": "/no-such-page", "site_404": "/no-such-page", "site_mail": "not-an-email"},
     "Save configuration"),
    ("regional", "/admin/config/regional/settings", "system-regional-settings",
     {"site_default_country": "FR", "date_first_day": "1", "date_default_timezone": "Europe/Paris",
      "configurable_timezones": None, "user_default_timezone": "1"}, "Save configuration"),
    ("regional-back", "/admin/config/regional/settings", "system-regional-settings",
     {"site_default_country": "", "date_first_day": "0", "configurable_timezones": "1",
      "user_default_timezone": "0"}, "Save configuration"),
    ("development-on", "/admin/config/development/settings", "development-settings-form",
     {"twig_development_mode": "1", "twig_debug": "1", "disable_rendered_output_cache_bins": "1"},
     "Save settings"),
    ("development-off", "/admin/config/development/settings", "development-settings-form",
     {"twig_development_mode": None, "twig_debug": None, "twig_cache_disable": None,
      "disable_rendered_output_cache_bins": None}, "Save settings"),
    ("account-settings", "/admin/config/people/accounts", "user-admin-settings",
     {"anonymous": "Guest", "user_register": "visitors_admin_approval", "user_email_verification": None,
      "user_password_strength": None, "user_cancel_method": "user_cancel_block_unpublish",
      "mail_notification_address": "notify@example.com", "user_mail_status_activated_notify": None,
      "user_mail_status_blocked_notify": "1",
      "user_mail_password_reset_subject": "Reset for [user:display-name]",
      "user_mail_password_reset_body": "Line one\r\nLine two"},
     "Save configuration"),
    ("account-settings-invalid", "/admin/config/people/accounts", "user-admin-settings",
     {"mail_notification_address": "not-an-email"}, "Save configuration"),
    ("role-settings", "/admin/people/role-settings", "role-settings",
     {"user_admin_role": "content_editor"}, "Save configuration"),
    ("role-settings-none", "/admin/people/role-settings", "role-settings",
     {"user_admin_role": ""}, "Save configuration"),
    ("role-settings-back", "/admin/people/role-settings", "role-settings",
     {"user_admin_role": "administrator"}, "Save configuration"),
    ("views-basic", "/admin/structure/views/settings", "views-ui-admin-settings-basic",
     {"ui_show_default_display": "1", "ui_exposed_filter_any_label": "new_any",
      "ui_always_live_preview": None, "ui_show_sql_query_enabled": "1", "ui_show_sql_query_where": "below",
      "ui_show_performance_statistics": "1"}, "Save configuration"),
    ("views-advanced", "/admin/structure/views/settings/advanced", "views-ui-admin-settings-advanced",
     {"sql_signature": "1"}, "Save configuration"),
    ("views-clear-cache", "/admin/structure/views/settings/advanced", "views-ui-admin-settings-advanced",
     {}, "Clear Views' cache"),
    ("navigation-hide", "/admin/config/user-interface/navigation/settings", "navigation-settings",
     {"logo_provider": "hide"}, "Save configuration"),
    ("navigation-custom-empty", "/admin/config/user-interface/navigation/settings", "navigation-settings",
     {"logo_provider": "custom", "logo_path": ""}, "Save configuration"),
    ("navigation-custom-invalid", "/admin/config/user-interface/navigation/settings",
     "navigation-settings", {"logo_provider": "custom", "logo_path": "no/such/logo.png"},
     "Save configuration"),
    ("navigation-custom", "/admin/config/user-interface/navigation/settings", "navigation-settings",
     {"logo_provider": "custom", "logo_path": "core/misc/druplicon.png"}, "Save configuration"),
    ("navigation-default", "/admin/config/user-interface/navigation/settings", "navigation-settings",
     {"logo_provider": "default", "logo_path": "core/misc/druplicon.png"}, "Save configuration"),
]


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush --uri=%s sql:query "%s"' % (URI, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def rows():
    got = {r[0]: r[1] for r in q(
        "SELECT name, HEX(data) FROM config WHERE collection = '' AND name IN ('%s')" % "','".join(NAMES))}
    collections = sorted({c for c, _ in KEY_VALUE})
    kv = {(r[0], r[1]): r[2] for r in q(
        "SELECT collection, name, HEX(value) FROM key_value WHERE collection IN ('%s')"
        % "','".join(collections)) if (r[0], r[1]) in KEY_VALUE}
    out = {n: bytes.fromhex(got[n]).decode() if n in got else None for n in NAMES}
    out.update({"%s:%s" % k: bytes.fromhex(kv[k]).decode() if k in kv else None for k in KEY_VALUE})
    return out, got, kv


def empty_caches():
    for (t,) in q("SELECT table_name FROM information_schema.tables WHERE table_schema = DATABASE() "
                  "AND table_name LIKE 'cache%' AND table_name <> 'cachetags'"):
        q("DELETE FROM %s" % t)


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", x)).strip() for x in m]


def submit(c, path, form_id, overrides, op):
    st, h, page = c.get(path)
    if st != 200:
        raise RuntimeError("GET %s: %s" % (path, st))
    fields = fields_of(page, form_id)
    names = [f[0] for f in fields]
    for k, v in overrides.items():
        if v is None:
            fields = [f for f in fields if f[0] != k]
            names = [f[0] for f in fields]
        elif k in names:
            fields[names.index(k)][1] = v
        else:
            fields.append([k, v])
    fields.append(["op", op])
    st, h, body = c.post(path, [tuple(f) for f in fields])
    loc = h.get("Location") or h.get("location") or ""
    if st not in (302, 303):
        return st, "", messages(body)
    st2, _, next_page = c.get(re.sub(r"^https?://[^/]+", "", loc))
    return st, re.sub(r"^https?://[^/]+", "", loc), messages(next_page)


def run(base):
    c = Client(base)
    c.login()
    out = {}
    try:
        for name, path, form_id, values, op in STEPS:
            status, loc, msgs = submit(c, path, form_id, values, op)
            out[name] = {"status": status, "location": loc, "messages": msgs, "rows": rows()[0]}
    finally:
        c.logout()
    return out


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    _, orig, orig_kv = rows()

    def restore():
        for n in NAMES:
            if n in orig:
                q("UPDATE config SET data = UNHEX('%s') WHERE collection = '' AND name = '%s'" % (orig[n], n))
        for c, n in KEY_VALUE:
            q("DELETE FROM key_value WHERE collection = '%s' AND name = '%s'" % (c, n))
            if (c, n) in orig_kv:
                q("INSERT INTO key_value (collection, name, value) VALUES ('%s', '%s', UNHEX('%s'))"
                  % (c, n, orig_kv[(c, n)]))
        empty_caches()

    result = {}
    for side, base in (("php", php), ("rupal", rupal)):
        try:
            result[side] = run(base)
        finally:
            restore()
        with open(os.path.join(out, side + ".json"), "w") as f:
            json.dump(result[side], f, indent=1, sort_keys=True)
    equal = 0
    for name, *_ in STEPS:
        a, b = result["php"][name], result["rupal"][name]
        same = a == b
        equal += same
        print(name, "equal" if same else "DIFFER")
        if not same:
            for key in ("status", "location", "messages"):
                if a[key] != b[key]:
                    print("  %s: %s | %s" % (key, a[key], b[key]))
            for n in a["rows"]:
                if a["rows"][n] != b["rows"][n]:
                    print("  %s:\n    php:   %s\n    rupal: %s" % (n, a["rows"][n], b["rows"][n]))
    print("%d/%d steps equal (rows, status, redirect, messages)" % (equal, len(STEPS)))
    sys.exit(0 if equal == len(STEPS) else 1)


if __name__ == "__main__":
    main()
