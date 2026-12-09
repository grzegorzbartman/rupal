#!/usr/bin/env python3
"""The admin forms submitted the same way (no JS, plain
form posts) on PHP and on Rupal; the config rows are compared afterwards by
compare.py. Usage: journey.py <base url> [host header] <steps...>"""
import html.parser
import re
import sys
import urllib.parse

import requests

BASE = sys.argv[1]
HOST = sys.argv[2] if len(sys.argv) > 2 and not sys.argv[2].startswith("step") else None
STEPS = [a for a in sys.argv[2:] if a.startswith("step")] or None

s = requests.Session()
s.trust_env = False
if HOST:
    s.headers["Host"] = HOST


class Forms(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.forms = []
        self.cur = None
        self.select = None
        self.textarea = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            self.cur = {"id": a.get("id"), "action": a.get("action"), "fields": [], "buttons": []}
            self.forms.append(self.cur)
        if self.cur is None:
            return
        if tag == "input":
            t = a.get("type", "text")
            name = a.get("name")
            if not name:
                return
            if t in ("submit", "image"):
                self.cur["buttons"].append((name, a.get("value", ""), a.get("id")))
            elif t in ("checkbox", "radio"):
                if "checked" in a:
                    self.cur["fields"].append([name, a.get("value", "on"), t, "disabled" in a])
                else:
                    self.cur["fields"].append([name, None, t, "disabled" in a])
            elif t != "file":
                self.cur["fields"].append([name, a.get("value", ""), t, "disabled" in a])
        elif tag == "select":
            self.select = [a.get("name"), None, "select", "disabled" in a, None]
            self.cur["fields"].append(self.select)
        elif tag == "option" and self.select is not None:
            if self.select[4] is None:
                self.select[4] = a.get("value", "")
            if "selected" in a:
                self.select[1] = a.get("value", "")
        elif tag == "textarea":
            self.textarea = [a.get("name"), "", "textarea", "disabled" in a]
            self.cur["fields"].append(self.textarea)

    def handle_endtag(self, tag):
        if tag == "form":
            self.cur = None
        if tag == "select" and self.select is not None:
            if self.select[1] is None:
                self.select[1] = self.select[4]
            self.select = None
        if tag == "textarea":
            self.textarea = None

    def handle_data(self, data):
        if self.textarea is not None:
            self.textarea[1] += data


def url(path):
    return BASE + path


def follow(r):
    while r.status_code in (301, 302, 303):
        loc = urllib.parse.urlsplit(r.headers["Location"])
        target = loc.path + ("?" + loc.query if loc.query else "")
        r = s.get(url(target), allow_redirects=False)
    return r


def get(path):
    return follow(s.get(url(path), allow_redirects=False))


def submit(path, form_id, values, button=None, expect=None):
    r = get(path)
    p = Forms()
    p.feed(r.text)
    form = next((f for f in p.forms if f["id"] == form_id), None)
    if form is None:
        raise SystemExit(f"{path}: no form {form_id} (status {r.status_code}; forms {[f['id'] for f in p.forms]})")
    data = []
    seen = set()
    for name, value, t, disabled in (f[:4] for f in form["fields"]):
        if disabled:
            continue
        if name in values:
            if name in seen:
                continue
            seen.add(name)
            v = values[name]
            if v is None or v is False:
                continue
            data.append((name, "1" if v is True else v))
        elif value is not None:
            data.append((name, value))
    for name, v in values.items():
        if name not in seen and not any(f[0] == name for f in form["fields"]) and v not in (None, False):
            data.append((name, "1" if v is True else v))
    if button is not None:
        b = next((b for b in form["buttons"] if b[1] == button), None)
        if b is None:
            raise SystemExit(f"{path}: no button {button} in {form['buttons']}")
        data.append((b[0], b[1]))
    action = form["action"] or path
    r2 = follow(s.post(url(action) if action.startswith("/") else action, data=data, allow_redirects=False))
    msgs = re.findall(r'(?s)<div[^>]*(?:messages|r-message)[^>]*>(.*?)</div>', r2.text)
    text = re.sub(r"<[^>]+>", " ", " ".join(msgs))
    text = re.sub(r"\s+", " ", text).strip()
    print(f"  {path} [{form_id}] -> {r2.status_code} {r2.url.replace(BASE, '')} :: {text[:160]}")
    if r2.status_code >= 400:
        raise SystemExit(f"failed: {r2.status_code}\n{r2.text[:2000]}")
    if expect and expect not in r2.text:
        raise SystemExit(f"expected text missing: {expect}")
    return r2


def login():
    submit("/user/login", "user-login-form", {"name": "admin", "pass": "admin"}, "Log in")


def step_permissions():
    # Grant two permissions to content_editor, revoke one.
    submit("/admin/people/permissions", "user-admin-permissions", {
        "content_editor[administer url aliases]": True,
        "content_editor[access site reports]": True,
        "content_editor[access contextual links]": False,
    }, "Save permissions", "The changes have been saved.")


def step_roles():
    submit("/admin/people/roles/add", "user-role-form", {"label": "R17 Tester", "id": "r17_tester"}, "Save",
           "Role <em class=\"placeholder\">R17 Tester</em> has been added.")
    submit("/admin/people/permissions/r17_tester", "user-admin-permissions", {
        "r17_tester[create article content]": True,
        "r17_tester[use text format basic_html]": True,
        "r17_tester[administer comments]": True,
    }, "Save permissions", "The changes have been saved.")
    submit("/admin/people/roles/manage/r17_tester", "user-role-form", {"label": "R17 Tester renamed"}, "Save",
           "has been updated.")
    submit("/admin/people/roles/add", "user-role-form", {"label": "R17 Gone", "id": "r17_gone"}, "Save")
    submit("/admin/people/roles/manage/r17_gone/delete", "user-role-delete-form", {}, "Delete",
           "has been deleted.")
    # Weights: move r17_tester above content_editor.
    submit("/admin/people/roles", "user-admin-roles-form", {"entities[r17_tester][weight]": "-5"}, "Save",
           "The role settings have been updated.")
    # Module specific form: node and user permissions only.
    submit("/admin/people/permissions/module/node,user", "user-admin-permissions", {
        "authenticated[view own unpublished content]": True,
    }, "Save permissions", "The changes have been saved.")


def step_performance():
    submit("/admin/config/development/performance", "system-performance-settings", {
        "page_cache_maximum_age": "3600",
        "preprocess_css": False,
    }, "Save configuration", "The configuration options have been saved.")
    submit("/admin/config/development/performance", "system-clear-cache", {}, "Clear all caches", "Caches cleared.")


def step_date_formats():
    submit("/admin/config/regional/date-time/formats/add", "date-format-add-form",
           {"label": "R17 format", "id": "r17_format", "date_format_pattern": "Y-m-d H:i"}, "Add format",
           "Custom date format added.")
    submit("/admin/config/regional/date-time/formats/manage/r17_format", "date-format-edit-form",
           {"label": "R17 format edited", "date_format_pattern": " D, Y-m-d "}, "Save format",
           "Custom date format updated.")
    submit("/admin/config/regional/date-time/formats/add", "date-format-add-form",
           {"label": "R17 gone", "id": "r17_gone", "date_format_pattern": "Y"}, "Add format")
    submit("/admin/config/regional/date-time/formats/manage/r17_gone/delete", "date-format-delete-form", {},
           "Delete", "has been deleted.")


def step_path_alias():
    submit("/admin/config/search/path/add", "path-alias-form", {
        "path[0][value]": "/user/1", "alias[0][value]": "/r17-admin"}, "Save", "The alias has been saved.")
    submit("/admin/config/search/path/add", "path-alias-form", {
        "path[0][value]": "/user/login", "alias[0][value]": "/r17-two"}, "Save", "The alias has been saved.")
    # Validation: no leading slash, a used alias.
    r = submit("/admin/config/search/path/add", "path-alias-form", {
        "path[0][value]": "/user/password", "alias[0][value]": "r17-bad"}, "Save", "The alias path has to start with a slash.")
    r = submit("/admin/config/search/path/add", "path-alias-form", {
        "path[0][value]": "/user/password", "alias[0][value]": "/r17-two"}, "Save", "is already in use in this language.")
    ids = sorted(set(int(m) for m in re.findall(r'/admin/config/search/path/edit/(\d+)', get("/admin/config/search/path?search=r17").text)))
    print("  alias ids", ids)
    submit(f"/admin/config/search/path/edit/{ids[0]}", "path-alias-form", {
        "alias[0][value]": "/r17-admin-renamed/ "}, "Save", "The alias has been saved.")
    submit(f"/admin/config/search/path/delete/{ids[1]}", "path-alias-delete-form", {}, "Delete", "has been deleted.")
    r = submit("/admin/config/search/path", "path-admin-filter-form", {"filter": "renamed"}, "Filter", "/r17-admin-renamed")


def effect_ids(style):
    html = get(f"/admin/config/media/image-styles/manage/{style}").text
    return list(dict.fromkeys(re.findall(r'/image-styles/manage/' + style + r'/effects/([0-9a-f-]{36})', html)))


def step_image_styles():
    submit("/admin/config/media/image-styles/add", "image-style-add-form",
           {"label": "R17 Style", "name": "r17_style"}, "Create new style", "Style <em class=\"placeholder\">R17 Style</em> was created.")
    edit = "/admin/config/media/image-styles/manage/r17_style"
    r = submit(edit, "image-style-edit-form", {"new": "image_scale"}, "Add")
    print("  ->", r.url.replace(BASE, ""))
    submit(r.url.replace(BASE, ""), "image-effect-form",
           {"data[width]": "100", "data[height]": "50", "data[upscale]": True}, "Add effect",
           "The image effect was successfully applied.")
    submit(edit, "image-style-edit-form", {"new": "image_desaturate"}, "Add", "The image effect was successfully applied.")
    r = submit(edit, "image-style-edit-form", {"new": "image_convert"}, "Add")
    submit(r.url.replace(BASE, ""), "image-effect-form", {"data[extension]": "webp"}, "Add effect",
           "The image effect was successfully applied.")
    ids = effect_ids("r17_style")
    print("  effects", ids)
    submit(f"{edit}/effects/{ids[0]}", "image-effect-form", {"data[width]": "120"}, "Update effect",
           "The image effect was successfully applied.")
    # Reorder: the desaturate effect (no edit link) first; rename the style.
    html = get(edit).text
    weights = re.findall(r'name="effects\[([0-9a-f-]{36})\]\[weight\]"', html)
    print("  weight rows", weights)
    values = {"label": "R17 Style edited"}
    for i, u in enumerate(weights):
        values[f"effects[{u}][weight]"] = str(len(weights) - i)
    submit(edit, "image-style-edit-form", values, "Save", "Changes to the style have been saved.")
    delete_links = re.findall(r'/effects/([0-9a-f-]{36})/delete', get(edit).text)
    conv = [u for u in delete_links if u not in ids[:1]]
    submit(f"{edit}/effects/{ids[1]}/delete", "image-effect-delete-form", {}, "Delete", "has been deleted.")
    submit(f"{edit}/flush", "image-style-flush-form", {}, "Flush", "has been flushed.")
    submit("/admin/config/media/image-styles/add", "image-style-add-form",
           {"label": "R17 Gone", "name": "r17_gone_style"}, "Create new style")
    submit("/admin/config/media/image-styles/manage/r17_gone_style/delete", "image-style-delete-form", {}, "Delete",
           "has been deleted.")


def step_theme_settings():
    submit("/admin/appearance/settings", "system-theme-settings",
           {"toggle_comment_user_verification": False, "default_logo": False, "logo_path": "no/such/file.png"},
           "Save configuration", "The custom logo path is invalid.")
    submit("/admin/appearance/settings", "system-theme-settings",
           {"toggle_node_user_picture": False, "toggle_favicon": True, "default_favicon": False, "favicon_path": ""},
           "Save configuration", "The configuration options have been saved.")


def step_filter_formats():
    submit("/admin/config/content/formats", "filter-admin-overview",
           {"formats[full_html][weight]": "-5"}, "Save", "The text format ordering has been saved.")


def step_text_format_forms():
    # add, edit, validation, disable/enable, a format with and
    # without its editor.
    add = "/admin/config/content/formats/add"
    submit(add, "filter-format-add-form", {
        "name": "Adm2 Format", "format": "adm2_format",
        "roles[authenticated]": "authenticated",
        "filters[filter_html][status]": True, "filters[filter_url][status]": True,
        "filters[filter_html][settings][allowed_html]": "<p>  <em>\n<a href hreflang> <br>",
        "filters[filter_url][settings][filter_url_length]": "50",
    }, "Save configuration", "Added text format <em class=\"placeholder\">Adm2 Format</em>.")
    edit = "/admin/config/content/formats/manage/adm2_format"
    submit(edit, "filter-format-edit-form", {
        "name": " Adm2 Format edited ",
        "roles[authenticated]": False, "roles[content_editor]": "content_editor",
        "filters[filter_url][weight]": "-20", "filters[filter_autop][status]": True,
        "filters[filter_html][settings][filter_html_nofollow]": True,
    }, "Save configuration", "has been updated.")
    # Validation: a used name (case-insensitive), an editor without "Configure".
    submit(add, "filter-format-add-form", {"name": "basic HTML", "format": "adm2_dup"}, "Save configuration",
           "Text format names must be unique.")
    submit(add, "filter-format-add-form", {"name": "Adm2 Editor", "format": "adm2_editor",
                                           "editor[editor]": "ckeditor5"}, "Save configuration",
           "You must configure the selected text editor.")
    submit(f"{edit}/disable", "filter-format-disable-form", {}, "Disable", "Disabled text format")
    submit(f"{edit}/enable", "filter-format-enable-form", {}, "Enable", "Enabled text format")
    # A core format without an editor: a filter setting.
    submit("/admin/config/content/formats/manage/restricted_html", "filter-format-edit-form", {
        "filters[filter_html][settings][filter_html_nofollow]": True,
        "roles[content_editor]": "content_editor",
    }, "Save configuration", "has been updated.")
    # Not here: saving a format with CKEditor 5 (Rupal answers 501: PHP
    # regenerates allowed_html from the CKEditor 5 plugins and re-saves the
    # editor; selecting "None" for full_html's editor without JS answers 500
    # on PHP).


def step_comment_types():
    # add (with the comment_body field and displays), edit,
    # add + delete, the refused delete of a type that a field uses.
    add = "/admin/structure/comment/types/add"
    submit(add, "comment-type-add-form", {"label": "Adm2 Comments", "id": "adm2_comments",
                                          "target_entity_type_id": "node"}, "Save",
           "Comment type <em class=\"placeholder\">Adm2 Comments</em> has been added.")
    submit("/admin/structure/comment/manage/adm2_comments", "comment-type-edit-form",
           {"label": "Adm2 Comments edited", "description": "Comments of <b>adm2</b>."}, "Save",
           "has been updated.")
    submit(add, "comment-type-add-form", {"label": "Adm2 Gone", "id": "adm2_gone",
                                          "target_entity_type_id": "user"}, "Save", "has been added.")
    submit("/admin/structure/comment/manage/adm2_gone/delete", "comment-type-delete-form", {}, "Delete",
           "has been deleted.")


def step_responsive_image_styles():
    # add (back to the edit form), mappings of both types, a
    # validation error, duplicate, delete.
    base = "/admin/config/media/responsive-image-style"
    submit(f"{base}/add", "responsive-image-style-add-form",
           {"label": "Adm2 Responsive", "id": "adm2_responsive", "breakpoint_group": "responsive_image",
            "fallback_image_style": "thumbnail"}, "Save", "Responsive image style <em class=\"placeholder\">Adm2 Responsive</em> saved.")
    edit = f"{base}/adm2_responsive"
    k = "keyed_styles[responsive_image.viewport_sizing][1x]"
    submit(edit, "responsive-image-style-edit-form",
           {f"{k}[image_mapping_type]": "sizes", f"{k}[sizes]": "",
            f"{k}[sizes_image_styles][medium]": False}, "Save", "Provide a value for the sizes attribute.")
    submit(edit, "responsive-image-style-edit-form",
           {f"{k}[image_mapping_type]": "sizes", f"{k}[sizes]": "(min-width:700px) 700px, 100vw",
            f"{k}[sizes_image_styles][large]": "large", f"{k}[sizes_image_styles][medium]": "medium",
            "fallback_image_style": "medium"}, "Save", "saved.")
    submit(f"{base}/adm2_responsive/duplicate", "responsive-image-style-duplicate-form",
           {"label": "Adm2 Copy", "id": "adm2_copy"}, "Save", "saved.")
    submit(f"{base}/adm2_copy", "responsive-image-style-edit-form",
           {f"{k}[image_mapping_type]": "image_style", f"{k}[image_style]": "large"}, "Save", "saved.")
    submit(f"{base}/adm2_copy/delete", "responsive-image-style-delete-form", {}, "Delete",
           "has been deleted.")


def step_display_modes():
    # a view mode with a display copy, its edit (one bundle
    # unchecked, another checked), a form mode, delete of a mode with a display.
    base = "/admin/structure/display-modes"
    # Drupal 12's standard profile has no content type: two first.
    for t in ("adm2_a", "adm2_b"):
        submit("/admin/structure/types/add", "node-type-add-form", {"name": t.upper(), "type": t})
    get(f"{base}/view/add")
    submit(f"{base}/view/add/node", "entity-view-mode-add-form",
           {"label": "Adm2 View", "id": "adm2_view", "bundles_by_entity[adm2_a]": "adm2_a"}, "Save",
           "Saved the <em class=\"placeholder\">Adm2 View</em> view mode.")
    submit(f"{base}/view/manage/node.adm2_view", "entity-view-mode-edit-form",
           {"label": "Adm2 View edited", "description": "A mode.", "bundles_by_entity[adm2_a]": False,
            "bundles_by_entity[adm2_b]": "adm2_b"}, "Save", "Configure the")
    submit(f"{base}/form/add/user", "entity-form-mode-add-form", {"label": "Adm2 Form", "id": "adm2_form"},
           "Save", "Saved the")
    submit(f"{base}/view/add/node", "entity-view-mode-add-form",
           {"label": "Adm2 Gone", "id": "adm2_gone", "bundles_by_entity[adm2_b]": "adm2_b"}, "Save", "Saved the")
    submit(f"{base}/view/manage/node.adm2_gone/delete", "entity-view-mode-delete-form", {}, "Delete",
           "has been deleted.")


def step_permissions_ct_rest():
    # revision 8, on the second snapshot (language, content_translation,
    # rest installed; see README): the generated permissions on the pages
    # and a role save with them.
    import hashlib
    for path in ("/admin/people/permissions", "/admin/people/permissions/module/content_translation,rest"):
        html_text = get(path).text
        perms = sorted(set(re.findall(r'name="content_editor\[([^\]]+)\]"', html_text)))
        print(f"  {path}: {len(perms)} permissions, sha1 {hashlib.sha1(chr(10).join(perms).encode()).hexdigest()[:12]}")
    submit("/admin/people/permissions/content_editor", "user-admin-permissions", {
        "content_editor[translate adm2_ct node]": True,
        "content_editor[translate user]": True,
        "content_editor[restful get dblog]": True,
        "content_editor[create content translations]": True,
    }, "Save permissions", "The changes have been saved.")


def step_theme_settings_stark():
    # the settings of one theme (stark installed in the
    # snapshot): toggles, logo, an invalid favicon path.
    path = "/admin/appearance/settings/stark"
    submit(path, "system-theme-settings", {"toggle_node_user_picture": False, "default_logo": False,
                                          "logo_path": ""}, "Save configuration",
           "The configuration options have been saved.")
    submit(path, "system-theme-settings", {"default_favicon": False, "favicon_path": "no/such.ico"},
           "Save configuration", "The custom favicon path is invalid.")
    submit(path, "system-theme-settings", {"toggle_comment_user_verification": False, "default_logo": True},
           "Save configuration", "The configuration options have been saved.")


login()
names = STEPS or [n for n in globals() if n.startswith("step_")]
for n in names:
    print(n)
    globals()[n if n.startswith("step_") else "step_" + n[4:]]()
