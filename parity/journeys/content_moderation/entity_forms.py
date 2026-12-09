"""Content moderation on the forms of terms, content blocks and media
, on the scratch site of `scratch.sh up`
with `setup_entities.php` (the `editorial` workflow moderates `tags`,
`basic` and `image`).

  JOURNEY_HOST=<site> python3 -I entity_forms.py run <base url> <label> <out dir>
  python3 -I entity_forms.py compare <dir a> <label a> <dir b> <label b>

PHP and Rupal serve the same scratch database one after the other. For each
type, as admin, without JavaScript:
  1-add          the add form, "Save as" Draft (media: the image uploaded
                 with the no-JS Upload button first)
  2-publish      the edit form, "Change to" Published
  3-new-draft    the edit form, a new label (media: a new alt text), Draft: a
                 pending revision; the form redirects to the latest version route
  4-publish-latest  the moderation control (EntityModerationForm) of the
                 latest version page, "Apply" Published
  5-archive      the edit form, "Change to" Archived
After each step the rows of the entity tables, the revision tables, the four
`content_moderation_state*` tables and the journey's `watchdog` rows are
written to <out>/<type>-<step>.json, with the redirect. The status of the
latest version page after step 3 goes to <out>/<type>-latest-page.json. At the end
each entity is deleted through its delete form, the uploaded file removed.

`compare` masks entity, revision, moderation state and file IDs (order of
appearance per column family), UUIDs, times, host names, file names and the
run label.
"""
import html.parser
import http.cookiejar
import json
import os
import re
import subprocess
import sys
import urllib.parse
import urllib.request
import uuid

HOST = os.environ.get("JOURNEY_HOST", "cmf-scratch")
DB = HOST.replace("-", "_")
FILES = os.environ.get("JOURNEY_FILES", "/home/dev/rupal-ref/web/sites/%s/files" % HOST)
# The smallest valid PNG (1x1, transparent), as in the Rust test.
PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4"
    "890000000d49444154789c6300010000050001" "0d0a2db40000000049454e44ae426082"
)

TYPES = {
    "taxonomy_term": {
        "add": "/admin/structure/taxonomy/manage/tags/add",
        "add_form": "taxonomy-term-tags-form",
        "edit": "/taxonomy/term/%s/edit",
        "edit_form": "taxonomy-term-tags-form",
        "delete": "/taxonomy/term/%s/delete",
        "delete_form": "taxonomy-term-tags-delete-form",
        "latest": "/taxonomy/term/%s/latest",
        "label": "name",
        "id": "tid",
        "data": "taxonomy_term_field_data",
        "tables": [
            ("taxonomy_term_data", "tid"),
            ("taxonomy_term_revision", "tid"),
            ("taxonomy_term_field_data", "tid"),
            ("taxonomy_term_field_revision", "tid"),
            ("taxonomy_term__parent", "entity_id"),
            ("taxonomy_term_revision__parent", "entity_id"),
        ],
        "channel": "taxonomy",
    },
    "block_content": {
        "add": "/block/add/basic",
        "add_form": "block-content-basic-form",
        "edit": "/admin/content/block/%s",
        "edit_form": "block-content-basic-edit-form",
        "delete": "/admin/content/block/%s/delete",
        "delete_form": "block-content-basic-delete-form",
        "latest": "/admin/content/block/%s/latest",
        "label": "info",
        "id": "id",
        "data": "block_content_field_data",
        "tables": [
            ("block_content", "id"),
            ("block_content_revision", "id"),
            ("block_content_field_data", "id"),
            ("block_content_field_revision", "id"),
            ("block_content__body", "entity_id"),
            ("block_content_revision__body", "entity_id"),
        ],
        "channel": "block_content",
    },
    "media": {
        "add": "/media/add/image",
        "add_form": "media-image-add-form",
        "edit": "/media/%s/edit",
        "edit_form": "media-image-edit-form",
        "delete": "/media/%s/delete",
        "delete_form": "media-image-delete-form",
        "latest": "/media/%s/edit/latest",
        "label": "name",
        "id": "mid",
        "data": "media_field_data",
        "tables": [
            ("media", "mid"),
            ("media_revision", "mid"),
            ("media_field_data", "mid"),
            ("media_field_revision", "mid"),
            ("media__field_media_image", "entity_id"),
            ("media_revision__field_media_image", "entity_id"),
        ],
        "channel": "media",
    },
}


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


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


