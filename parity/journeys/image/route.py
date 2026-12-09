"""The image.style_public route without a session.

Usage (as root, `python3 -I`): route.py <base> <out dir> <derivative path> <valid url> <missing-source url>

<derivative path> is the local file of the valid URL's derivative; it must not exist at the
start. Steps: the URL without itok and with a wrong itok (404, nothing written), a missing source
with a valid token (404 text), then 4 concurrent requests of the valid URL (the lock: 200 or 503
with Retry-After; one file). Writes <out>/route.json.
"""
import concurrent.futures
import hashlib
import json
import os
import sys
import urllib.error
import urllib.request

KEEP = ("content-type", "cache-control", "x-drupal-cache", "x-drupal-dynamic-cache", "retry-after")


def get(url):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        r = opener.open(urllib.request.Request(url), timeout=120)
        st, h, body = r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        st, h, body = e.code, dict(e.headers), e.read()
    h = {k.lower(): v for k, v in h.items() if k.lower() in KEEP}
    text = body.decode("utf-8", "replace") if not h.get("content-type", "").startswith("image/") else None
    return {"status": st, "headers": dict(sorted(h.items())),
            "body": text if text is not None and len(text) < 200 else hashlib.sha256(body).hexdigest()[:16],
            "page_title": (text.split("<title>", 1)[1].split("</title>", 1)[0] if text and "<title>" in text else None)}


def main():
    base, out, path, valid, missing = sys.argv[1:6]
    if os.path.exists(path):
        raise SystemExit("derivative exists: " + path)
    bare = valid.split("?", 1)[0]
    res = {
        "no_itok": get(base + bare),
        "wrong_itok": get(base + bare + "?itok=AAAAAAAA"),
        "written_after_bad_tokens": os.path.exists(path),
        "missing_source": get(base + missing),
    }
    with concurrent.futures.ThreadPoolExecutor(4) as ex:
        results = list(ex.map(lambda _: get(base + valid), range(4)))
    res["concurrent_statuses"] = sorted(r["status"] for r in results)
    res["concurrent_200"] = next((r for r in results if r["status"] == 200), None)
    res["concurrent_503"] = next((r for r in results if r["status"] == 503), None)
    res["written"] = os.path.exists(path)
    os.makedirs(out, exist_ok=True)
    json.dump(res, open(os.path.join(out, "route.json"), "w"), indent=1, sort_keys=True)
    print(json.dumps(res, indent=1, sort_keys=True))


if __name__ == "__main__":
    main()
