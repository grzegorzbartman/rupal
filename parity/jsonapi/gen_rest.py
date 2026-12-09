#!/usr/bin/env python3
"""Generates parity/jsonapi/rest.jsonl (basic_auth and rest).

python3 -I parity/jsonapi/gen_rest.py > parity/jsonapi/rest.jsonl

Runs like writes.jsonl (parity/jsonapi/writes.py) on the dump made after
rest-setup.php: rest + basic_auth enabled, `rest.resource.entity.node` with
GET/POST/PATCH/DELETE, `json`, `basic_auth` + `cookie`. Users `basic:<name>`
send HTTP Basic credentials (`basic:<name>:<password>` for a wrong one).
"""

import json

CT = "application/vnd.api+json"
H = {"Content-Type": CT}
A1 = "01000000-0000-4000-8000-000000000001"
A6 = "01000000-0000-4000-8000-000000000006"
B1 = "02000000-0000-4000-8000-000000000021"
C = "/jsonapi/node/article"
J = {"Content-Type": "application/json"}
JT = {"Content-Type": "application/json", "X-CSRF-Token": "{token}"}

out = []


def r(user, method, path, body=None, headers=None, note=""):
    e = {"user": user, "method": method, "path": path, "headers": dict(headers or {}),
         "note": note}
    if body is not None:
        e["body"] = body
    out.append(e)


# basic_auth on JSON:API routes (`_auth`: every provider).
r("basic:admin", "GET", f"{C}/{A6}", note="basic admin: unpublished")
r("basic:admin:wrong", "GET", f"{C}/{A6}", note="wrong password: anonymous")
r("basic:nobody", "GET", f"{C}/{A6}", note="unknown user: anonymous")
r("anon", "GET", f"{C}/{A6}", note="anonymous: challenge?")
r("basic:admin", "GET", "/jsonapi", note="entry point me link")
r("basic:writer", "POST", C, {"data": {"type": "node--article", "id": B1,
                                       "attributes": {"title": "Basic auth article"}}},
  H, "basic writer creates, no CSRF token")
r("basic:writer", "PATCH", f"{C}/{B1}", {"data": {"type": "node--article", "id": B1,
                                                 "attributes": {"title": "Basic patched"}}},
  H, "basic writer patches")
r("anon", "POST", C, {"data": {"type": "node--article", "attributes": {"title": "x"}}}, H,
  "anonymous create: challenge?")
r("basic:admin:wrong", "POST", C, {"data": {"type": "node--article", "attributes": {"title": "x"}}},
  H, "wrong password create")
r("basic:writer", "DELETE", f"{C}/{B1}", None, {}, "basic writer deletes")
r("basic:admin", "GET", "/jsonapi/node/article?page[limit]=1", note="collection")
# REST: GET.
r("anon", "GET", "/node/1?_format=json", note="rest get")
r("anon", "GET", "/node/7?_format=json", note="rest get page")
r("anon", "GET", "/node/6?_format=json", note="rest get unpublished")
r("basic:admin", "GET", "/node/6?_format=json", note="rest get unpublished as admin")
r("anon", "GET", "/node/999?_format=json", note="rest 404")
r("admin", "GET", "/node/2?_format=json", note="rest get with session")
# REST: writes.
P = {"type": [{"target_id": "article"}], "title": [{"value": "REST created"}],
     "body": [{"value": "<p>REST</p>", "format": "basic_html"}]}
r("basic:admin", "POST", "/node?_format=json", P, J, "rest post")
r("basic:admin", "POST", "/node?_format=json", {"type": [{"target_id": "article"}]}, J,
  "rest post invalid")
r("basic:admin", "POST", "/node?_format=json", P, {"Content-Type": "text/plain"}, "rest post 415")
r("admin", "POST", "/node?_format=json", P, J, "rest post cookie without token")
r("admin", "POST", "/node?_format=json", P, JT, "rest post cookie with token")
r("anon", "POST", "/node?_format=json", P, J, "rest post anonymous")
r("basic:writer", "POST", "/node?_format=json",
  {"type": [{"target_id": "article"}], "title": [{"value": "Writer REST"}]}, J, "rest post writer")
