"""The writes of the routes (the remaining 501s of the
standard site): PHP and Rupal from the same start state, the responses (status, redirect,
messages, title, JSON body) and the database rows after each scenario compared.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

PHP and Rupal serve the same scratch database (`scratch.sh up`, `Host: s501-scratch`).
`seed` adds the content the scenarios need (12 articles, a temporary file, the update module's
stored data) and dumps the database; each side of each scenario starts from that dump after
`drush cr` (PHP's APCu items of the old state go away; the rebuild writes the same rows for both
sides).

Compared rows: `config` (data; UUIDs of new config masked), the table list, `key_value` (without
the `config.entity.key_store.*` collections: Rupal does not write them, and the
random `system.css_js_query_string`), `key_value_expire` of the collections the forms use,
`menu_tree`, the node tables, `node_access`, `path_alias`, `file_managed`, and the new
`watchdog` rows of the channels the forms log to (`system`, `image`, `block_content`, `node`,
`menu_ui`), without hostname, location, referer and timestamp. Not compared: caches, sessions,
`router`, the batch tables (PHP `batch`, Rupal `rupal.batch` key/value rows), and Rupal's own
`key_value` rows in JSON that a module install writes (listed by `rows()`).
"""
import difflib
import html
import json
import os
import re
import subprocess
import sys
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402

HOST = os.environ.setdefault("JOURNEY_HOST", "s501-scratch")
DB = HOST.replace("-", "_")
DUMP = "/tmp/rupal_s501_s0.sql"
LOG_TYPES = ("system", "image", "block_content", "node", "menu_ui")
# The runtime data of crates/rupal-installer/tests/fixtures/pm_delta.py:
# rebuilt by PHP after a module install, not by Rupal, and the update module's own data of the
# admin pages (`update_fetch_task`; the project data in `key_value_expire` is left out above).
RUNTIME_STATE = ("router.path_roots", "routing.menu_masks.router", "system.css_js_query_string",
                 "asset.css_js_query_string", "system.cron_last", "menu.local_tasks",
                 "views.view_route_names", "drupal_css_cache_files", "drupal_js_cache_files",
                 "system.javascript_parsed", "twig_extension_hash_prefix")
RUNTIME_COLLECTIONS = ("hook_data", "entity.definitions.installed", "entity.storage_schema.sql",
                       "update_fetch_task")
# PHP's admin pages fetch the security advisories (no network in the scratch site).
SKIP_LOG = ("Failed to retrieve security advisory data.",)


def sql(statement):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N", "-B", DB,
         "-e", statement], capture_output=True, text=True)
    if out.returncode != 0:
        raise RuntimeError("%s: %s" % (statement, out.stderr))
    return [line.split("\t") for line in out.stdout.splitlines()]


def drush(args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (HOST, args)
    return subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True,
                          check=True).stdout


def unhex(h):
    return bytes.fromhex(h).decode("utf-8", "replace") if h != "NULL" else None


SEED_PHP = r"""
use Drupal\node\Entity\Node;
for ($i = 1; $i <= 12; $i++) {
  Node::create(['type' => 'article', 'title' => 'Rupal journey ' . $i, 'uid' => 1])->save();
}
$file = \Drupal\file\Entity\File::create(['uri' => 'public://rupal-s501.txt', 'filename' => 'rupal-s501.txt', 'uid' => 1, 'status' => 1]);
$file->save();
\Drupal::keyValueExpirable('update')->setWithExpire('rupal_s501', 1, 3600);
\Drupal::keyValueExpirable('update_available_releases')->setWithExpire('rupal_s501', 1, 3600);
\Drupal::keyValueExpirable('update_x')->setWithExpire('kept', 1, 3600);
"""


