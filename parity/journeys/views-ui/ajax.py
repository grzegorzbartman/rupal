"""Views UI AJAX journey: the dialogs of the edit page as
the browser's `Drupal.ajax` sends them (`views_ui/js/ajax.js`: `a.views-ajax-link` and the
`viewsSetForm` command).

  ajax.py <base> <out> open <path>                    open the dialog of an edit page link
  ajax.py <base> <out> submit <path> <op> [k=v ...]   open it, then submit its form with <op>
  ajax.py <base> <out> chain <path> <op> [k=v ...] -- <op> [k=v ...] ...
                                                       submit, then submit each next dialog
  ajax.py <base> <out> edit <edit-path> <op> [k=v ...] POST the edit form (no JS), e.g.
                                                       "Add Page", "Delete Page", "Save"
  ajax.py <base> <out> nojs <path> <op> [k=v ...]     GET the no-JS form page, POST its form
                                                       (the redirect is printed, not followed)

<path> is the no-JS path of the link (`/admin/structure/views/nojs/display/content/page_1/title`);
the request goes to its `/ajax/` variant with `_wrapper_format=drupal_ajax`, `js=true`,
`_drupal_ajax=1` and the edit page's `ajax_page_state` (theme, token, libraries). The form
fields of a dialog are its own inputs (text, hidden, checked checkboxes and radios, selected
options); `k=v` overrides them, `k=` with nothing removes one (an unchecked checkbox).
Each JSON response is saved to <out>/<n>.json; the script logs in as admin and logs out in
`finally`. Environment: JOURNEY_HOST sends that Host header (a scratch site).
"""
import html
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "node"))
from nform_client import Client  # noqa: E402

base, out, step, path = sys.argv[1:5]
rest = sys.argv[5:]
os.makedirs(out, exist_ok=True)
counter = [0]


def save(name, text):
    counter[0] += 1
    with open(os.path.join(out, "%02d-%s" % (counter[0], name)), "w") as f:
        f.write(text)


def page_state(page):
    m = re.search(
        r'<script type="application/json" data-drupal-selector="drupal-settings-json">(.*?)</script>',
        page,
        re.S,
    )
    if not m:
        # A page of Rupal's own themes has no drupalSettings: the
        # request carries no ajax_page_state.
        return {}
    s = json.loads(m.group(1))["ajaxPageState"]
    return {
        "ajax_page_state[theme]": s["theme"],
        "ajax_page_state[theme_token]": s["theme_token"],
        "ajax_page_state[libraries]": s["libraries"],
    }


def form_inputs(fragment):
    """The successful controls of the first form in an HTML fragment (no buttons)."""
    m = re.search(r"<form\b.*?</form>", fragment, re.S)
    form = m.group(0) if m else fragment
    fields = []
    for tag in re.finditer(r"<input\b[^>]*>", form, re.S):
        t = tag.group(0)
        name = re.search(r'\bname="([^"]*)"', t)
        if not name:
            continue
        typ = (re.search(r'\btype="([^"]*)"', t) or [None, "text"])[1]
        if typ in ("submit", "button", "image", "file"):
            continue
        if typ in ("checkbox", "radio") and "checked" not in re.sub(r'"[^"]*"', '""', t):
            continue
        value = re.search(r'\bvalue="([^"]*)"', t)
        v = html.unescape(value.group(1)) if value else ("on" if typ in ("checkbox", "radio") else "")
        fields.append((html.unescape(name.group(1)), v))
    for sel in re.finditer(r"<select\b([^>]*)>(.*?)</select>", form, re.S):
        name = re.search(r'\bname="([^"]*)"', sel.group(1))
        if not name:
            continue
        opts = re.findall(r"<option\b([^>]*)>", sel.group(2))
        chosen = [o for o in opts if "selected" in re.sub(r'"[^"]*"', '""', o)] or opts[:1]
        for o in chosen:
            v = re.search(r'\bvalue="([^"]*)"', o)
            fields.append((html.unescape(name.group(1)), html.unescape(v.group(1)) if v else ""))
    for ta in re.finditer(r"<textarea\b([^>]*)>(.*?)</textarea>", form, re.S):
        name = re.search(r'\bname="([^"]*)"', ta.group(1))
        if name:
            fields.append((html.unescape(name.group(1)), html.unescape(ta.group(2))))
    return fields


