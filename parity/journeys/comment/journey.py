"""Comment journey on the comment scratch site.

JOURNEY_HOST=cmt3-scratch python3 -I journey.py <base url> <label> <out dir>

Both sites serve the same scratch database (`cmt2_scratch`), one after the other.
Steps on node 1 (an article with the `comment` field, see README.md):
  1-anon-post      anonymous posts a comment with name and email (queued: unpublished)
  2-approve        admin publishes it through the edit form (status 1)
  3-admin-post     admin posts a comment
  3b-preview       admin previews a new comment ("Preview": nothing saved)
  3c-preview-save  admin saves it from the preview page
  4-reply          admin replies to it (`/comment/reply/node/1/comment/<cid>`)
  4b-reply-preview admin previews a reply (the parent comment below the preview)
  5-edit           admin edits the reply (subject, body)
  5b-edit-preview  admin previews an edit of the reply (title "Preview comment")
  6-unpublish      admin unpublishes its first comment through the edit form
  6b-approve-link  admin approves it with the "Approve" link of the comment formatter on
                   /node/1 (`comment.approve`, CSRF token in the link)
  6c-bulk-unpublish  the bulk form of /admin/content/comment: "Unpublish comment" on the
                   anonymous and the previewed comment
  6d-bulk-publish  the bulk form of /admin/content/comment/approval: "Publish comment" on both
  6e-bulk-delete   "Delete comment" on the previewed comment, then the confirm form
  7-delete         admin deletes its first comment (the reply goes with it)
  8-delete-anon    admin deletes the anonymous comment
After each step the rows of node 1's comments and its `comment_entity_statistics`
row are written to <out>/<step>.json; the steps of revision 5 add a `facts` table (the
response statuses and whether the page has the expected text or message). The journey starts by deleting the statistics
row of node 1 (the baseline has none) and ends with no comments.
"""
import base64
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import fields_of, submit  # noqa: E402

URI = "http://" + os.environ.get("JOURNEY_HOST", "cmt2-scratch")


