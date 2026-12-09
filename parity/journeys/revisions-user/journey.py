"""Revision and user cancel journey.

Runs the same requests against one side (PHP or Rupal) of the scratch site
of scratch.sh and writes one JSON file per step: status codes, redirects
(host removed), the status messages of the page a redirect leads to, and
the rows of the tables the step changes. compare.py compares two runs.

    JOURNEY_HOST=ru-scratch python3 -I journey.py <base url> <out dir>

Restore the baseline (`scratch.sh restore`) before each side.
"""
import base64
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402

DB = os.environ.get("RU_DB", "ru_scratch")
BASE = sys.argv[1].rstrip("/")
OUT = sys.argv[2]
os.makedirs(OUT, exist_ok=True)
HOST = os.environ.get("JOURNEY_HOST", "")


def sql(query):
    out = subprocess.run(
        ["docker", "exec", "ddev-rupal-ref-db", "mysql", "-uroot", "-proot", DB, "-B", "-e", query],
        capture_output=True, text=True, check=True,
    ).stdout
    lines = out.splitlines()
    if not lines:
        return []
    head = lines[0].split("\t")
    return [dict(zip(head, line.split("\t"))) for line in lines[1:]]


WID = int(sql("SELECT COALESCE(MAX(wid), 0) AS m FROM watchdog")[0]["m"])

MAIL_KEYS = ("id", "module", "key", "to", "langcode", "subject", "body", "reply-to")


def php_mail_strings(raw):
    """The top-level string values of each mail in PHP's serialized collector
    (the `params` objects are skipped: only the first occurrence of each key
    after `s:2:"id";` counts)."""
    data = raw.encode("utf-8")
    out = []
    for chunk in re.split(rb'i:\d+;a:\d+:\{(?=s:2:"id";)', data)[1:]:
        mail = {}
        for key in MAIL_KEYS:
            k = key.encode()
            pat = b's:%d:"%s";s:' % (len(k), k)
            i = chunk.find(pat)
            if i < 0:
                continue
            i += len(pat)
            j = chunk.index(b":", i)
            n = int(chunk[i:j])
            mail[key] = chunk[j + 2:j + 2 + n].decode("utf-8")
        out.append(mail)
    return out


def mails():
    rows = sql("SELECT HEX(value) AS value FROM key_value WHERE collection = 'state' AND name = 'system.test_mail_collector'")
    if not rows:
        return []
    raw = bytes.fromhex(rows[0]["value"]).decode("utf-8")
    if raw.startswith("a:"):
        items = php_mail_strings(raw)
    else:
        data = json.loads(raw)
        items = data if isinstance(data, list) else list(data.values())
    out = []
    for m in items:
        out.append({k: ("".join(m[k]) if isinstance(m.get(k), list) else m.get(k)) for k in MAIL_KEYS})
    return out


TABLES = {
    "node": "SELECT nid, vid, type, langcode FROM node ORDER BY nid",
    "node_revision": "SELECT nid, vid, langcode, revision_timestamp, revision_uid, revision_log, revision_default FROM node_revision ORDER BY vid",
    "node_field_data": "SELECT nid, vid, type, langcode, status, uid, title, created, changed, promote, sticky, default_langcode, revision_translation_affected FROM node_field_data ORDER BY nid, langcode",
    "node_field_revision": "SELECT nid, vid, langcode, status, uid, title, created, changed, promote, sticky, default_langcode, revision_translation_affected FROM node_field_revision ORDER BY vid, langcode",
    "taxonomy_term_revision": "SELECT tid, revision_id, langcode, revision_user, revision_created, revision_log_message, revision_default FROM taxonomy_term_revision ORDER BY revision_id",
    "taxonomy_term_field_revision": "SELECT tid, revision_id, langcode, status, name, changed, default_langcode, revision_translation_affected FROM taxonomy_term_field_revision ORDER BY revision_id",
    "taxonomy_term_field_data": "SELECT tid, revision_id, vid, langcode, status, name, changed, default_langcode, revision_translation_affected FROM taxonomy_term_field_data ORDER BY tid",
    "users_field_data": "SELECT uid, name, mail, status, changed, login FROM users_field_data ORDER BY uid",
    "users": "SELECT uid FROM users ORDER BY uid",
    "user__roles": "SELECT entity_id, roles_target_id FROM user__roles ORDER BY entity_id, delta",
    "users_data": "SELECT uid, module, name, value, serialized FROM users_data ORDER BY uid, module, name",
    "sessions_per_uid": "SELECT uid, COUNT(*) AS n FROM sessions GROUP BY uid ORDER BY uid",
    "watchdog": "SELECT uid, type, message, variables, severity, link, location FROM watchdog WHERE wid > %d AND type NOT IN ('php', 'access denied') AND message NOT LIKE '%%type: @message in %%function%%' ORDER BY wid",
    "role_content_editor": "SELECT data FROM config WHERE name = 'user.role.content_editor'",
    "comment": "SELECT cid, comment_type, langcode FROM comment ORDER BY cid",
    "comment_field_data": "SELECT cid, comment_type, langcode, pid, entity_id, subject, uid, name, mail, homepage, hostname, created, changed, status, thread, entity_type, field_name, default_langcode FROM comment_field_data ORDER BY cid, langcode",
    "comment__comment_body": "SELECT bundle, deleted, entity_id, langcode, delta, comment_body_value, comment_body_format FROM comment__comment_body ORDER BY entity_id, langcode, delta",
    "comment_entity_statistics": "SELECT entity_id, entity_type, field_name, cid, last_comment_timestamp, last_comment_name, last_comment_uid, comment_count FROM comment_entity_statistics ORDER BY entity_type, entity_id, field_name",
}


