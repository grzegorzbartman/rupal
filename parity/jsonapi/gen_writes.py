#!/usr/bin/env python3
"""Generates parity/jsonapi/writes.jsonl (JSON:API write parity).

python3 -I parity/jsonapi/gen_writes.py > parity/jsonapi/writes.jsonl

The requests run in order on one database dump (write-setup.php): later
requests use the nodes that earlier ones create (client-side UUIDs
02000000-...). A `{"drush": ...}` entry runs drush on the scratch site between
requests (both sides share the database).
"""

import json

CT = "application/vnd.api+json"
H = {"Content-Type": CT, "X-CSRF-Token": "{token}"}
N1 = "02000000-0000-4000-8000-000000000001"
N2 = "02000000-0000-4000-8000-000000000002"
W1 = "02000000-0000-4000-8000-000000000003"
T1, T2, T3, T4 = ["0e000000-0000-4000-8000-00000000000%d" % i for i in (1, 2, 3, 4)]
A1 = "01000000-0000-4000-8000-000000000001"
ALICE = "0d000000-0000-4000-8000-000000000002"
C = "/jsonapi/node/article"
I = C + "/" + N1
WI = C + "/" + W1
R = I + "/relationships/field_tags"

out = []


def tag(u):
    return {"type": "taxonomy_term--tags", "id": u}


def art(uid=None, attrs=None, rels=None):
    d = {"type": "node--article"}
    if uid:
        d["id"] = uid
    if attrs is not None:
        d["attributes"] = attrs
    if rels is not None:
        d["relationships"] = rels
    return {"data": d}


def r(user, method, path, body=None, headers=H, note=""):
    e = {"user": user, "method": method, "path": path, "headers": dict(headers), "note": note}
    if body is not None:
        e["body"] = body
    out.append(e)


good = art(N1, {"title": "Created by JSON:API",
                "body": {"value": "<p>New <em>body</em></p>", "format": "basic_html"}},
           {"field_tags": {"data": [tag(T1), tag(T3)]}})
# Create: refusals.
r("anon", "POST", C, good, {"Content-Type": CT}, "anonymous: create access")
r("admin", "POST", C, good, {"Content-Type": CT}, "no X-CSRF-Token")
r("admin", "POST", C, good, {"Content-Type": CT, "X-CSRF-Token": "wrong"}, "invalid X-CSRF-Token")
r("admin", "POST", C, good, {"Content-Type": "application/json", "X-CSRF-Token": "{token}"}, "415 json")
r("admin", "POST", C, good, {"X-CSRF-Token": "{token}"}, "415 no content type")
r("admin", "POST", C, "", H, "empty body")
r("admin", "POST", C, "{\"data\": ", H, "malformed JSON")
r("admin", "POST", C, {"data": {"attributes": {"title": "x"}}}, H, "no type")
r("admin", "POST", C, art("not-a-uuid", {"title": "x"}), H, "bad id")
r("admin", "POST", C, art(None, {"title": "x", "field_tags": []}), H, "relationship as attribute")
r("admin", "POST", C, art(None, {"title": "x", "nope": 1}), H, "unknown attribute")
r("admin", "POST", C, art(None, {"body": {"value": "x", "format": "basic_html"}}), H, "no title: 422")
r("admin", "POST", C, art(None, {"title": "x", "body": {"value": "x", "format": "nope"}}), H,
  "bad format: 422")
r("admin", "POST", C, art(None, {"title": "x"},
                          {"field_tags": {"data": [tag("0e000000-0000-4000-8000-000000000099")]}}),
  H, "missing related")
r("admin", "POST", C, art(None, {"title": "x"},
                          {"field_tags": {"data": [{"type": "nope--nope", "id": T1}]}}),
  H, "unknown related type")
r("admin", "POST", C, {"data": {"type": "node--article", "attributes": {"title": "x"}},
                       "relationships": {"a": 1}}, H, "top-level relationships")
r("writer", "POST", "/jsonapi/node/page", {"data": {"type": "node--page", "attributes": {"title": "x"}}},
  H, "writer: no page create")
r("writer", "POST", C, art(None, {"title": "x", "status": False}), H, "writer: status field access")
r("writer", "POST", C, art(None, {"title": "x"}, {"uid": {"data": {"type": "user--user", "id": ALICE}}}),
  H, "writer: uid field access")
# Create.
r("admin", "POST", C, good, H, "create with tags")
r("admin", "POST", C, good, H, "409 exists")
r("admin", "POST", C, art(N2, {"title": "Second created", "status": False, "promote": False,
                               "sticky": True, "created": "2025-06-01T10:00:00+00:00",
                               "path": {"alias": "/created-two"}},
                          {"uid": {"data": {"type": "user--user", "id": ALICE}}}),
  H, "create with author, alias")
r("writer", "POST", C, art(W1, {"title": "Writer article"}), H, "writer creates")
r("admin", "POST", C, art(None, {"title": "Generated UUID"}), H, "generated uuid")
r("admin", "POST", "/jsonapi/taxonomy_term/tags",
  {"data": {"type": "taxonomy_term--tags", "id": "02000000-0000-4000-8000-000000000010",
            "attributes": {"name": "Created term", "weight": 3}}}, H, "create term")
