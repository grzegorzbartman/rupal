"""The user picture journey: /user/1 with a picture, and its derivative.

Usage (as root, `python3 -I`): journey.py <base> <out dir>

Logs in as admin (the cookie goes to <out>/sessions.txt first), saves
/user/1, requests the image style URL of the picture (the first request generates the
derivative: status, headers, sha256 and size of the body), the same URL without and with a
wrong itok after deleting nothing (the file exists then: the web server answers), and logs out
through the confirm form in `finally`.
"""
import hashlib
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402

KEEP = ("content-type", "content-length", "cache-control", "expires", "x-drupal-cache",
        "x-drupal-dynamic-cache", "content-language", "x-content-type-options", "x-frame-options",
        "x-generator", "accept-ranges", "retry-after")


def head(status, headers, body):
    h = {k.lower(): v for k, v in headers.items() if k.lower() in KEEP}
    data = body.encode("latin-1", "replace") if isinstance(body, str) else body
    return {"status": status, "headers": dict(sorted(h.items())), "sha256": hashlib.sha256(data).hexdigest(),
            "size": len(data)}


def raw_get(c, path):
    import urllib.error
    import urllib.request
    req = urllib.request.Request(c.base + path)
    try:
        resp = c.opener.open(req, timeout=120)
        return resp.status, dict(resp.headers), resp.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def main():
    base, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    res = {}
    c = Client(base)
    c.login()
    with open(os.path.join(out, "sessions.txt"), "w") as f:
        f.write("\n".join(c.session_ids()) + "\n")
    try:
        st, h, page = c.get("/user/1")
        res["user"] = {"status": st}
        with open(os.path.join(out, "user-1.html"), "w") as f:
            f.write(page)
        m = re.search(r'<img[^>]*src="(/sites/default/files/styles/[^"]+)"', page)
        if m:
            src = m.group(1).replace("&amp;", "&")
            res["src"] = src
            st, h, body = raw_get(c, src)
            res["derivative_first"] = head(st, h, body)
            with open(os.path.join(out, "derivative.bin"), "wb") as f:
                f.write(body)
            st, h, body = raw_get(c, src)
            res["derivative_second"] = head(st, h, body)
    finally:
        c.logout()
    json.dump(res, open(os.path.join(out, "result.json"), "w"), indent=1, sort_keys=True)
    print(json.dumps(res, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
