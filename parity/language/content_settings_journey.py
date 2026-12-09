"""The submits of the content language settings form on PHP's demo_umami scratch site and on Rupal's demo site; the config rows after
each step.

python3 -I content_settings_journey.py <base url> <mysql:<db> | sqlite:<file>> <out.json>

JOURNEY_HOST sends the Host header of a sites-subdir scratch site. Each
step GETs the form, takes its successful controls (what a browser submits), changes some and
posts them; the step records the status, the redirect, the messages and the config rows
`language.content_settings.*`, `core.base_field_override.*` and `field.field.*` (PHP serialize()
data decoded), and the columns of the entity tables. Compare two outputs with
content_settings_rows.py.
"""
import html
import json
import os
import re
import sqlite3
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "journeys", "node"))
from nform_client import Client  # noqa: E402
import content_settings_controls as controls  # noqa: E402

PAGE = "/admin/config/regional/content-language"
TABLES = ["menu_link_content_data", "menu_link_content_field_revision", "users_field_data",
          "media_field_data", "media_field_revision", "node_field_data"]


def unserialize(b, i=0):
    t = b[i:i + 1]
    if t == b"N":
        return None, i + 2
    if t in (b"i", b"b", b"d"):
        j = b.index(b";", i)
        raw = b[i + 2:j].decode()
        v = int(raw) if t == b"i" else (raw == "1" if t == b"b" else float(raw))
        return v, j + 1
    if t == b"s":
        j = b.index(b":", i + 2)
        n = int(b[i + 2:j])
        return b[j + 2:j + 2 + n].decode("utf-8"), j + 2 + n + 2
    if t == b"a":
        j = b.index(b":", i + 2)
        n = int(b[i + 2:j])
        i = j + 2
        out = {}
        keys = []
        for _ in range(n):
            k, i = unserialize(b, i)
            v, i = unserialize(b, i)
            out[str(k)] = v
            keys.append(k)
        # Lists stay lists (0..n-1 integer keys).
        if keys == list(range(n)):
            out = [out[str(k)] for k in keys]
        return out, i + 1
    raise ValueError("unsupported %r at %d" % (t, i))


def rows(db):
    q = ("SELECT name, data FROM config WHERE collection = '' AND (name LIKE 'language.content_settings.%' "
         "OR name LIKE 'core.base_field_override.%' OR name LIKE 'field.field.%') ORDER BY name")
    out = {}
    if db.startswith("sqlite:"):
        c = sqlite3.connect(db[7:])
        for name, data in c.execute(q.replace("ORDER BY name", "")):
            out[name] = unserialize(bytes(data))[0]
        cols = {}
        for t in TABLES:
            cols[t] = [r[1] for r in c.execute("PRAGMA table_info(%s)" % t)]
    else:
        name = db[6:]
        res = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", "-N",
                              "-B", name, "-e", q.replace("data FROM", "HEX(data) FROM")],
                             capture_output=True, check=True)
        for line in res.stdout.decode().splitlines():
            n, h = line.split("\t")
            out[n] = unserialize(bytes.fromhex(h))[0]
        cols = {}
        for t in TABLES:
            res = subprocess.run(["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot",
                                  "-N", "-B", "-e",
                                  "SELECT column_name FROM information_schema.columns WHERE "
                                  "table_schema='%s' AND table_name='%s' ORDER BY ordinal_position"
                                  % (name, t)], capture_output=True, check=True)
            cols[t] = res.stdout.decode().split()
    return out, cols


MESSAGES = [
    r"Settings successfully updated\.",
    r"At least one field needs to be translatable to enable \S+ for translation\.",
    r"Translation is not supported if language is always one of: Not specified, Not applicable",
]


def messages(page):
    """The messages of the form in the page text (both sides' markup differs)."""
    text = re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", page)))
    found = []
    for m in MESSAGES:
        found += re.findall(m, text)
    return " | ".join(found)


def step(c, change, drop=()):
    st, h, page = c.get(PAGE)
    p = controls.Parser("language-content-settings-form")
    p.feed(page)
    fields = controls.successful(p.controls)
    for name, value in re.findall(r'name="(form_build_id|form_token)" value="([^"]*)"', page):
        fields.append([name, html.unescape(value)])
    fields = [f for f in fields if f[0] not in drop and f[0] not in change]
    for k, v in change.items():
        if v is not None:
            fields.append([k, v])
    fields.append(["op", "Save configuration"])
    st, h, body = c.post(PAGE, [tuple(f) for f in fields])
    loc = h.get("Location") or h.get("location")
    if st in (302, 303) and loc:
        loc = re.sub(r"^https?://[^/]+", "", loc)
        _, _, body = c.get(loc)
    return st, loc, messages(body)


STEPS = [
    ("unchanged", {}, ()),
    ("menu links: translation on, title only, Spanish default, selector shown", {
        "entity_types[menu_link_content]": "menu_link_content",
        "settings[menu_link_content][menu_link_content][translatable]": "1",
        "settings[menu_link_content][menu_link_content][settings][language][langcode]": "es",
        "settings[menu_link_content][menu_link_content][settings][language][language_alterable]": "1",
        "settings[menu_link_content][menu_link_content][fields][title]": "1",
    }, ("settings[menu_link_content][menu_link_content][fields][description]",
        "settings[menu_link_content][menu_link_content][fields][changed]")),
    ("basic page: interface language, no selector; audio: translation on, thumbnail alt only", {
        "settings[node][page][settings][language][langcode]": "current_interface",
        "settings[media][audio][translatable]": "1",
        "settings[media][audio][settings][content_translation][untranslatable_fields_hide]": "1",
        "settings[media][audio][columns][thumbnail][alt]": "alt",
    }, ("settings[node][page][settings][language][language_alterable]",
        "settings[media][audio][columns][thumbnail][title]",
        "settings[media][audio][fields][created]")),
    ("validation: user translation without a field", {
        "entity_types[user]": "user",
        "settings[user][user][translatable]": "1",
    }, ("settings[user][user][fields][changed]", "settings[user][user][fields][user_picture]")),
    ("validation: locked default language without selector", {
        "settings[taxonomy_term][tags][settings][language][langcode]": "zxx",
    }, ("settings[taxonomy_term][tags][settings][language][language_alterable]",)),
    ("media unchecked: no translation, no selector", {}, ("entity_types[media]",)),
    ("menu links off again", {}, ("entity_types[menu_link_content]",
                                   "settings[menu_link_content][menu_link_content][translatable]")),
]


def main():
    base, db, out = sys.argv[1], sys.argv[2], sys.argv[3]
    c = Client(base)
    c.login()
    result = []
    try:
        config, cols = rows(db)
        result.append({"step": "start", "config": config, "columns": cols})
        for name, change, drop in STEPS:
            st, loc, msg = step(c, change, drop)
            config, cols = rows(db)
            result.append({"step": name, "status": st, "location": loc, "messages": msg,
                           "config": config, "columns": cols})
            print(name, st, msg[:160], file=sys.stderr)
    finally:
        c.logout()
    with open(out, "w") as f:
        json.dump(result, f, indent=1, sort_keys=True)


if __name__ == "__main__":
    main()