r("admin", "GET", I, None, {}, "read created")
# Update.
r("admin", "PATCH", I, art(N1, {"title": "Patched title"}), H, "patch title")
r("admin", "PATCH", I, art(A1, {"title": "x"}), H, "id mismatch")
r("admin", "PATCH", I, art(None, {"title": "x"}), H, "no id")
r("admin", "PATCH", I, art(N1, {"title": None}), H, "null title: 422")
r("admin", "PATCH", I, art(N1, {"body": {"value": "y", "format": "nope"}}), H, "bad format: 422")
r("admin", "PATCH", I, art(N1, None, {"field_tags": {"data": [tag(T2)]}}), H, "patch relationships")
r("admin", "PATCH", I, art(N1, {"sticky": True, "promote": False}), H, "partial attributes")
r("admin", "PATCH", I, art(N1, {"title": "x"}), {"Content-Type": "text/plain", "X-CSRF-Token": "{token}"},
  "415 patch")
r("writer", "PATCH", I, art(N1, {"title": "x"}), H, "writer: not own")
r("writer", "PATCH", WI, art(W1, {"title": "Writer patched"}), H, "writer: own")
r("writer", "PATCH", WI, art(W1, {"promote": False}), H, "writer: promote field access")
r("writer", "PATCH", WI, art(W1, {"status": True, "title": "Writer again"}), H,
  "writer: unchanged status is skipped")
# Fields nobody or only administrators may edit (security review S-03).
r("admin", "PATCH", I, art(N1, {"drupal_internal__nid": 1}), H, "nid is read-only")
r("writer", "PATCH", WI, art(W1, None, {"uid": {"data": {"type": "user--user", "id": ALICE}}}), H,
  "writer: uid")
r("writer", "PATCH", WI, art(W1, None, {"revision_uid": {"data": {"type": "user--user", "id": ALICE}}}),
  H, "writer: revision_uid")
r("writer", "PATCH", WI, art(W1, {"changed": "2020-01-01T00:00:00+00:00"}), H, "writer: changed")
r("admin", "PATCH", I, art(N1, None, {"node_type": {"data": {
    "type": "node_type--node_type", "id": "0a000000-0000-4000-8000-000000000002"}}}), H,
  "bundle change")
r("admin", "PATCH", I, art(N1, {"uuid": "02000000-0000-4000-8000-000000000077"}), H,
  "uuid attribute")
r("writer", "PATCH", WI, art(W1, {"revision_log": "x", "default_langcode": False}), H,
  "writer: revision_log, default_langcode")
r("writer", "PATCH", WI, art(W1, {"path": {"alias": "/writer-alias"}}), H, "writer: path")
r("writer", "POST", C, art(None, {"title": "x", "created": "2020-01-01T00:00:00+00:00"}), H,
  "writer: created")
r("admin", "PATCH", I + "?resourceVersion=id%3A10", art(N1, {"title": "x"}), H, "PATCH a version: 400")
r("admin", "POST", C + "?resourceVersion=rel%3Alatest-version", art(None, {"title": "x"}), H,
  "POST with resourceVersion: 400")
r("admin", "GET", I + "?resourceVersion=id%3A10", None, {}, "read the first revision")
r("admin", "PATCH", C + "/02000000-0000-4000-8000-000000000099",
  art("02000000-0000-4000-8000-000000000099", {"title": "x"}), H, "patch unknown")
# Relationships.
r("admin", "POST", R, {"data": [tag(T3), tag(T4)]}, H, "rel add")
r("admin", "POST", R, {"data": [tag(T3)]}, H, "rel add existing")
r("admin", "POST", I + "/relationships/uid", {"data": [{"type": "user--user", "id": ALICE}]}, H,
  "rel add to-one: 409")
r("admin", "PATCH", R, {"data": [tag(T4), tag(T1)]}, H, "rel replace")
r("admin", "DELETE", R, {"data": [tag(T4)]}, H, "rel remove")
r("admin", "DELETE", R, None, H, "rel remove no body")
r("admin", "PATCH", I + "/relationships/uid", {"data": {"type": "user--user", "id": ALICE}}, H,
  "rel replace to-one")
r("admin", "PATCH", I + "/relationships/uid",
  {"data": [{"type": "user--user", "id": ALICE}, {"type": "user--user", "id": ALICE}]}, H,
  "rel to-one two items")
r("writer", "POST", R, {"data": [tag(T2)]}, H, "writer: rel on other's node")
r("admin", "GET", R, None, {}, "rel read")
# Delete and methods.
r("anon", "DELETE", I, None, {}, "anonymous delete")
r("writer", "DELETE", I, None, H, "writer: not own")
r("writer", "DELETE", WI, None, {}, "writer: no token")
r("writer", "DELETE", WI, None, H, "writer: own")
r("admin", "DELETE", I, None, H, "admin delete")
r("admin", "DELETE", I, None, H, "delete again: 404")
r("admin", "PUT", I, art(N1, {"title": "x"}), H, "PUT: 405")
r("admin", "POST", C + "/" + N2, art(N2, {"title": "x"}), H, "POST individual: 405")
r("admin", "POST", "/jsonapi/node_type/node_type", {"data": {"type": "node_type--node_type"}}, H,
  "config entity: 405")
out.append({"drush": "config:set -y jsonapi.settings read_only 1", "note": "read_only on"})
r("admin", "POST", C, art(None, {"title": "read only"}), H, "read_only: 405")
r("admin", "PATCH", C + "/" + N2, art(N2, {"title": "x"}), H, "read_only patch: 405")
r("admin", "GET", C + "/" + N2, None, {}, "read_only GET")

print("# JSON:API write parity requests. Generated by gen_writes.py.")
for e in out:
    print(json.dumps(e))