r("basic:writer", "PATCH", "/node/12?_format=json",
  {"type": [{"target_id": "article"}], "title": [{"value": "Writer REST patched"}]}, J,
  "rest patch own")
r("basic:writer", "PATCH", "/node/12?_format=json",
  {"type": [{"target_id": "article"}], "uid": [{"target_id": 1}]}, J, "rest patch uid")
r("basic:writer", "PATCH", "/node/1?_format=json",
  {"type": [{"target_id": "article"}], "title": [{"value": "x"}]}, J, "rest patch other")
r("basic:writer", "DELETE", "/node/12?_format=json", None, {}, "rest delete own")
r("basic:admin", "DELETE", "/node/11?_format=json", None, {}, "rest delete")
r("basic:admin", "GET", "/node/11?_format=json", note="rest get deleted")
# Errors of a data format outside the REST controller:
# serialization's DefaultExceptionSubscriber, FinalExceptionSubscriber.
r("anon", "GET", "/node/1?_format=xml", note="render array in xml: 406")
r("anon", "POST", "/node/1?_format=json", note="render array, POST: 406")
r("anon", "GET", "/node/999?_format=xml", note="param not converted in xml: 404")
r("anon", "GET", "/rest-no-such-path?_format=json", note="no route: cacheable 404")
r("anon", "GET", "/rest-no-such-path?_format=json", note="no route again: page cache hit")
r("anon", "GET", "/rest-no-such-path?_format=xml", note="no route in xml: 404")
r("anon", "GET", "/admin?_format=json", note="route access 403 with the reason")
r("anon", "GET", "/admin?_format=xml", note="route access 403 in xml")
r("basic:writer", "GET", "/admin?_format=json", note="403 with credentials")
r("anon", "PUT", "/user/login?_format=json", note="router 405 in json")
r("anon", "DELETE", "/node/1?_format=xml", note="format filter 406 with Link")
r("anon", "GET", "/user/login?_format=hal_json", note="no encoder: plain text 406")
# basic_auth's challenge of JSON:API's own access denials:
# AuthenticationSubscriber::onExceptionSendChallenge() turns every
# AccessDeniedHttpException of an anonymous request without credentials into
# a 401 (cacheable on GET: page cache MISS then HIT, dynamic page cache HIT for
# a wrong password).
T5 = "/jsonapi/taxonomy_term/tags/0e000000-0000-4000-8000-000000000005"
A6 = "/jsonapi/node/article/01000000-0000-4000-8000-000000000006"
r("anon", "GET", T5, note="unpublished term: 401")
r("anon", "GET", T5, note="unpublished term again: page cache hit")
r("basic:admin:wrong", "GET", T5, note="wrong password: dynamic cache hit of the 401")
r("anon", "GET", f"{A6}/relationships/uid", note="relationship route access: 401")
r("anon", "GET", f"{A6}/uid", note="related route access: 401")
r("anon", "GET", "/jsonapi/user/user?filter%5Bmail%5D=x", note="filter access: 401")
r("anon", "GET", "/jsonapi/node/article/01000000-0000-4000-8000-000000000001?resourceVersion=id%3A1",
  note="revision access: 401")
# With credentials no challenge: RelationshipRouteAccessCheck's own 403.
r("basic:writer", "GET", f"{A6}/relationships/uid", note="relationship route access: 403 message")
r("basic:writer", "GET", f"{A6}/uid", note="related route access: 403 message")
r("basic:admin:wrong", "GET", "/jsonapi/user/user/0d000000-0000-4000-8000-000000000002/roles",
  note="related route access: 403 with the entity access reason")

print("# basic_auth + rest parity requests. Generated by gen_rest.py.")
for e in out:
    print(json.dumps(e))