def seed(php):
    path = "/home/dev/rupal-ref/s501_seed.php"
    with open(path, "w") as f:
        f.write("<?php\n" + SEED_PHP)
    os.chmod(path, 0o644)
    try:
        drush("php:script /var/www/html/s501_seed.php")
    finally:
        os.remove(path)
    drush("cr")
    # The first web request makes `system.private_key` (both sides then use it).
    Client(php).get("/user/login")
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysqldump -uroot -proot --single-transaction %s > %s" % (DB, DUMP)],
                   capture_output=True, check=True)


def restore():
    # A new database: tables that a scenario created (a module install) go away too.
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysql -uroot -proot -e 'DROP DATABASE %s; CREATE DATABASE %s' && "
                    "mysql -uroot -proot %s < %s" % (DB, DB, DB, DUMP)],
                   capture_output=True, check=True)
    drush("cr")


UUID = re.compile(r's:4:"uuid";s:36:"[0-9a-f-]{36}";')
# The update module's project data (admin pages) has the file time of each info file: PHP's
# `*.info.yml`, Rupal's binary.
CTIME = re.compile(r's:16:"_info_file_ctime";i:\d+;')
# PHP logs `TranslatableMarkup` objects in `watchdog.variables`, Rupal their strings.
MARKUP = re.compile(r'O:48:"Drupal\\Core\\StringTranslation\\TranslatableMarkup":3:\{s:9:"\x00\*\x00string";'
                    r's:(\d+):"(.*?)";s:12:"\x00\*\x00arguments";a:0:\{\}s:10:"\x00\*\x00options";a:0:\{\}\}', re.S)


def ctime(v):
    return CTIME.sub('s:16:"_info_file_ctime";CTIME;', v) if v else v


def rows():
    out = {}
    out["config"] = {r[0]: UUID.sub('s:4:"uuid";UUID;', unhex(r[1]) or "") for r in sql(
        "SELECT name, HEX(data) FROM config WHERE collection = '' ORDER BY name")}
    out["tables"] = sorted(r[0] for r in sql("SHOW TABLES")
                           if not r[0].startswith("cache") and r[0] != "batch")
    state = ", ".join("'%s'" % k for k in RUNTIME_STATE)
    collections = ", ".join("'%s'" % k for k in RUNTIME_COLLECTIONS)
    out["key_value"] = [[r[0], r[1], ctime(unhex(r[2]))] for r in sql(
        "SELECT collection, name, HEX(value) FROM key_value WHERE collection NOT LIKE "
        "'config.entity.key_store.%%' AND collection NOT IN (%s) AND NOT (collection = 'state' "
        "AND name IN (%s)) ORDER BY collection, name" % (collections, state))]
    out["key_value_expire"] = [[r[0], r[1], ctime(unhex(r[2])), r[3]] for r in sql(
        "SELECT collection, name, HEX(value), expire FROM key_value_expire WHERE (collection IN "
        "('module_list', 'modules_uninstall', 'update_x') OR name = 'rupal_s501') "
        "ORDER BY collection, name")]
    out["menu_tree"] = sql(
        "SELECT mlid, menu_name, id, parent, route_name, enabled, discovered, expanded, weight, "
        "has_children, depth, p1, p2, p3, p4 FROM menu_tree ORDER BY id")
    out["node"] = sql("SELECT nid, type, title FROM node_field_data ORDER BY nid")
    out["node_access"] = sql("SELECT * FROM node_access ORDER BY nid, realm, gid")
    out["path_alias"] = sql("SELECT id, path, alias FROM path_alias ORDER BY id")
    out["file_managed"] = sql("SELECT fid, uri, status FROM file_managed ORDER BY fid")
    seeded = int(sql("SELECT IFNULL(MAX(wid), 0) FROM watchdog")[0][0] or 0)
    out["watchdog_max"] = seeded
    return out