def norm(text):
    text = text.replace("http://" + HOST, "http://HOST") if HOST else text
    text = re.sub(r"http://127\.0\.0\.1:\d+", "http://HOST", text)
    return text


def rows(names):
    out = {}
    for name in names:
        q = TABLES[name]
        if "%d" in q:
            q = q % WID
        out[name] = [{k: norm(v) for k, v in r.items()} for r in sql(q)]
    return out


def messages(page):
    """The status messages of a page: the text of each message item."""
    m = re.search(r"data-drupal-messages(?:-fallback)?[^>]*>(.*?)</div>\s*</div>\s*</div>", page, re.S)
    region = page if not m else m.group(1)
    found = []
    for item in re.findall(r'<(?:li|div)[^>]*class="[^"]*messages__(?:item|content)[^"]*"[^>]*>(.*?)</(?:li|div)>', region, re.S):
        text = re.sub(r"<[^>]+>", "", item)
        text = re.sub(r"\s+", " ", text).strip()
        if text:
            found.append(text)
    return found


def location_of(headers):
    """The `Location` header in any case (Rupal sends lower-case names)."""
    for k, v in headers.items():
        if k.lower() == "location":
            return v
    return None


def path_of(location):
    return re.sub(r"^https?://[^/]+", "", location or "")


def follow(c, st, h, body, trail):
    """Follows redirects and no-JS batch refreshes; records each response."""
    seen = 0
    while seen < 12:
        seen += 1
        loc = location_of(h)
        refresh = re.search(r'http-equiv="Refresh" content="0; URL=([^"]+)"', body or "")
        if loc and st in (301, 302, 303):
            nxt = path_of(loc)
        elif refresh and "/batch" in refresh.group(1):
            nxt = path_of(refresh.group(1).replace("&amp;", "&"))
        else:
            return st, h, body
        st, h, body = c.get(nxt)
        trail.append({
            "get": re.sub(r"id=\d+", "id=ID", nxt),
            "status": st,
            "location": re.sub(r"id=\d+", "id=ID", path_of(location_of(h))),
            "messages": messages(body),
        })
    return st, h, body


def form_post(c, path, form_id, data, label, tables, extra=None):
    st, h, page = c.get(path)
    step = {"step": label, "get": path, "get_status": st}
    if st != 200:
        step["error"] = "form page %s" % st
        write(label, step)
        return step
    fields = c.form_fields(page, form_id)
    fields.update(data)
    st, h, body = c.post(path, fields)
    step["post_status"] = st
    step["location"] = re.sub(r"id=\d+", "id=ID", path_of(location_of(h)))
    trail = []
    follow(c, st, h, body, trail)
    step["trail"] = trail
    step["rows"] = rows(tables)
    if extra:
        step.update(extra())
    write(label, step)
    return step


def statuses(c, label, paths):
    out = []
    for p in paths:
        st, h, body = c.get(p)
        out.append([p, st, path_of(location_of(h))])
    write(label, {"step": label, "statuses": out})


def links(c, label, path, pattern):
    st, h, body = c.get(path)
    found = sorted(set(re.findall(pattern, body)))
    write(label, {"step": label, "get": path, "status": st, "links": found})


def write(label, data):
    with open(os.path.join(OUT, label + ".json"), "w") as f:
        json.dump(data, f, indent=1, sort_keys=True, ensure_ascii=False)


def login(name):
    c = Client(BASE)
    c.login(name, "admin" if name == "admin" else name + "-pass")
    return c


