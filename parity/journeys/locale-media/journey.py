"""The writes of the demo_umami routes revision 7:
the interface translation import and export forms of locale and the media type add/edit form.
PHP and Rupal from the same start state; the responses (status, redirect, messages, the
download's headers and bytes) and the database rows after each scenario compared.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

PHP and Rupal serve the same scratch database (`scratch.sh up`, `Host: p13e-umami`).
The first run dumps the database; each side of each scenario starts from that dump after
`drush cr`, with the scratch site's `translations` directory emptied.

Compared rows: `config` (data, the `''` and `language.*` collections; UUIDs of new config
masked), the table list, `locales_source`, `locales_target`, `locales_location`, the
`locale.translation.formulae` state, `file_managed` (without uuid and times), the new
`watchdog` rows of the channels `locale`, `media` and `file` (without hostname, location,
referer and timestamp). Not compared: caches, sessions, `router`, the batch tables (PHP
`batch`, Rupal's `rupal.batch` key/value rows). The `.po` downloads: the
`POT-Creation-Date`/`PO-Revision-Date` header lines and `Date`/`Last-Modified` masked.
"""
import difflib
import html
import json
import os
import re
import subprocess
import sys
import urllib.parse
import uuid

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402

HOST = os.environ.setdefault("JOURNEY_HOST", "p13e-umami")
DB = HOST.replace("-", "_")
DUMP = "/tmp/rupal_%s_s0.sql" % DB
SITE = "/home/dev/rupal-ref/web/sites/%s" % HOST
LOG_TYPES = ("locale", "media", "file")
PO = open(os.path.join(HERE, "es.po"), "rb").read()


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


def clean_files():
    # The directory itself is made by locale_install() (PHP cannot move an upload
    # without it); only the uploaded files go.
    d = os.path.join(SITE, "files", "translations")
    for name in os.listdir(d) if os.path.isdir(d) else []:
        os.remove(os.path.join(d, name))


def seed(php):
    clean_files()
    drush("cr")
    # The first web request makes `system.private_key` (both sides then use it). PHP's pages
    # add the strings of the JavaScript files they attach to `locales_source`
    # (`_locale_parse_js_file()`, not ported): the pages of the scenarios are visited
    # once before the dump, so both sides start with those strings.
    c = Client(php)
    c.login()
    try:
        for path in (IMPORT, EXPORT, "/admin/config/regional/translate", "/admin/structure/media",
                     "/admin/structure/media/add", "/admin/structure/media/manage/image"):
            c.get(path)
    finally:
        c.logout()
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysqldump -uroot -proot --single-transaction %s > %s" % (DB, DUMP)],
                   capture_output=True, check=True)


def restore():
    subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "sh", "-c",
                    "mysql -uroot -proot -e 'DROP DATABASE %s; CREATE DATABASE %s' && "
                    "mysql -uroot -proot %s < %s" % (DB, DB, DB, DUMP)],
                   capture_output=True, check=True)
    clean_files()
    drush("cr")


UUID = re.compile(r's:4:"uuid";s:36:"[0-9a-f-]{36}";')
MARKUP = re.compile(r'O:48:"Drupal\\Core\\StringTranslation\\TranslatableMarkup":3:\{s:9:"\x00\*\x00string";'
                    r's:(\d+):"(.*?)";s:12:"\x00\*\x00arguments";a:0:\{\}s:10:"\x00\*\x00options";a:0:\{\}\}', re.S)