def apply_overrides(fields, pairs):
    for pair in pairs:
        k, _, v = pair.partition("=")
        fields = [(a, b) for (a, b) in fields if a != k]
        if v != "" or not pair.endswith("="):
            fields.append((k, v))
    return fields


def dialog_html(commands):
    for c in commands:
        if c.get("command") == "openDialog":
            return c["data"]
    return None


def set_form_url(commands):
    for c in commands:
        if c.get("command") == "viewsSetForm":
            return c["url"]
    return None


def ajax_post(c, url, data, name):
    sep = "&" if "?" in url else "?"
    st, h, body = c.post(url + sep + "_wrapper_format=drupal_ajax", data)
    save(name + ".json", body)
    try:
        commands = json.loads(body)
    except ValueError:
        commands = []
    print(json.dumps({"step": name, "status": st, "commands": [x.get("command") for x in commands]}))
    return commands


def groups(args):
    out, cur = [], []
    for a in args:
        if a == "--":
            out.append(cur)
            cur = []
        else:
            cur.append(a)
    out.append(cur)
    return out


c = Client(base)
c.login()
try:
    if step == "edit":
        st, h, page = c.get(path)
        f = c.form_fields(page, "view-edit-form")
        f["op"] = rest[0]
        fields = apply_overrides(list(f.items()), rest[1:])
        st, h, body = c.post(path, fields)
        loc = h.get("Location") or h.get("location")
        print(json.dumps({"step": "edit", "status": st, "location": loc}))
        save("edit.post.html", body)
        if loc:
            st, h, body = c.get(re.sub(r"^https?://[^/]+", "", loc))
            save("edit.after.html", body)
        sys.exit(0)
    if step == "nojs":
        st, h, page = c.get(path)
        save("nojs.get.html", page)
        m = re.search(r'<form\b[^>]*action="%s".*?</form>' % re.escape(path), page, re.S)
        if not m:
            raise SystemExit("no form at %s (%s)" % (path, st))
        fields = apply_overrides(form_inputs(m.group(0)), rest[1:])
        fields.append(("op", rest[0]))
        st, h, body = c.post(path, fields)
        loc = h.get("Location") or h.get("location")
        print(json.dumps({"step": "nojs", "status": st, "location": loc}))
        save("nojs.post.html", body)
        sys.exit(0)
    m = re.match(r"(/admin/structure/views/)nojs(/.*)", path)
    ajax_path = m.group(1) + "ajax" + m.group(2)
    view, display = re.search(r"/(?:display|add-handler|handler|rearrange|rearrange-filter|"
                              r"handler-extra|handler-group|edit-details|analyze|reorder-displays|"
                              r"display-pivot)/([^/]+)/([^/]+)", path).groups()
    # The page twice: PHP's first page after a cold render cache can carry a
    # BigPipe placeholder (and `big_pipe/big_pipe` in ajaxPageState).
    for _ in range(2):
        st, h, page = c.get("/admin/structure/views/view/%s/edit/%s" % (view, display))
    state = page_state(page)
    commands = ajax_post(c, ajax_path, dict({"js": "true", "_drupal_ajax": "1"}, **state), "open")
    if step in ("submit", "chain"):
        for g in groups(rest):
            op, pairs = g[0], g[1:]
            frag = dialog_html(commands)
            url = set_form_url(commands)
            if frag is None or url is None:
                raise SystemExit("no dialog to submit")
            fields = apply_overrides(form_inputs(frag), pairs)
            fields.append(("op", op))
            fields += [("js", "true"), ("_drupal_ajax", "1")] + list(state.items())
            commands = ajax_post(c, url, fields, "submit")
            if step == "submit":
                break
finally:
    c.logout()