class FormParser(html.parser.HTMLParser):
    """The successful controls of one form, like a browser without JS."""

    def __init__(self, form_id):
        super().__init__(convert_charrefs=True)
        self.form_id, self.inside, self.fields = form_id, False, []
        self.textarea = self.select = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.inside = a.get("id") == self.form_id
        elif not self.inside:
            return
        elif tag == "input" and a.get("name") and "disabled" not in a:
            t = a.get("type", "text")
            if t in ("checkbox", "radio"):
                if "checked" in a:
                    self.fields.append((a["name"], a.get("value", "on")))
            elif t not in ("submit", "button", "file", "image", "reset"):
                self.fields.append((a["name"], a.get("value", "")))
        elif tag == "textarea":
            self.textarea = [a.get("name"), ""]
        elif tag == "select" and a.get("name"):
            self.select = [a["name"], None]
        elif tag == "option" and self.select is not None:
            if "selected" in a or self.select[1] is None:
                self.select[1] = a.get("value", "")

    def handle_endtag(self, tag):
        if tag == "form":
            self.inside = False
        elif tag == "textarea" and self.textarea:
            self.fields.append(tuple(self.textarea))
            self.textarea = None
        elif tag == "select" and self.select is not None:
            self.fields.append((self.select[0], self.select[1] or ""))
            self.select = None

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data


class Client:
    def __init__(self, base):
        self.base = base.rstrip("/")
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
            urllib.request.ProxyHandler({}), NoRedirect(),
        )

    def request(self, path, body=None, ctype=None):
        headers = {"Host": HOST}
        if ctype:
            headers["Content-Type"] = ctype
        req = urllib.request.Request(self.base + path, data=body, headers=headers)
        try:
            with self.opener.open(req) as r:
                return r.status, r.read().decode("utf-8", "replace"), {k.lower(): v for k, v in r.headers.items()}
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace"), {k.lower(): v for k, v in e.headers.items()}

    def submit(self, path, page, form_id, values, button, files=None):
        p = FormParser(form_id)
        p.feed(page)
        if not p.fields:
            raise SystemExit("form %s not found on %s" % (form_id, path))
        over = dict(values)
        fields = [(n, over.pop(n, v)) for n, v in p.fields] + list(over.items()) + [button]
        if files is None:
            return self.request(path, urllib.parse.urlencode(fields).encode(), "application/x-www-form-urlencoded")
        b = "----journey" + uuid.uuid4().hex
        body = b""
        for n, v in fields:
            body += ('--%s\r\nContent-Disposition: form-data; name="%s"\r\n\r\n' % (b, n)).encode() + v.encode() + b"\r\n"
        for n, (fname, data, mime) in files.items():
            body += ('--%s\r\nContent-Disposition: form-data; name="%s"; filename="%s"\r\nContent-Type: %s\r\n\r\n'
                     % (b, n, fname, mime)).encode() + data + b"\r\n"
        body += ("--%s--\r\n" % b).encode()
        return self.request(path, body, "multipart/form-data; boundary=" + b)

    def get_submit(self, path, form_id, values, button):
        status, page, h = self.request(path)
        if status != 200:
            raise SystemExit("GET %s: %s %s" % (path, status, h.get("x-rupal-not-implemented-reason", "")))
        return self.submit(path, page, form_id, values, button)


def dump(t, eid, wid):
    out = {}
    for table, col in t["tables"]:
        out[table] = sql("SELECT * FROM %s WHERE %s = %s ORDER BY 1, 2, 3, 4, 5" % (table, col, eid))
    cms = ("(SELECT id FROM content_moderation_state_field_data WHERE content_entity_type_id = '%s' "
           "AND content_entity_id = %s)" % (t["type"], eid))
    for table, order in (
        ("content_moderation_state", "id"),
        ("content_moderation_state_revision", "revision_id"),
        ("content_moderation_state_field_data", "id"),
        ("content_moderation_state_field_revision", "revision_id"),
    ):
        out[table] = sql("SELECT * FROM %s WHERE id IN %s ORDER BY %s" % (table, cms, order))
    out["watchdog"] = sql(
        "SELECT type, message, variables, severity, link FROM watchdog WHERE wid > %s AND type = '%s' ORDER BY wid"
        % (wid, t["channel"]))
    return out