def new_watchdog(since):
    """The new rows of the channels of the forms. PHP writes the warning of a disabled display
    component at every dependency calculation (each build of the delete form and the delete);
    Rupal once: a warning row counts once."""
    types = ", ".join("'%s'" % t for t in LOG_TYPES)
    out = []
    for r in sql("SELECT type, message, HEX(variables), severity, link FROM watchdog WHERE wid > %d "
                 "AND type IN (%s) ORDER BY wid" % (since, types)):
        if r[1] in SKIP_LOG:
            continue
        row = [r[0], r[1], MARKUP.sub(r's:\1:"\2";', unhex(r[2]) or ""), r[3], r[4]]
        if "was disabled because its settings depend on removed dependencies" in r[1]:
            if row in out:
                continue
        out.append(row)
    return out


def location(h):
    return re.sub(r"^https?://[^/]+", "", h.get("Location") or h.get("location") or "")


# The update module's status message on admin pages (Rupal does not fetch from the network).
UPDATE_MESSAGES = ("No update information available", "There was a problem checking available updates")


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>|<div[^>]*class="r-message__content"[^>]*>(.*?)</div>',
                   page, re.S)
    texts = [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", a or b))).strip() for a, b in m]
    return [t for t in texts if not t.startswith(UPDATE_MESSAGES)]


def title(page):
    m = re.search(r"<h1[^>]*>(.*?)</h1>", page, re.S)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", m.group(1)))).strip() if m else None


def items(page):
    """The texts of the list items and list titles inside the main form (the dependency lists,
    the module lists)."""
    m = re.search(r"<form.*?</form>", page, re.S)
    if not m:
        return []
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip()
            for x in re.findall(r"<(?:li|h3|option)\b[^>]*>(.*?)</(?:li|h3|option)>", m.group(0), re.S)]


def follow(c, loc, limit=30):
    """GET a redirect chain and the batch pages' meta refreshes; the last page."""
    page, st = "", None
    for _ in range(limit):
        st, h, page = c.get(loc)
        nxt = location(h)
        if st in (301, 302, 303) and nxt:
            loc = nxt
            continue
        m = re.search(r'http-equiv="Refresh" content="0; URL=([^"]*/batch[^"]*)"', page)
        if m:
            loc = html.unescape(m.group(1))
            continue
        break
    return st, loc, page


def submit(c, path, form_id, values):
    st, h, page = c.get(path)
    f = c.form_fields(page, form_id)
    f.update(values)
    st, h, _ = c.post(path, f)
    return st, location(h)


def response_of(c, st, loc):
    out = {"status": st, "location": loc}
    if loc:
        st2, final, page = follow(c, loc)
        out.update({"final": final, "final_status": st2, "messages": messages(page)})
    return out


def as_admin(fn):
    def run(base):
        c = Client(base)
        c.login()
        try:
            return fn(c)
        finally:
            c.logout()
    return run


@as_admin
def run_modules_dependencies(c):
    st, loc = submit(c, "/admin/modules", "system-modules",
                     {"modules[content_moderation][enable]": "1", "op": "Install"})
    out = {"install": {"status": st, "location": loc}}
    out["stored"] = rows()["key_value_expire"]
    st, h, page = c.get(loc)
    out["confirm"] = {"status": st, "title": title(page), "items": items(page)}
    st, loc = submit(c, loc, "system-modules-confirm-form", {"op": "Continue"})
    out["continue"] = response_of(c, st, loc)
    return out


@as_admin
def run_modules_non_stable(c):
    st, loc = submit(c, "/admin/modules", "system-modules",
                     {"modules[mailer][enable]": "1", "op": "Install"})
    out = {"install": {"status": st, "location": loc}, "stored": rows()["key_value_expire"]}
    st, h, page = c.get(loc)
    out["confirm"] = {"status": st, "title": title(page), "items": items(page),
                      "messages": messages(page)}
    return out