NODE_TABLES = ["node", "node_revision", "node_field_data", "node_field_revision", "watchdog"]
TERM_TABLES = ["taxonomy_term_revision", "taxonomy_term_field_revision", "taxonomy_term_field_data", "watchdog"]
USER_TABLES = ["users", "users_field_data", "user__roles", "users_data", "sessions_per_uid",
               "node_field_data", "node_field_revision", "node_revision", "watchdog",
               "comment", "comment_field_data", "comment__comment_body", "comment_entity_statistics"]

clients = []
try:
    admin = login("admin")
    clients.append(admin)
    editor = login("editor")
    clients.append(editor)
    anon = Client(BASE)

    # Revisions: lists, access, revision pages.
    links(admin, "r01-node1-admin", "/node/1/revisions", r'href="(/node/1/revisions/\d+/(?:view|revert|delete)[^"]*)"')
    links(editor, "r02-node1-editor", "/node/1/revisions", r'href="(/node/1/revisions/\d+/(?:view|revert|delete)[^"]*)"')
    links(editor, "r03-node2-editor", "/node/2/revisions", r'href="(/node/2/revisions/\d+/(?:view|revert|delete)[^"]*)"')
    statuses(admin, "r04-admin-statuses", [
        "/node/1/revisions/1/view", "/node/1/revisions/3/revert", "/node/1/revisions/3/delete",
        "/node/1/revisions/99/view", "/node/1/revisions/1/revert", "/node/1/revisions/1/revert/en",
        "/node/1/revisions/1/delete", "/taxonomy/term/1/revisions", "/taxonomy/term/1/revision/1/view",
        "/taxonomy/term/1/revision/3/revert", "/taxonomy/term/1/revision/3/delete",
        "/taxonomy/term/1/revision/1/revert", "/taxonomy/term/1/revision/1/delete",
        "/taxonomy/term/1/revision/99/view",
    ])
    statuses(editor, "r05-editor-statuses", [
        "/node/1/revisions/1/view", "/node/1/revisions/1/revert", "/node/1/revisions/1/delete",
        "/node/2/revisions/4/revert", "/node/2/revisions", "/taxonomy/term/1/revisions",
        "/taxonomy/term/1/revision/1/view", "/taxonomy/term/1/revision/1/revert",
    ])
    statuses(anon, "r06-anon-statuses", [
        "/node/1/revisions", "/node/1/revisions/1/view", "/node/1/revisions/1/revert",
        "/node/1/revisions/1/revert/en", "/node/1/revisions/1/delete", "/taxonomy/term/1/revisions",
        "/taxonomy/term/1/revision/1/view", "/taxonomy/term/1/revision/1/revert",
        "/taxonomy/term/1/revision/1/delete",
    ])
    # Revisions: writes.
    form_post(admin, "/node/1/revisions/1/revert", "node-revision-revert-confirm",
              {"op": "Revert"}, "r07-node1-revert-1", NODE_TABLES)
    form_post(admin, "/node/1/revisions/2/delete", "node-revision-delete-confirm",
              {"op": "Delete"}, "r08-node1-delete-2", NODE_TABLES)
    form_post(editor, "/node/1/revisions/3/revert", "node-revision-revert-confirm",
              {"op": "Revert"}, "r09-node1-editor-revert-3", NODE_TABLES)
    form_post(admin, "/node/2/revisions/4/revert/en", "node-revision-revert-translation-confirm",
              {"op": "Revert"}, "r10-node2-revert-translation-4", NODE_TABLES)
    form_post(admin, "/node/2/revisions/5/delete", "node-revision-delete-confirm",
              {"op": "Delete"}, "r11-node2-delete-5", NODE_TABLES)
    form_post(admin, "/node/2/revisions/4/delete", "node-revision-delete-confirm",
              {"op": "Delete"}, "r12-node2-delete-4", NODE_TABLES)
    links(admin, "r13-node1-admin-after", "/node/1/revisions", r'href="(/node/1/revisions/\d+/(?:view|revert|delete)[^"]*)"')
    links(admin, "t01-term1-admin", "/taxonomy/term/1/revisions", r'href="(/taxonomy/term/1/revision/\d+/(?:view|revert|delete)[^"]*)"')
    form_post(admin, "/taxonomy/term/1/revision/1/revert", "taxonomy-term-revision-revert",
              {"op": "Revert"}, "t02-term1-revert-1", TERM_TABLES)
    form_post(admin, "/taxonomy/term/1/revision/2/delete", "taxonomy-term-revision-delete",
              {"op": "Delete"}, "t03-term1-delete-2", TERM_TABLES)
    links(admin, "t04-term1-admin-after", "/taxonomy/term/1/revisions", r'href="(/taxonomy/term/1/revision/\d+/(?:view|revert|delete)[^"]*)"')

    # User: the edit page redirects, the permission pages.
    statuses(admin, "u01-admin-statuses", [
        "/user/edit", "/.well-known/change-password", "/admin/structure/types/manage/article/permissions",
        "/admin/structure/taxonomy/manage/tags/overview/permissions",
        "/admin/structure/block-content/manage/basic/permissions", "/user/1/cancel/confirm/0",
        "/admin/people/cancel", "/user/3/cancel", "/user/0/cancel",
    ])
    statuses(editor, "u02-editor-statuses", [
        "/user/edit", "/user/2/cancel", "/user/3/cancel", "/admin/structure/types/manage/article/permissions",
        "/admin/people/cancel",
    ])
    statuses(anon, "u03-anon-statuses", ["/user/edit", "/.well-known/change-password", "/user/3/cancel",
                                         "/user/3/cancel/confirm/1/x", "/admin/people/cancel"])
    st, h, page = admin.get("/admin/structure/types/manage/article/permissions")
    perms = sorted(set(re.findall(r'name="(\w+)\[([^\]]+)\]"', page)))
    write("u04-article-permission-names", {"step": "u04", "names": perms})
    checked = re.findall(r'<input[^>]*name="(\w+\[[^\]]+\])"[^>]*checked', page)
    data = {name: "1" for name in checked}
    data["content_editor[delete article revisions]"] = "1"
    data["op"] = "Save permissions"
    form_post(admin, "/admin/structure/types/manage/article/permissions", "user-admin-permissions",
              data, "u05-article-permissions-save", ["role_content_editor"])

    # User cancel by the admin: the four methods.
    form_post(admin, "/user/3/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block", "op": "Confirm"}, "u06-cancel-block", USER_TABLES)
    form_post(admin, "/user/4/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block_unpublish", "op": "Confirm"}, "u07-cancel-unpublish", USER_TABLES)
    form_post(admin, "/user/5/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_reassign", "user_cancel_notify": "1", "op": "Confirm"},
              "u08-cancel-reassign", USER_TABLES, lambda: {"mails": mails()})
    # Without "Notify user": PHP 12.0.0-rc1 calls the undefined
    # NotificationHandler::sendStatusCancelled() for reassign/delete (500).
    form_post(admin, "/user/11/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_reassign", "op": "Confirm"},
              "u08b-cancel-reassign-single", USER_TABLES, lambda: {"mails": mails()})
    form_post(admin, "/user/6/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_delete", "op": "Confirm"}, "u09-cancel-delete", USER_TABLES)
    # With the email confirmation: the mail, then the link as the user.
    form_post(admin, "/user/8/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block", "user_cancel_confirm": "1", "op": "Confirm"},
              "u10-cancel-mail", USER_TABLES, lambda: {"mails": mails()})
    link = None
    for m in mails():
        if m.get("to") == "cmail@example.com" and m.get("key") == "cancel_confirm":
            found = re.search(r"(/user/8/cancel/confirm/\d+/[A-Za-z0-9_-]+)", m.get("body") or "")
            link = found and found.group(1)
    cmail = login("cmail")
    clients.append(cmail)
    st, h, body = cmail.get("/user/8/cancel/confirm/1767225600/wrong-hash")
    trail = []
    follow(cmail, st, h, body, trail)
    write("u11-confirm-wrong-hash", {"step": "u11", "status": st, "location": path_of(location_of(h)), "trail": trail})
    if link:
        st, h, body = cmail.get(link)
        trail = []
        follow(cmail, st, h, body, trail)
        write("u12-confirm-link", {"step": "u12", "status": st, "location": re.sub(r"id=\d+", "id=ID", path_of(location_of(h))),
                                   "trail": trail, "rows": rows(USER_TABLES)})
    else:
        write("u12-confirm-link", {"step": "u12", "error": "no cancel_confirm mail"})
    # The own account.
    cself = login("cself")
    clients.append(cself)
    form_post(cself, "/user/7/cancel", "user-cancel-form", {"op": "Confirm"}, "u13-cancel-own",
              ["users_data", "users_field_data", "watchdog"], lambda: {"mails": mails()})
    # The link of the own account's mail, in the same session (the login
    # time is part of the hash): the batch blocks the account and ends the
    # session.
    link = None
    for m in mails():
        if m.get("to") == "cself@example.com" and m.get("key") == "cancel_confirm":
            found = re.search(r"(/user/7/cancel/confirm/\d+/[A-Za-z0-9_-]+)", m.get("body") or "")
            link = found and found.group(1)
    if link:
        st, h, body = cself.get(link)
        trail = []
        follow(cself, st, h, body, trail)
        st2, _, _ = cself.get("/user/7/edit")
        write("u13b-confirm-own-link", {"step": "u13b", "status": st,
                                        "location": re.sub(r"id=\d+", "id=ID", path_of(location_of(h))),
                                        "trail": trail, "edit_after": st2, "rows": rows(USER_TABLES)})
    else:
        write("u13b-confirm-own-link", {"step": "u13b", "error": "no cancel_confirm mail"})
    # The bulk action and its confirm form.
    st, h, page = admin.get("/admin/people")
    boxes = dict(re.findall(r'name="user_bulk_form\[(\d+)\]" value="([^"]+)"', page))
    # The checkbox values are base64 JSON `[langcode, uid]`.
    by_uid = {json.loads(base64.b64decode(v))[1]: i for i, v in boxes.items()}
    fields = admin.form_fields(page, re.search(r'<form[^>]*id="(views-form-user-admin-people-page-1[^"]*)"', page).group(1))
    data = dict(fields)
    data["action"] = "user_cancel_user_action"
    data["op"] = "Apply to selected items"
    for uid in ("9", "10"):
        if uid in by_uid:
            data["user_bulk_form[%s]" % by_uid[uid]] = boxes[by_uid[uid]]
    st, h, body = admin.post("/admin/people", data)
    loc = path_of(location_of(h))
    write("u14-bulk-cancel-action", {"step": "u14", "status": st, "location": loc, "selected": sorted(by_uid)})
    if loc.startswith("/admin/people/cancel"):
        form_post(admin, loc, "user-multiple-cancel-confirm",
                  {"user_cancel_method": "user_cancel_block", "op": "Confirm"}, "u15-bulk-cancel-confirm",
                  USER_TABLES)
    statuses(admin, "u16-after-statuses", ["/admin/people/cancel", "/user/6", "/node/7", "/node/6"])

    # The content admin bulk form on 12 nodes: the actions save each node
    # (no batch on either side; NodeBulkUpdate is not involved).
    st, h, page = admin.get("/admin/content")
    boxes = dict(re.findall(r'name="node_bulk_form\[(\d+)\]" value="([^"]+)"', page))
    by_nid = {json.loads(base64.b64decode(v))[1]: i for i, v in boxes.items()}
    wanted = [r["nid"] for r in sql("SELECT nid FROM node_field_data WHERE title LIKE 'Bulk form %' ORDER BY nid")]
    form_id = re.search(r'<form[^>]*id="(views-form-content-page-1[^"]*)"', page).group(1)
    data = dict(admin.form_fields(page, form_id))
    data["action"] = "node_unpublish_action"
    data["op"] = "Apply to selected items"
    for nid in wanted:
        if nid in by_nid:
            data["node_bulk_form[%s]" % by_nid[nid]] = boxes[by_nid[nid]]
    st, h, body = admin.post("/admin/content", data)
    trail = []
    follow(admin, st, h, body, trail)
    write("n01-content-bulk-unpublish-12", {
        "step": "n01", "status": st, "location": path_of(location_of(h)),
        "selected": len([n for n in wanted if n in by_nid]), "trail": trail,
        "rows": rows(["node_field_data", "node_field_revision", "node_revision"]),
    })

    # Cancel of accounts with more than ten nodes: NodeBulkUpdate's batch set
    # runs before the account's set.
    form_post(admin, "/user/15/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block_unpublish", "op": "Confirm"},
              "u17-cancel-unpublish-12-nodes", USER_TABLES)
    form_post(admin, "/user/16/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_reassign", "op": "Confirm"},
              "u18-cancel-reassign-12-nodes", USER_TABLES)
    # Cancel of accounts with two comments each: comment's hook_user_cancel()
    # and hook_user_predelete().
    form_post(admin, "/user/12/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block_unpublish", "op": "Confirm"},
              "u19-cancel-unpublish-comments", USER_TABLES)
    form_post(admin, "/user/13/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_reassign", "op": "Confirm"},
              "u20-cancel-reassign-comments", USER_TABLES)
    form_post(admin, "/user/14/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_delete", "op": "Confirm"},
              "u21-cancel-delete-comments", USER_TABLES)
    form_post(admin, "/user/17/cancel", "user-cancel-form",
              {"user_cancel_method": "user_cancel_block", "op": "Confirm"},
              "u22-cancel-block-comments", USER_TABLES)
finally:
    for c in clients:
        try:
            c.logout()
        except Exception:  # noqa: BLE001
            pass
