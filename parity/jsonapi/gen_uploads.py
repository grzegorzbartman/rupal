#!/usr/bin/env python3
"""Writes parity/jsonapi/uploads.jsonl: JSON:API file uploads (new and existing
resource, the errors of `FileUpload`) and the API DELETE of users (JSON:API
with each `user.settings:cancel_method`, REST's `$entity->delete()`).

The site is a scratch site made with setup.php, write-setup.php,
rest-setup.php and upload-setup.php (users: 2 alice, 4 writer, 5 carol,
6 dave, 7 erin, 8 frank, 9 gina, 10 hank). Run:
  python3 -I parity/jsonapi/gen_uploads.py > parity/jsonapi/uploads.jsonl
"""

import base64
import json

PIXEL = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
# Over field_small's 1 KB: the pixel and 2000 fixed bytes.
BIG = PIXEL + bytes(i % 251 for i in range(2000))
NEW = "/jsonapi/node/article/field_image"
WRITER_ARTICLE = "03000000-0000-4000-8000-000000000001"
ADMIN_ARTICLE = "01000000-0000-4000-8000-000000000001"
OCTET = "application/octet-stream"


def user_uuid(i):
    return f"04000000-0000-4000-8000-{i:012d}"


def upload(user, path, filename=None, data=PIXEL, note="", disposition=None, headers=None):
    h = {"Content-Type": OCTET}
    if disposition is not None:
        h["Content-Disposition"] = disposition
    elif filename is not None:
        h["Content-Disposition"] = f'file; filename="{filename}"'
    h.update(headers or {})
    return {"user": user, "method": "POST", "path": path, "headers": h,
            "body_b64": base64.b64encode(data).decode(), "note": note}


def delete(user, path, note=""):
    return {"user": user, "method": "DELETE", "path": path, "headers": {}, "note": note}


def drush(cmd):
    return {"drush": cmd}


out = [
    upload("basic:writer", NEW, "pixel.png", note="new resource: 201"),
    upload("basic:writer", NEW, "pixel.png", note="the same name: pixel_0.png"),
    upload("basic:writer", NEW, "notes.txt", note="extension: 422"),
    upload("basic:writer", NEW, note="no Content-Disposition: 400"),
    upload("basic:writer", NEW, disposition='file; name="a.png"', note="no filename: 400"),
    upload("basic:writer", NEW, disposition='file; filename*="a.png"', note="filename*: 400"),
    upload("basic:writer", NEW, "fake.png", data=b"not an image", note="FileIsImage: 422"),
    upload("basic:writer", "/jsonapi/node/article/field_small", "big.png", data=BIG,
           note="max_filesize 1 KB: 422"),
    upload("basic:writer", "/jsonapi/node/article/field_nope", "a.png", note="unknown field: 404"),
    upload("basic:writer", "/jsonapi/node/article/title", "a.png", note="not a file field: 500"),
    upload("basic:alice", NEW, "a.png", note="no create access: 403"),
    upload("anon", NEW, "a.png", note="anonymous: basic_auth challenge"),
    upload("basic:writer", NEW, "a.png", headers={"Content-Type": "application/json"},
           note="not octet-stream: 415"),
    upload("writer", NEW, "cookie.png", note="session without X-CSRF-Token: 403"),
    upload("writer", NEW, "cookie.png", headers={"X-CSRF-Token": "{token}"},
           note="session with X-CSRF-Token: 201"),
    upload("basic:writer", NEW, "../../a b.png", note="path stripped: basename"),
    upload("basic:writer", NEW, "evil.php.png", note="munged name"),
    upload("basic:writer", f"/jsonapi/node/article/{WRITER_ARTICLE}/field_image", "pixel.png",
           note="existing resource, single value: 200"),
    upload("basic:writer", f"/jsonapi/node/article/{WRITER_ARTICLE}/field_small", "pixel.png",
           note="existing resource, multiple values: 200"),
    upload("basic:writer", f"/jsonapi/node/article/{WRITER_ARTICLE}/field_small", "pixel.png",
           note="existing resource, appended: 200"),
    upload("basic:writer", f"/jsonapi/node/article/{ADMIN_ARTICLE}/field_image", "pixel.png",
           note="existing resource without update access: 403"),
    upload("basic:writer", "/jsonapi/node/article/01000000-0000-4000-8000-000000000099/field_image",
           "pixel.png", note="existing resource, unknown UUID: 404"),
    delete("basic:alice", f"/jsonapi/user/user/{user_uuid(1)}", "user DELETE without permission: 403"),
    delete("basic:admin", f"/jsonapi/user/user/{user_uuid(1)}", "carol: user_cancel_block"),
    drush("cset -y user.settings cancel_method user_cancel_block_unpublish"),
    delete("basic:admin", f"/jsonapi/user/user/{user_uuid(2)}", "dave: user_cancel_block_unpublish"),
    drush("cset -y user.settings cancel_method user_cancel_reassign"),
    delete("basic:admin", f"/jsonapi/user/user/{user_uuid(3)}", "erin: user_cancel_reassign"),
    drush("cset -y user.settings cancel_method user_cancel_delete"),
    delete("basic:admin", f"/jsonapi/user/user/{user_uuid(4)}", "frank: user_cancel_delete"),
    drush("cset -y user.settings cancel_method user_cancel_block"),
    delete("basic:hank", f"/jsonapi/user/user/{user_uuid(6)}", "hank cancels the own account"),
    delete("basic:alice", "/user/9?_format=json", "REST user DELETE without permission: 403"),
    delete("basic:admin", "/user/9?_format=json", "REST: gina deleted with her article"),
    delete("basic:admin", "/user/99?_format=json", "REST: unknown user: 404"),
]
print("# JSON:API uploads and API user DELETEs. Generated by gen_uploads.py.")
for r in out:
    print(json.dumps(r))