def check(status, headers, body, what):
    if status not in (302, 303):
        m = re.findall(r'(?:messages__content|form-item__error-message|role="alert").*?</div>', body, re.S)
        raise SystemExit("%s: %s %s %s" % (what, status, headers.get("x-rupal-not-implemented-reason", ""),
                                            [re.sub(r"<[^>]+>", " ", x)[:200] for x in m][:3]))
    return re.sub(r"^https?://[^/]+", "", headers.get("location", ""))


def run(base, label, out):
    os.makedirs(out, exist_ok=True)
    c = Client(base)
    st, page, _ = c.request("/user/login")
    st, _, h = c.submit("/user/login", page, "user-login-form", {"name": "admin", "pass": "admin"}, ("op", "Log in"))
    if st not in (302, 303):
        raise SystemExit("login: %s" % st)
    created = []
    fid = None
    try:
        for ty, t in TYPES.items():
            t["type"] = ty
            wid = sql("SELECT COALESCE(MAX(wid), 0) AS m FROM watchdog")[0]["m"]
            name = "cmf %s %s" % (ty, label)
            label_field = "%s[0][value]" % t["label"]
            values = {label_field: name, "moderation_state[0][state]": "draft"}
            # The image form display has no `name` widget: the name comes
            # from the file, the new draft changes the alt text.
            change = {label_field: name + " v2"}
            if ty == "media":
                name = "cmf-%s.png" % label
                values = {"moderation_state[0][state]": "draft"}
                change = {"field_media_image[0][alt]": "cmf alt v2"}
            st, page, h = c.request(t["add"])
            if st != 200:
                raise SystemExit("GET %s: %s %s" % (t["add"], st, h.get("x-rupal-not-implemented-reason", "")))
            if ty == "media":
                fname = "cmf-%s.png" % label
                st, page, h = c.submit(t["add"], page, t["add_form"], {}, ("field_media_image_0_upload_button", "Upload"),
                                       files={"files[field_media_image_0]": (fname, PNG, "image/png")})
                m = re.search(r'name="field_media_image\[0\]\[fids\]" value="(\d+)"', page)
                if st != 200 or not m:
                    raise SystemExit("media upload: %s" % st)
                fid = m.group(1)
                values["field_media_image[0][alt]"] = "cmf alt"
            st, body, h = c.submit(t["add"], page, t["add_form"], values, ("op", "Save"))
            loc = check(st, h, body, ty + " add")
            eid = sql("SELECT %s AS i FROM %s WHERE %s = '%s'" % (t["id"], t["data"], t["label"], name))[0]["i"]
            created.append((ty, eid))
            edit = t["edit"] % eid

            def step(s, location):
                d = dump(t, eid, wid)
                d["redirect"] = [{"location": location.replace("/%s" % eid, "/#")}]
                json.dump(d, open(os.path.join(out, "%s-%s.json" % (ty, s)), "w"), indent=1)
                print(ty, s, location)

            step("1-add", loc)
            st, body, h = c.get_submit(edit, t["edit_form"], {"moderation_state[0][state]": "published"}, ("op", "Save"))
            step("2-publish", check(st, h, body, ty + " publish"))
            st, body, h = c.get_submit(edit, t["edit_form"], dict(change, **{"moderation_state[0][state]": "draft"}),
                                       ("op", "Save"))
            loc = check(st, h, body, ty + " new draft")
            step("3-new-draft", loc)
            st, page, h = c.request(t["latest"] % eid)
            json.dump({"status": st, "reason": h.get("x-rupal-not-implemented-reason", "")},
                      open(os.path.join(out, "%s-latest-page.json" % ty), "w"))
            print(ty, "latest version page", st, h.get("x-rupal-not-implemented-reason", ""))
            if st != 200:
                raise SystemExit("%s latest version page: %s" % (ty, st))
            st, body, h = c.submit(t["latest"] % eid, page, "content-moderation-entity-moderation-form",
                                   {"new_state": "published"}, ("op", "Apply"))
            step("4-publish-latest", check(st, h, body, ty + " publish latest"))
            st, body, h = c.get_submit(edit, t["edit_form"], {"moderation_state[0][state]": "archived"}, ("op", "Save"))
            step("5-archive", check(st, h, body, ty + " archive"))
    finally:
        for ty, eid in created:
            t = TYPES[ty]
            st, body, h = c.get_submit(t["delete"] % eid, t["delete_form"], {"confirm": "1"}, ("op", "Delete"))
            left = sql("SELECT COUNT(*) AS n FROM content_moderation_state_field_revision WHERE content_entity_type_id = '%s' "
                       "AND content_entity_id = %s" % (ty, eid))[0]["n"]
            print("delete", ty, eid, st, "moderation state revisions left:", left)
        if fid:
            for row in sql("SELECT uri FROM file_managed WHERE fid = %s" % fid):
                p = os.path.join(FILES, row["uri"].replace("public://", "", 1))
                if os.path.isfile(p):
                    os.remove(p)
            sql("DELETE FROM file_usage WHERE fid = %s" % fid)
            sql("DELETE FROM file_managed WHERE fid = %s" % fid)
        st, page, _ = c.request("/user/logout/confirm")
        c.submit("/user/logout/confirm", page, "user-logout-confirm", {}, ("op", "Log out"))