def q(sql):
    cmd = 'cd ~/rupal-ref && ddev drush --uri=%s sql:query "%s"' % (URI, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def cols(t):
    return [r[0] for r in q("SHOW COLUMNS FROM %s" % t)]


def rows():
    result = {}
    for t, cond, order in (
        ("comment_field_data", "entity_id = 1", "cid"),
        ("comment", "cid IN (SELECT cid FROM comment_field_data WHERE entity_id = 1)", "cid"),
        ("comment__comment_body", "entity_id IN (SELECT cid FROM comment_field_data WHERE entity_id = 1)", "entity_id"),
        ("comment_entity_statistics", "entity_id = 1", "field_name"),
    ):
        c = cols(t)
        result[t] = [dict(zip(c, r)) for r in q("SELECT * FROM %s WHERE %s ORDER BY %s" % (t, cond, order))]
    return result


def cid_of(subject):
    r = q("SELECT cid FROM comment_field_data WHERE subject = '%s'" % subject)
    return r[0][0]


def main():
    base, label, out = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(out, exist_ok=True)
    q("DELETE FROM comment_entity_statistics WHERE entity_id = 1")

    def dump(step, facts=None):
        r = rows()
        if facts is not None:
            r["facts"] = [{k: str(v) for k, v in facts.items()}]
        json.dump(r, open(os.path.join(out, step + ".json"), "w"), indent=1)

    def post_page(c, path, page, form_id, overrides, op):
        fields = fields_of(page, form_id)
        names = [f[0] for f in fields]
        for k, v in overrides.items():
            if k in names:
                fields[names.index(k)][1] = v
            else:
                fields.append([k, v])
        fields.append(["op", op])
        st, h, body = c.post(path, [tuple(f) for f in fields])
        return st, h.get("Location") or h.get("location") or "", body

    def form_id(page):
        # `Html::getUniqueId('comment_form')`: `comment-form--2` after the
        # rebuild of the preview.
        m = re.search(r'<form[^>]*\sid="(comment-form[^"]*)"', page)
        return m.group(1) if m else ""

    def preview(c, path, overrides):
        st, _, page = c.get(path)
        st2, _, body = post_page(c, path, page, "comment-form", overrides, "Preview")
        return st, page, st2, body

    def path_of(loc):
        if "://" in loc:
            rest = loc.split("://", 1)[1]
            return rest[rest.index("/"):]
        return loc

    def messages(c, loc):
        st, _, page = c.get(path_of(loc))
        text = re.sub(r"<[^>]+>", "", page)
        return st, re.sub(r"\s+", " ", text)

    def bulk(c, path, form_id, cids, action):
        st, _, page = c.get(path)
        overrides = {"action": action}
        for tag in re.findall(r"<input[^>]*>", page):
            name = re.search(r'\sname="(comment_bulk_form\[\d+\])"', tag)
            value = re.search(r'\svalue="([^"]*)"', tag)
            if name and value:
                _, cid = json.loads(base64.b64decode(value.group(1)))
                if str(cid) in cids:
                    overrides[name.group(1)] = value.group(1)
        st2, loc, _ = post_page(c, path, page, form_id, overrides, "Apply to selected items")
        print(path, "bulk", action, st2, loc)
        return st2, loc

    anon = Client(base)
    submit(anon, "/comment/reply/node/1/comment", "comment-form",
           {"name": "visitor " + label, "mail": "visitor@example.com",
            "subject[0][value]": "cmt2-%s-anon" % label,
            "comment_body[0][value]": "<p>Anonymous comment %s</p>" % label}, "Save")
    dump("1-anon-post")
    anon_cid = cid_of("cmt2-%s-anon" % label)
    c = Client(base)
    c.login()
    try:
        submit(c, "/comment/%s/edit" % anon_cid, "comment-form", {"status": "1"}, "Save")
        dump("2-approve")
        submit(c, "/comment/reply/node/1/comment", "comment-form",
               {"subject[0][value]": "cmt2-%s-admin" % label,
                "comment_body[0][value]": "<p>Admin comment %s</p>" % label}, "Save")
        dump("3-admin-post")
        # Preview: nothing is saved; the
        # rebuilt form saves the previewed values.
        st, _, st2, body = preview(c, "/comment/reply/node/1/comment",
                                   {"subject[0][value]": "cmt2-%s-prev" % label,
                                    "comment_body[0][value]": "<p>Previewed %s</p>" % label})
        dump("3b-preview", {"get": st, "post": st2,
                            "body_shown": ("Previewed %s" % label) in body,
                            "subject_kept": ('value="cmt2-%s-prev"' % label) in body,
                            "form_id": form_id(body)})
        st3, loc, _ = post_page(c, "/comment/reply/node/1/comment", body, form_id(body), {}, "Save")
        print("preview save", st3, loc)
        dump("3c-preview-save", {"post": st3})
        prev = cid_of("cmt2-%s-prev" % label)
        parent = cid_of("cmt2-%s-admin" % label)
        submit(c, "/comment/reply/node/1/comment/%s" % parent, "comment-form",
               {"subject[0][value]": "",
                "comment_body[0][value]": "<p>A reply without a subject, %s, long enough to be cut</p>" % label},
               "Save")
        dump("4-reply")
        reply = q("SELECT cid FROM comment_field_data WHERE pid = %s" % parent)[0][0]
        st, page, st2, body = preview(c, "/comment/reply/node/1/comment/%s" % parent,
                                      {"subject[0][value]": "cmt2-%s-rprev" % label,
                                       "comment_body[0][value]": "<p>Reply preview %s</p>" % label})
        parent_subject = "cmt2-%s-admin" % label
        dump("4b-reply-preview", {"get": st, "post": st2,
                                  "body_shown": ("Reply preview %s" % label) in body,
                                  "parent_below": body.count(parent_subject) > page.count(parent_subject)})
        submit(c, "/comment/%s/edit" % reply, "comment-form",
               {"subject[0][value]": "cmt2-%s-reply-edited" % label,
                "comment_body[0][value]": "<p>Edited reply %s</p>" % label}, "Save")
        dump("5-edit")
        st, _, st2, body = preview(c, "/comment/%s/edit" % reply,
                                   {"comment_body[0][value]": "<p>Edit preview %s</p>" % label})
        dump("5b-edit-preview", {"get": st, "post": st2,
                                 "body_shown": ("Edit preview %s" % label) in body,
                                 "title": "Preview comment" in body})
        submit(c, "/comment/%s/edit" % parent, "comment-form", {"status": "0"}, "Save")
        dump("6-unpublish")
        # The formatter's comment links (BigPipe replacement for admin):
        # "Approve" with the CSRF token of `comment.approve`.
        st, _, body = c.get("/node/1")
        body = body.replace("\\/", "/").replace("\\u0026", "&").replace("&amp;", "&")
        m = re.search(r'/comment/%s/approve\?token=[A-Za-z0-9_-]+' % parent, body)
        print("approve link", st, bool(m))
        if m:
            st, h, _ = c.get(m.group(0))
            print(m.group(0).split("?")[0], "GET", st)
        dump("6b-approve-link")
        # The bulk form of the comment admin view.
        st, loc = bulk(c, "/admin/content/comment", "views-form-comment-page-published",
                       [anon_cid, prev], "comment_unpublish_action")
        st2, text = messages(c, loc)
        dump("6c-bulk-unpublish", {"post": st, "get": st2,
                                   "message": "Unpublish comment was applied to 2 items." in text})
        st, loc = bulk(c, "/admin/content/comment/approval", "views-form-comment-page-unapproved",
                       [anon_cid, prev], "comment_publish_action")
        st2, text = messages(c, loc)
        dump("6d-bulk-publish", {"post": st, "get": st2,
                                 "message": "Publish comment was applied to 2 items." in text})
        st, loc = bulk(c, "/admin/content/comment", "views-form-comment-page-published",
                       [prev], "comment_delete_action")
        confirm = path_of(loc)
        stc, _, page = c.get(confirm)
        question = "Are you sure you want to delete this comment and all its children?" in page
        st3, loc3, _ = post_page(c, confirm, page, "comment-delete-multiple-confirm-form", {}, "Delete")
        st4, text = messages(c, loc3)
        dump("6e-bulk-delete", {"post": st, "confirm_path": confirm.split("?")[0], "get": stc,
                                "question": question, "delete": st3,
                                "redirect": path_of(loc3),
                                "message": "Deleted 1 comment." in text})
        submit(c, "/comment/%s/delete" % parent, "comment-comment-delete-form", {}, "Delete")
        dump("7-delete")
        submit(c, "/comment/%s/delete" % anon_cid, "comment-comment-delete-form", {}, "Delete")
        dump("8-delete-anon")
    finally:
        print("logout", c.logout())


main()
