#!/usr/bin/env python3
"""Generates parity/jsonapi/rest-xml.jsonl (REST `xml` and `PUT`).

python3 -I parity/jsonapi/gen_rest_xml.py > parity/jsonapi/rest-xml.jsonl

Runs like rest.jsonl (parity/jsonapi/writes.py) on the dump made after
rest-xml-setup.php (on top of rest-setup.php): `rest.resource.entity.node`
with GET/POST/PATCH/DELETE in `json` and `xml`, `basic_auth` + `cookie`.
Users `basic:<name>` send HTTP Basic credentials.
"""

import json

X = {"Content-Type": "text/xml"}
AX = {"Content-Type": "application/xml"}
XT = {"Content-Type": "text/xml", "X-CSRF-Token": "{token}"}
J = {"Content-Type": "application/json"}
T2 = "0e000000-0000-4000-8000-000000000002"

out = []


def r(user, method, path, body=None, headers=None, note=""):
    e = {"user": user, "method": method, "path": path, "headers": dict(headers or {}),
         "note": note}
    if body is not None:
        e["body"] = body
    out.append(e)


# GET in xml (and json beside it: one dynamic page cache item per format).
r("anon", "GET", "/node/1?_format=xml", note="xml get")
r("anon", "GET", "/node/1?_format=json", note="json get after xml")
r("anon", "GET", "/node/1?_format=xml", note="xml get again")
r("anon", "GET", "/node/7?_format=xml", note="xml get page")
r("anon", "GET", "/node/6?_format=xml", note="xml unpublished: 401")
r("basic:admin", "GET", "/node/6?_format=xml", note="xml unpublished as admin")
r("anon", "GET", "/node/999?_format=xml", note="xml 404")
r("admin", "GET", "/node/2?_format=xml", note="xml get with session")
# POST with xml bodies.
r("basic:admin", "POST", "/node?_format=xml",
  '<?xml version="1.0"?><response><type>article</type><title><value>XML created</value>'
  '</title></response>', X, "xml post scalar bundle")
r("basic:admin", "POST", "/node?_format=json",
  '<response><type><item key="0"><target_id>article</target_id></item></type>'
  '<title><item key="0"><value>XML items</value></item></title><body><item key="0">'
  '<value>&lt;p&gt;B &amp; C&lt;/p&gt;</value><format>basic_html</format></item></body>'
  '</response>', AX, "xml body, json response")
r("basic:admin", "POST", "/node?_format=xml",
  {"type": [{"target_id": "article"}], "title": [{"value": "JSON in, XML out"}],
   "body": [{"value": "<p>J</p>", "format": "basic_html"}]}, J, "json body, xml response")
r("basic:admin", "POST", "/node?_format=xml",
  '<?xml version="1.0"?>\n<response>\n  <type>article</type>\n  <title>\n'
  '    <value>Indented été</value>\n  </title>\n</response>\n', X,
  "xml indented, non-ASCII")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>X</title></response>", X, "xml tag mismatch")
r("basic:admin", "POST", "/node?_format=xml", "not xml", X, "not xml")
r("basic:admin", "POST", "/node?_format=xml", "   ", X, "blank body")
r("basic:admin", "POST", "/node?_format=xml",
  "<!DOCTYPE r><r><type>article</type></r>", X, "doctype")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type></response><x/>", X, "extra content")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>&foo;</value></title></response>", X,
  "undefined entity")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type><target_id>article</target_id></type><title><value>X</value></title>"
  "</response>", X, "bundle as a map: 422")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title>T</title></response>", X, "scalar field: 422")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title></title></response>", X, "empty title: 422")
r("basic:admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>x</value></title><nope>1</nope></response>",
  X, "unknown field: 422")
r("basic:admin", "POST", "/node?_format=xml", "x", {"Content-Type": "text/plain"},
  "xml 415")
r("basic:admin", "PATCH", "/node/1?_format=xml", "x", {"Content-Type": "text/plain"},
  "xml patch 415")
r("anon", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>A</value></title></response>", X,
  "xml anonymous: 401")
r("admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>A</value></title></response>", X,
  "xml cookie without token")
r("admin", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>Cookie XML</value></title></response>", XT,
  "xml cookie with token")
r("basic:writer", "POST", "/node?_format=xml",
  "<response><type>article</type><title><value>Writer XML</value></title></response>", X,
  "xml post writer")
# PATCH with xml bodies.
r("basic:writer", "PATCH", "/node/14?_format=xml",
  '<response><type>article</type><title><item key="0"><value>Writer XML patched</value>'
  '</item></title></response>', X, "xml patch own")
r("basic:writer", "PATCH", "/node/14?_format=xml",
  "<response><type>article</type><uid><target_id>1</target_id></uid></response>", X,
  "xml patch uid: 403")
r("basic:admin", "PATCH", "/node/9?_format=xml",
  "<response><type>article</type><body><value>&lt;p&gt;one&lt;/p&gt;</value>"
  "<format>basic_html</format></body></response>", X, "GET-shaped body: 3 items, 422")
r("basic:admin", "PATCH", "/node/9?_format=xml",
  "<response><type>article</type><field_tags><target_id>1</target_id></field_tags>"
  "<field_tags><target_id>2</target_id></field_tags></response>", X,
  "repeated elements: two tags")
r("basic:admin", "PATCH", "/node/1?_format=xml",
  f'<response><type>article</type><field_tags><item key="0"><target_uuid>{T2}'
  '</target_uuid></item></field_tags></response>', X, "tag by uuid")
r("basic:admin", "GET", "/node/9?_format=xml", note="xml get patched")
# PUT: no route of the method.
r("basic:admin", "PUT", "/node/1?_format=xml",
  "<response><type>article</type></response>", X, "put xml: 405")
r("basic:admin", "PUT", "/node/1?_format=json", {"type": [{"target_id": "article"}]}, J,
  "put json: 405")
r("basic:admin", "PUT", "/node?_format=json", {"type": [{"target_id": "article"}]}, J,
  "put collection: 405")
r("anon", "PUT", "/node/1?_format=xml", "<response/>", X, "put anonymous: 405")
# DELETE.
r("basic:writer", "DELETE", "/node/14?_format=xml", None, {}, "xml delete own")
r("basic:admin", "GET", "/node/14?_format=xml", note="xml get deleted")
# Errors of a data format outside the REST controller.
r("anon", "GET", "/rest-no-such-path?_format=xml", note="no route in xml: 404")
r("anon", "GET", "/admin?_format=xml", note="route access 403 in xml")
r("anon", "GET", "/user/login?_format=xml", note="render array in xml: 406")
r("anon", "GET", "/node/999?_format=csv", note="param not converted, no encoder: plain 404")
r("anon", "PUT", "/user/login?_format=xml", note="router 405 in xml")
r("anon", "PATCH", "/node/1?_format=csv", None, {"Content-Type": "text/csv"}, "format filter 406, csv")

print("# REST xml + PUT parity requests. Generated by gen_rest_xml.py.")
for e in out:
    print(json.dumps(e))
