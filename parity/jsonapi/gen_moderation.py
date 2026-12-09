#!/usr/bin/env python3
"""Generates parity/jsonapi/moderation.jsonl.

python3 -I parity/jsonapi/gen_moderation.py > parity/jsonapi/moderation.jsonl

JSON:API and REST (`json`) writes of the moderated bundle `moderated`
(`editorial` workflow) on the dump made after moderation-setup.php (on top of
write-setup.php and rest-setup.php). Run with CAPTURE_ARGS=--moderation-rows
(the `content_moderation_state*` tables beside the node tables). The user
`moderator` may use the transitions create_new_draft and publish, not
archive; `admin` (uid 1) all of them.
"""

import json

CT = "application/vnd.api+json"
H = {"Content-Type": CT}
J = {"Content-Type": "application/json"}
C = "/jsonapi/node/moderated"
M = "01000000-0000-4000-8000-000000000101"  # published, nid 9
A1 = "01000000-0000-4000-8000-000000000001"  # an article (not moderated)
D1 = "03000000-0000-4000-8000-000000000001"  # created as draft, nid 10
D2 = "03000000-0000-4000-8000-000000000002"  # created without a state, nid 11
D3 = "03000000-0000-4000-8000-000000000003"  # created as published, nid 12

out = []


def r(user, method, path, body=None, headers=None, note=""):
    e = {"user": user, "method": method, "path": path, "headers": dict(headers or {}),
         "note": note}
    if body is not None:
        e["body"] = body
    out.append(e)


def doc(attributes, uuid=None):
    data = {"type": "node--moderated", "attributes": attributes}
    if uuid:
        data["id"] = uuid
    return {"data": data}


# Reads: the computed field on a moderated and on an unmoderated bundle.
r("anon", "GET", f"{C}/{M}", note="moderated published: moderation_state")
r("anon", "GET", f"/jsonapi/node/article/{A1}", note="article: moderation_state null")
# JSON:API POST.
r("basic:moderator", "POST", C,
  doc({"title": "JSON:API draft", "moderation_state": "draft",
       "body": {"value": "<p>D</p>", "format": "basic_html"}}), H, "post draft")
r("basic:moderator", "POST", C, doc({"title": "JSON:API default state"}), H,
  "post without a state: the default")
r("basic:moderator", "POST", C,
  doc({"title": "JSON:API published", "moderation_state": "published"}), H, "post published")
r("basic:moderator", "POST", C, doc({"title": "With status", "status": True}), H,
  "post status: 403")
r("basic:moderator", "POST", C, doc({"title": "Bogus", "moderation_state": "bogus"}), H,
  "post unknown state: 422")
r("basic:moderator", "POST", C, doc({"title": "Archived", "moderation_state": "archived"}), H,
  "post invalid transition: 422")
# JSON:API PATCH.
r("basic:moderator", "PATCH", f"{C}/{D1}", doc({"moderation_state": "published"}), H,
  "patch draft to published")
r("basic:moderator", "PATCH", f"{C}/{D1}", doc({"title": "JSON:API published, edited"}), H,
  "patch title of published: new default revision")
r("basic:moderator", "PATCH", f"{C}/{D1}",
  doc({"title": "JSON:API pending draft", "moderation_state": "draft"}), H,
  "patch published to draft: pending revision")
r("anon", "GET", f"{C}/{D1}", note="default revision after the pending draft")
r("basic:moderator", "PATCH", f"{C}/{D1}", doc({"title": "Again"}), H,
  "patch with a working copy: 400")
r("basic:moderator", "PATCH", f"{C}/{M}", doc({"moderation_state": "archived"}, M), H,
  "patch to archived without the permission: 422")
r("basic:moderator", "PATCH", f"{C}/{D2}", doc({"moderation_state": "archived"}), H,
  "patch draft to archived: invalid transition 422")
r("basic:moderator", "PATCH", f"{C}/{M}", doc({"status": False}, M), H, "patch status: 403")
r("basic:moderator", "PATCH", f"{C}/{M}", doc({"status": True}, M), H,
  "patch status unchanged: ignored")
r("basic:admin", "PATCH", f"{C}/{M}", doc({"moderation_state": "archived"}, M), H,
  "admin archives")
r("basic:moderator", "DELETE", f"{C}/{D1}", None, {}, "delete with a pending revision")
r("basic:moderator", "GET", f"{C}/{D2}", note="draft as the moderator")
# REST json.
RP = {"type": [{"target_id": "moderated"}], "title": [{"value": "REST draft"}],
      "moderation_state": [{"value": "draft"}]}
r("anon", "GET", "/node/9?_format=json", note="rest get moderated")
r("anon", "GET", "/node/1?_format=json", note="rest get article: moderation_state []")
r("basic:moderator", "POST", "/node?_format=json", RP, J, "rest post draft (nid 13)")
r("basic:moderator", "POST", "/node?_format=json",
  {"type": [{"target_id": "moderated"}], "title": [{"value": "REST default"}]}, J,
  "rest post without a state (nid 14)")
r("basic:moderator", "POST", "/node?_format=json",
  {"type": [{"target_id": "moderated"}], "title": [{"value": "REST status"}],
   "status": [{"value": True}]}, J, "rest post status: 403")
r("basic:moderator", "POST", "/node?_format=json",
  {"type": [{"target_id": "moderated"}], "title": [{"value": "REST bogus"}],
   "moderation_state": [{"value": "bogus"}]}, J, "rest post unknown state: 422")
r("basic:moderator", "PATCH", "/node/13?_format=json",
  {"type": [{"target_id": "moderated"}], "moderation_state": [{"value": "published"}]}, J,
  "rest patch draft to published")
r("basic:moderator", "PATCH", "/node/13?_format=json",
  {"type": [{"target_id": "moderated"}], "title": [{"value": "REST pending"}],
   "moderation_state": [{"value": "draft"}]}, J, "rest patch to draft: pending revision")
r("basic:moderator", "PATCH", "/node/13?_format=json",
  {"type": [{"target_id": "moderated"}], "title": [{"value": "REST over the pending draft"}]}, J,
  "rest patch the default revision again")
r("basic:moderator", "PATCH", "/node/14?_format=json",
  {"type": [{"target_id": "moderated"}], "moderation_state": [{"value": "archived"}]}, J,
  "rest patch invalid transition: 422")
r("basic:moderator", "PATCH", "/node/13?_format=json",
  {"type": [{"target_id": "moderated"}], "moderation_state": [{"value": "archived"}]}, J,
  "rest patch archive without the permission: 422")
r("basic:moderator", "PATCH", "/node/13?_format=json",
  {"type": [{"target_id": "moderated"}], "status": [{"value": False}]}, J,
  "rest patch status: 403")
r("basic:moderator", "DELETE", "/node/13?_format=json", None, {}, "rest delete")
r("basic:moderator", "GET", "/node/14?_format=json", note="rest get draft as the moderator")

print("# JSON:API and REST writes of a moderated bundle. "
      "Generated by gen_moderation.py.")
for e in out:
    print(json.dumps(e, ensure_ascii=False))