def rows():
    out = {}
    config = {"%s:%s" % (r[0], r[1]): UUID.sub('s:4:"uuid";UUID;', unhex(r[2]) or "")
              for r in sql("SELECT collection, name, HEX(data) FROM config "
                           "ORDER BY collection, name")}
    out["config"] = {k: v for k, v in config.items() if not k.startswith("language.")}
    out["config_translations"] = {k: v for k, v in config.items() if k.startswith("language.")}
    out["tables"] = sorted(r[0] for r in sql("SHOW TABLES")
                           if not r[0].startswith("cache") and r[0] != "batch")
    # By text, not lid: PHP's pages add the strings of the JavaScript files they attach
    # (`_locale_parse_js_file()`, not ported) between the imports.
    out["locales_source_imported"] = sql(
        "SELECT HEX(source), context, version FROM locales_source WHERE lid NOT IN "
        "(SELECT sid FROM locales_location) ORDER BY lid")
    out["locales_target"] = sql(
        "SELECT HEX(s.source), s.context, t.language, HEX(t.translation), t.customized "
        "FROM locales_target t INNER JOIN locales_source s ON s.lid = t.lid "
        "ORDER BY s.source, s.context, t.language")
    out["locales_location_counts"] = sql(
        "SELECT type, COUNT(*) FROM locales_location WHERE type <> 'javascript' GROUP BY type "
        "ORDER BY type")
    out["formulae"] = [unhex(r[0]) for r in sql(
        "SELECT HEX(value) FROM key_value WHERE collection = 'state' AND name = "
        "'locale.translation.formulae'")]
    out["file_managed"] = sql("SELECT fid, uid, filename, uri, filemime, filesize, status "
                              "FROM file_managed ORDER BY fid")
    out["watchdog_max"] = int(sql("SELECT IFNULL(MAX(wid), 0) FROM watchdog")[0][0] or 0)
    return out


CONFIG_COUNT = "The configuration was successfully updated. %number configuration objects updated."


def new_watchdog(since):
    types = ", ".join("'%s'" % t for t in LOG_TYPES)
    # The number of the configuration step: see KNOWN.
    return [[r[0], r[1], "N" if r[1] == CONFIG_COUNT else
             MARKUP.sub(r's:\1:"\2";', unhex(r[2]) or ""), r[3], r[4], r[5]]
            for r in sql("SELECT type, message, HEX(variables), severity, link, uid FROM watchdog "
                         "WHERE wid > %d AND type IN (%s) ORDER BY wid" % (since, types))]


def raw_location(h):
    return re.sub(r"^https?://[^/]+", "", h.get("Location") or h.get("location") or "")


def location(h):
    loc = raw_location(h)
    # PHP's `batch` table and Rupal's `rupal.batch` rows count apart.
    return re.sub(r"/batch\?id=\d+", "/batch?id=N", loc)


def messages(page):
    m = re.findall(r'<div class="messages__content">(.*?)</div>|'
                   r'<div[^>]*class="r-message__content"[^>]*>(.*?)</div>|'
                   r'<h2 class="visually-hidden">(?:Error|Warning|Status) message</h2>\s*(.*?)\s*</div>',
                   page, re.S)
    texts = [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", a or b or c))).strip()
             for a, b, c in m]
    # The number of the configuration step: see KNOWN.
    return [re.sub(r"There are \d+ configuration objects", "There are N configuration objects", t)
            for t in texts]