FAMILIES = {
    "tid": "e", "id": "e", "mid": "e", "entity_id": "e", "content_entity_id": "e",
    "revision_id": "r", "vid": "r", "content_entity_revision_id": "r",
    "field_media_image_target_id": "f", "thumbnail__target_id": "f",
}
CMS = {"id": "ci", "revision_id": "cr"}
MASK = {"uuid", "changed", "created", "revision_created", "revision_timestamp", "timestamp", "hostname"}


def norm(dump, label):
    maps = {}

    def idmap(kind, v):
        if v in ("0", "NULL", ""):
            return v
        m = maps.setdefault(kind, {})
        return m.setdefault(v, "#%s%d" % (kind, len(m) + 1))

    out = {}
    for t, rows in dump.items():
        nrows = []
        for r in rows:
            n = {}
            for k, v in r.items():
                if k in MASK:
                    v = "*" if v not in ("NULL", "", "0") else v
                elif t.startswith("content_moderation_state") and k in CMS:
                    v = idmap(CMS[k], v)
                elif k in FAMILIES:
                    v = idmap(FAMILIES[k], v)
                elif isinstance(v, str):
                    v = v.replace(label, "X")
                    v = re.sub(r's:\d+:"([^"]*X[^"]*)"', r's:*:"\1"', v)
                    # The entity ID in the watchdog links.
                    v = re.sub(r"(/taxonomy/term/|/admin/content/block/|/media/)\d+", r"\1#", v)
                n[k] = v
            nrows.append(n)
        out[t] = nrows
    return out


def compare(a_dir, la, b_dir, lb):
    equal = total = 0
    for f in sorted(os.listdir(a_dir)):
        if not f.endswith(".json") or f.endswith("-latest-page.json"):
            continue
        a = norm(json.load(open(os.path.join(a_dir, f))), la)
        if not os.path.exists(os.path.join(b_dir, f)):
            print("MISSING", f)
            total += len(a)
            continue
        b = norm(json.load(open(os.path.join(b_dir, f))), lb)
        for t in a:
            total += 1
            if a[t] == b.get(t):
                equal += 1
                print("equal", f, t, len(a[t]))
            else:
                print("DIFF ", f, t, len(a[t]), len(b.get(t, [])))
                for i in range(max(len(a[t]), len(b.get(t, [])))):
                    ra = a[t][i] if i < len(a[t]) else {}
                    rb = b[t][i] if i < len(b.get(t, [])) else {}
                    if ra != rb:
                        print("   row", i, {k: (ra.get(k), rb.get(k)) for k in sorted(set(ra) | set(rb)) if ra.get(k) != rb.get(k)})
    for f in sorted(os.listdir(a_dir)):
        if f.endswith("-latest-page.json"):
            pa = json.load(open(os.path.join(a_dir, f)))
            pb = json.load(open(os.path.join(b_dir, f))) if os.path.exists(os.path.join(b_dir, f)) else {}
            print("latest version page", f, "php", pa.get("status"), "rupal", pb.get("status"), pb.get("reason", ""))
    print("%d/%d tables equal" % (equal, total))


if __name__ == "__main__":
    if sys.argv[1] == "run":
        run(*sys.argv[2:5])
    else:
        compare(*sys.argv[2:6])