@as_admin
def run_modules_uninstall(c):
    st, loc = submit(c, "/admin/modules/uninstall", "system-modules-uninstall",
                     {"uninstall[contextual]": "1", "uninstall[help]": "1", "op": "Uninstall"})
    out = {"uninstall": {"status": st, "location": loc}, "stored": rows()["key_value_expire"]}
    st, h, page = c.get(loc)
    out["confirm"] = {"status": st, "title": title(page), "items": items(page)}
    st, loc = submit(c, loc, "system-modules-uninstall-confirm-form", {"op": "Uninstall"})
    out["submit"] = response_of(c, st, loc)
    return out


@as_admin
def run_modules_uninstall_timeout(c):
    """The confirm page without a stored list: the error and the redirect."""
    st, h, _ = c.get("/admin/modules/uninstall/confirm")
    loc = location(h)
    st2, h2, page = c.get(loc)
    return {"status": st, "location": loc, "messages": messages(page)}


@as_admin
def run_delete_all_nodes(c):
    path = "/admin/modules/uninstall/entity/node"
    st, h, page = c.get(path)
    out = {"page": {"status": st, "title": title(page), "items": items(page)}}
    st, loc = submit(c, path, "system-prepare-modules-entity-uninstall",
                     {"op": "Delete all content items"})
    out["submit"] = {"status": st}
    st2, final, page = follow(c, loc)
    out["end"] = {"final": final, "status": st2, "messages": messages(page)}
    return out


@as_admin
def run_menu_link_edit_reset(c):
    path = "/admin/structure/menu/link/system.admin_content/edit"
    st, h, page = c.get(path)
    out = {"edit_page": {"status": st, "title": title(page)}}
    st, loc = submit(c, path, "menu-link-edit", {
        "expanded": "1", "menu_parent": "admin:system.admin", "weight": "7", "op": "Save"})
    out["edit"] = response_of(c, st, loc)
    out["after_edit"] = {k: v for k, v in rows().items() if k in ("menu_tree",)}
    out["after_edit"]["overrides"] = rows()["config"].get("core.menu.static_menu_link_overrides")
    reset = "/admin/structure/menu/link/system.admin_content/reset"
    st, h, page = c.get(reset)
    out["reset_page"] = {"status": st, "title": title(page)}
    st, loc = submit(c, reset, "menu-link-reset-confirm", {"op": "Reset"})
    out["reset"] = response_of(c, st, loc)
    st, h, _ = c.get(reset)
    out["reset_again"] = st
    return out


@as_admin
def run_block_type_delete(c):
    path = "/admin/structure/block-content/manage/basic/delete"
    st, h, page = c.get(path)
    out = {"page": {"status": st, "title": title(page), "items": items(page)}}
    st, loc = submit(c, path, "block-content-type-delete-form", {"op": "Delete"})
    out["submit"] = response_of(c, st, loc)
    return out


def run_block_type_in_use(base):
    path = "/home/dev/rupal-ref/s501_block.php"
    with open(path, "w") as f:
        f.write("<?php\n\\Drupal\\block_content\\Entity\\BlockContent::create(['type' => 'basic', "
                "'info' => 'Rupal block'])->save();\n")
    os.chmod(path, 0o644)
    try:
        drush("php:script /var/www/html/s501_block.php")
    finally:
        os.remove(path)

    @as_admin
    def page(c):
        st, h, body = c.get("/admin/structure/block-content/manage/basic/delete")
        m = re.search(r"<form.*?</form>", body, re.S)
        text = re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", m.group(0) if m else "")))
        return {"status": st, "title": title(body), "text": text.strip()[:300],
                "has_submit": 'value="Delete"' in (m.group(0) if m else "")}
    return page(base)


@as_admin
def run_rebuild_permissions(c):
    path = "/admin/reports/status/rebuild"
    st, h, page = c.get(path)
    out = {"page": {"status": st, "title": title(page)}}
    st, loc = submit(c, path, "node-configure-rebuild-confirm", {"op": "Rebuild permissions"})
    out["submit"] = {"status": st, "location": loc}
    # The status report writes the update module's data and fetches advisories: the
    # messages from another page.
    st2, h2, page2 = c.get("/admin/config")
    out["end"] = {"status": st2, "messages": messages(page2)}
    return out