def errors(page):
    """The inline form errors and the error messages."""
    m = re.findall(r'<div class="form-item--error-message[^"]*">(.*?)</div>', page, re.S)
    return [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", x))).strip() for x in m]


def follow(c, loc, limit=40):
    page, st = "", None
    for _ in range(limit):
        st, h, page = c.get(loc)
        nxt = raw_location(h)
        if st in (301, 302, 303) and nxt:
            loc = nxt
            continue
        m = re.search(r'http-equiv="Refresh" content="0; URL=([^"]*/batch[^"]*)"', page)
        if m:
            loc = html.unescape(m.group(1))
            continue
        break
    return st, loc, page


def multipart(fields, files):
    boundary = "----rupal%s" % uuid.uuid4().hex
    out = b""
    for k, v in fields.items():
        out += ("--%s\r\nContent-Disposition: form-data; name=\"%s\"\r\n\r\n%s\r\n"
                % (boundary, k, v)).encode()
    for k, (name, data) in files.items():
        out += ("--%s\r\nContent-Disposition: form-data; name=\"%s\"; filename=\"%s\"\r\n"
                "Content-Type: application/octet-stream\r\n\r\n" % (boundary, k, name)).encode()
        out += data + b"\r\n"
    out += ("--%s--\r\n" % boundary).encode()
    return "multipart/form-data; boundary=%s" % boundary, out


def post_multipart(c, path, fields, files):
    import urllib.request
    ctype, body = multipart(fields, files)
    headers = {"Content-Type": ctype, "Host": HOST}
    req = urllib.request.Request(c.base + path, data=body, method="POST", headers=headers)
    try:
        resp = c.opener.open(req, timeout=300)
        return resp.status, dict(resp.headers), resp.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read().decode("utf-8", "replace")


IMPORT = "/admin/config/regional/translate/import"
EXPORT = "/admin/config/regional/translate/export"


def import_po(c, values, filename="es.po", data=PO):
    st, h, page = c.get(IMPORT)
    f = c.form_fields(page, "locale-translate-import-form")
    f.update({"op": "Import"})
    f.update(values)
    files = {"files[file]": (filename, data)} if filename else {"files[file]": ("", b"")}
    st, h, page = post_multipart(c, IMPORT, f, files)
    out = {"status": st, "location": location(h)}
    if st in (302, 303):
        st2, final, page = follow(c, raw_location(h))
        out.update({"final": final, "final_status": st2, "messages": messages(page)})
    else:
        out.update({"messages": messages(page), "errors": errors(page)})
    return out


DATE = re.compile(r'^"(POT-Creation-Date|PO-Revision-Date): .*\\n"$', re.M)


def export_po(c, values):
    st, h, page = c.get(EXPORT)
    f = c.form_fields(page, "locale-translate-export-form")
    f.update({"op": "Export"})
    f.update(values)
    st, h, body = c.post(EXPORT, f)
    h = {k.title(): v for k, v in h.items()}
    keep = ("Content-Type", "Content-Disposition", "Cache-Control", "Accept-Ranges",
            "Content-Length")
    headers = {k: v for k, v in h.items() if k in keep}
    out = {"status": st, "headers": headers, "location": location(h)}
    if st == 200 and "attachment" in h.get("Content-Disposition", ""):
        out["body"] = DATE.sub(r'"\1: DATE\\n"', body).splitlines()
    elif st in (302, 303):
        st2, final, page = follow(c, raw_location(h))
        out.update({"final": final, "messages": messages(page)})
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


ALL = {"content_options[not_customized]": "1", "content_options[customized]": "1",
       "content_options[not_translated]": "1"}


def run_locale_import(c):
    return {
        "import": import_po(c, {"langcode": "es"}),
        # The same file again as customized strings, overwriting both kinds.
        "reimport": import_po(c, {"langcode": "es", "customized": "1",
                                  "overwrite_options[not_customized]": "1",
                                  "overwrite_options[customized]": "1"}),
    }


def run_locale_import_errors(c):
    return {
        "no-file": import_po(c, {"langcode": "es"}, filename=None),
        "extension": import_po(c, {"langcode": "es"}, filename="es.txt"),
        "malformed": import_po(c, {"langcode": "es"}, filename="bad.po",
                               data=b"msgid \"x\"\nmsgstr \"y\"\n"),
    }


CUSTOM_PO = (b'msgid ""\nmsgstr ""\n"Plural-Forms: nplurals=2; plural=(n != 1);\\n"\n\n'
             b'msgid "Rupal custom"\nmsgstr "Rupal propio"\n')


def drush_import(data, args):
    """`drush locale:import` (the same rows for both sides: the import form's configuration
    step differs on a PHP-installed site, see KNOWN)."""
    path = "/home/dev/rupal-ref/p13e_import.po"
    with open(path, "wb") as f:
        f.write(data)
    os.chmod(path, 0o644)
    try:
        drush("locale:import es /var/www/html/p13e_import.po %s" % args)
    finally:
        os.remove(path)


def run_locale_export(c):
    out = {"before-import": export_po(c, dict(ALL, langcode="es"))}
    drush_import(PO, "")
    drush_import(CUSTOM_PO, "--type=customized")
    out["all"] = export_po(c, dict(ALL, langcode="es"))
    out["translated"] = export_po(c, {"langcode": "es", "content_options[not_customized]": "1",
                                      "content_options[customized]": "1"})
    out["customized"] = export_po(c, {"langcode": "es", "content_options[customized]": "1"})
    out["not-customized"] = export_po(c, {"langcode": "es",
                                          "content_options[not_customized]": "1"})
    out["untranslated"] = export_po(c, {"langcode": "es",
                                        "content_options[not_translated]": "1"})
    out["none"] = export_po(c, {"langcode": "es"})
    out["template"] = export_po(c, dict(ALL, langcode="system"))
    return out


MEDIA_ADD = "/admin/structure/media/add"


def media_form_id(path):
    return "media-type-add-form" if path.endswith("/add") else "media-type-edit-form"


def media_post(c, path, values, page=None):
    """One no-JS submit of the media type form (from `page`, else a fresh GET)."""
    if page is None:
        st, h, page = c.get(path)
    f = c.form_fields(page, media_form_id(path))
    f.update(values)
    st, h, page = c.post(path, f)
    out = {"status": st, "location": location(h)}
    if st in (302, 303):
        st2, final, page2 = follow(c, raw_location(h))
        out.update({"final": final, "final_status": st2, "messages": messages(page2)})
    else:
        out.update({"messages": messages(page), "errors": errors(page),
                    "fields": sorted(set(re.findall(
                        r'name="((?:source|source_configuration|field_map|options|language_configuration)'
                        r'[^"]*)"', page)))})
    return out, page


def media_add(values, source, extra):
    def run(c):
        out = {}
        # No JavaScript: "Save" is a button that rebuilds the form with the source's settings.
        out["choose"], page = media_post(c, MEDIA_ADD, dict(values, source=source, op="Save"))
        merged = dict(values, source=source, op="Save")
        merged.update(extra)
        out["save"], _ = media_post(c, MEDIA_ADD, merged, page)
        return out
    return run


def run_media_add_errors(c):
    out = {}
    out["no-source"], _ = media_post(c, MEDIA_ADD, {"label": "x", "id": "x", "op": "Save"})
    out["no-label"], page = media_post(c, MEDIA_ADD, {"source": "image", "op": "Save"})
    out["existing-id"], _ = media_post(c, MEDIA_ADD, {"label": "Image", "id": "image",
                                                     "source": "image", "op": "Save"})
    return out


def run_media_edit(c):
    path = "/admin/structure/media/manage/document"
    out = {}
    out["save"], _ = media_post(c, path, {
        "label": "Document file", "description": "Changed.",
        "field_map[name]": "name", "field_map[mimetype]": "_none", "field_map[filesize]": "_none",
        "options[status]": "status", "options[new_revision]": "new_revision",
        "options[queue_thumbnail_downloads]": "queue_thumbnail_downloads",
        "language_configuration[langcode]": "es",
        "language_configuration[language_alterable]": "1",
        "language_configuration[content_translation]": "1", "op": "Save"})
    return out


def run_media_ajax(c):
    st, h, page = c.get(MEDIA_ADD)
    f = c.form_fields(page, "media-type-add-form")
    f.update({"label": "", "source": "file", "_triggering_element_name": "source",
              "_drupal_ajax": "1"})
    # ajax.js sends the page's `ajaxPageState`.
    m = re.search(r'data-drupal-selector="drupal-settings-json">(.*?)</script>', page, re.S)
    state = json.loads(m.group(1)).get("ajaxPageState", {}) if m else {}
    for k in ("theme", "theme_token", "libraries"):
        if k in state:
            f["ajax_page_state[%s]" % k] = state[k]
    st, h, body = c.post(MEDIA_ADD + "?ajax_form=1&_wrapper_format=drupal_ajax", f)
    try:
        commands = json.loads(body)
    except ValueError:
        return {"status": st, "body": body[:300]}
    # The asset commands (`settings`, `add_css`, `add_js`) carry each side's own libraries.
    return {"status": st, "commands": [[x.get("command"), x.get("selector"), x.get("method")]
                                       for x in commands
                                       if x.get("command") in ("insert", "update_build_id")],
            "fields": sorted(set(re.findall(
                r'name="((?:source_configuration|field_map)[^"]*)"',
                "".join(x.get("data") or "" for x in commands if isinstance(x.get("data"), str)))))}


SCENARIOS = {
    "locale-import": as_admin(run_locale_import),
    "locale-import-errors": as_admin(run_locale_import_errors),
    "locale-export": as_admin(run_locale_export),
    # A new field storage (`- Create -`: field_media_image_1), the fields mapped, published.
    "media-add-image": as_admin(media_add(
        {"label": "Rupal photo", "id": "rupal_photo", "description": "Photos of the journey."},
        "image",
        {"source_configuration[source_field]": "", "field_map[name]": "name",
         "field_map[width]": "_none", "field_map[height]": "_none",
         "field_map[mimetype]": "_none", "field_map[filesize]": "_none",
         "options[status]": "status", "options[new_revision]": "new_revision",
         "language_configuration[langcode]": "site_default"})),
    # The existing storage of `document`, not published (a base field override), the
    # language selector shown.
    "media-add-document": as_admin(media_add(
        {"label": "Rupal file", "id": "rupal_file", "description": ""},
        "file",
        {"source_configuration[source_field]": "field_media_document",
         "field_map[name]": "_none", "field_map[mimetype]": "_none",
         "field_map[filesize]": "_none",
         "language_configuration[langcode]": "en",
         "language_configuration[language_alterable]": "1"})),
    "media-add-audio": as_admin(media_add(
        {"label": "Rupal audio", "id": "rupal_audio", "description": ""},
        "audio_file",
        {"source_configuration[source_field]": "", "options[status]": "status",
         "language_configuration[langcode]": "site_default"})),
    "media-add-video": as_admin(media_add(
        {"label": "Rupal video", "id": "rupal_video", "description": ""},
        "video_file",
        {"source_configuration[source_field]": "", "options[status]": "status",
         "language_configuration[langcode]": "site_default"})),
    "media-add-oembed": as_admin(media_add(
        {"label": "Rupal remote", "id": "rupal_remote", "description": ""},
        "oembed:video",
        {"source_configuration[source_field]": "",
         "source_configuration[thumbnails_directory]": "public://oembed_thumbnails/rupal",
         "source_configuration[providers][YouTube]": "YouTube",
         "field_map[title]": "name", "options[status]": "status",
         "language_configuration[langcode]": "site_default"})),
    "media-add-errors": as_admin(run_media_add_errors),
    "media-edit": as_admin(run_media_edit),
    "media-ajax": as_admin(run_media_ajax),
}


# Differences that are known and listed apart (not counted): the configuration step of an
# import on a PHP-installed site. Rupal's LocaleConfigManager reads the shipped configuration of
# the extensions from its crates: Rupal's own default config of demo_umami and no config
# of the umami theme, so other config objects get `language.es` translations and
# `configuration` locations than PHP's.
KNOWN = (".rows.config_translations", ".rows.locales_location_counts")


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
    if not os.environ.get("P13E_SKIP_SEED"):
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
        known = [x for x in d if x.startswith(KNOWN)]
        d = [x for x in d if not x.startswith(KNOWN)]
        if known:
            print("%s: %d known differences (KNOWN): %s" % (
                name, len(known), ", ".join(x.split("\n")[0] for x in known)))
        total += len(d)
        print("%s: %d differences" % (name, len(d)))
        for line in d[:40]:
            print("  " + line)
    restore()
    print("TOTAL %d differences in %d scenarios" % (total, len(names)))
    sys.exit(1 if total else 0)


if __name__ == "__main__":
    main()