def image_style_delete(replacement):
    @as_admin
    def run(c):
        path = "/admin/config/media/image-styles/manage/thumbnail/delete"
        st, h, page = c.get(path)
        out = {"page": {"status": st, "title": title(page), "items": items(page)}}
        values = {"op": "Delete"}
        if replacement:
            values["replacement"] = replacement
        st, loc = submit(c, path, "image-style-delete-form", values)
        out["submit"] = response_of(c, st, loc)
        return out
    return run


@as_admin
def run_update_php_info(c):
    st, h, page = c.get("/update.php/info")
    return {"status": st, "title": title(page)}


def run_file_delete(base):
    fid = sql("SELECT fid FROM file_managed WHERE uri = 'public://rupal-s501.txt'")[0][0]
    anon = Client(base).get("/file/%s/delete" % fid)[0]

    @as_admin
    def admin(c):
        return c.get("/file/%s/delete" % fid)[0]
    return {"admin": admin(base), "anonymous": anon}


@as_admin
def run_json(c):
    d = {}
    for path in ("/system/timezone/CET/3600/0", "/system/timezone/0/3600/1",
                 "/system/timezone/XYZ/19800/0", "/system/timezone/CET/99999/0",
                 "/block-category/autocomplete?q=m", "/block-category/autocomplete"):
        st, h, body = c.get(path)
        d[path] = [st, body]
    for path, data in (
            ("/admin/structure/menu/parents", {"menus[]": ["main", "footer", "admin"]}),
            ("/editor/filter_xss/basic_html", {"value": '<p onclick="x">a<script>b</script></p>'}),
            ("/editor/filter_xss/basic_html", {"value": "<p>a</p>", "original_format_id": "full_html"}),
            ("/editor/filter_xss/plain_text", {"value": "<p>a</p>"}),
            ("/contextual/render", {"ids[]": ["x"]})):
        st, h, body = c.post(path, data)
        d[path + " " + json.dumps(data)] = [st, body]
    return d


SCENARIOS = {
    "modules-dependencies": run_modules_dependencies,
    "modules-non-stable": run_modules_non_stable,
    "modules-uninstall": run_modules_uninstall,
    "modules-uninstall-timeout": run_modules_uninstall_timeout,
    "delete-all-nodes": run_delete_all_nodes,
    "menu-link-edit-reset": run_menu_link_edit_reset,
    "block-type-delete": run_block_type_delete,
    "block-type-in-use": run_block_type_in_use,
    "rebuild-permissions": run_rebuild_permissions,
    "image-style-delete-replacement": image_style_delete("medium"),
    "image-style-delete-no-replacement": image_style_delete(None),
    "update-php-info": run_update_php_info,
    "file-delete": run_file_delete,
    "json": run_json,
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
        lines = list(difflib.unified_diff([json.dumps(x) for x in a], [json.dumps(x) for x in b],
                                          "php", "rupal", lineterm="", n=0))
        if lines:
            out.append("%s\n  %s" % (path, "\n  ".join(lines[:40])))
    elif a != b:
        out.append("%s\n  php:   %s\n  rupal: %s" % (path, json.dumps(a)[:900], json.dumps(b)[:900]))
    return out


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    names = sys.argv[4:] or list(SCENARIOS)
    os.makedirs(out, exist_ok=True)
    if not os.environ.get("S501_SKIP_SEED"):
        seed(php)
    total = 0
    for name in names:
        result = {}
        for side, base in (("php", php), ("rupal", rupal)):
            restore()
            start = rows()["watchdog_max"]
            response = SCENARIOS[name](base)
            r = rows()
            r["watchdog"] = new_watchdog(start)
            del r["watchdog_max"]
            result[side] = {"response": response, "rows": r}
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
