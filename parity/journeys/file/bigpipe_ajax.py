"""BigPipe embedded AJAX responses on a cold render cache.

Usage (as root): python3 -I bigpipe_ajax.py <rupal url> <out dir> [path ...]

For each side (PHP, then Rupal) and each path (default `/admin/content`): log in as admin,
delete the block render cache items (PHP's `entity_view:block:default_admin_%` rows and
Rupal's `rupal:` rows of `cache_render`: the cold state), GET the page
and keep the embedded AJAX responses (`<script type="application/vnd.drupal-ajax"
data-big-pipe-replacement-for-placeholder-with-id=...>`); log out through the confirm form
in `finally`. The JSON of each response is compared byte for byte after masking the
`ajaxPageState.libraries` value (the page's library set: navigation and contextual are not
ported) and the form tokens. Rupal's cache rows are deleted at the end.
"""
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402

PHP = "http://rupal-ref.ddev.site"
EMBEDDED = re.compile(
    r'<script type="application/vnd\.drupal-ajax" data-big-pipe-replacement-for-placeholder-with-id="([^"]*)">\n(.*?)\n</script>',
    re.S)


def mysql(sql):
    subprocess.run(["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev mysql -N -B -e \"%s\"" % sql],
                   check=True, capture_output=True, text=True)


def cold():
    mysql("DELETE FROM cache_render WHERE cid LIKE 'entity_view:block:default_admin_%' OR cid LIKE 'rupal:%'")


def mask(s):
    s = re.sub(r'(\\u0022libraries\\u0022:\\u0022|"libraries":")[A-Za-z0-9_-]+', r'\1LIBS', s)
    s = re.sub(r'form-[A-Za-z0-9_-]{43}', 'form-BUILD', s)
    return s


def capture(base, out, paths):
    c = Client(base)
    c.login()
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "sessions.txt"), "a") as f:
        f.write("\n".join(c.session_ids()) + "\n")
    result = {}
    try:
        for path in paths:
            cold()
            st, h, page = c.get(path)
            slug = re.sub(r"[^A-Za-z0-9]+", "_", path).strip("_")
            open(os.path.join(out, slug + ".html"), "w").write(page)
            result[path] = [(pid, body) for pid, body in EMBEDDED.findall(page)]
    finally:
        c.logout()
    return result


def summary(cmds):
    out = []
    for c in cmds:
        x = c.get("command")
        if x == "add_js" or x == "add_css":
            out.append("%s %s %s" % (x, c.get("selector", ""), [d.get("src") or d.get("href") for d in c["data"]]))
        elif x == "settings":
            out.append("settings %s" % list(c["settings"].keys()))
        else:
            out.append("%s %s" % (x, c.get("method")))
    return out


def main():
    rupal, out = sys.argv[1].rstrip("/"), sys.argv[2]
    paths = sys.argv[3:] or ["/admin/content"]
    sides = {}
    try:
        for name, base in (("php", PHP), ("rupal", rupal)):
            sides[name] = capture(base, os.path.join(out, name), paths)
    finally:
        mysql("DELETE FROM cache_render WHERE cid LIKE 'rupal:%'")
    same = True
    for path in paths:
        a, b = sides["php"][path], sides["rupal"][path]
        print("%s: %d embedded responses (php), %d (rupal)" % (path, len(a), len(b)))
        if [x[0] for x in a] != [x[0] for x in b]:
            same = False
            print("  DIFF placeholder IDs")
        for (pid, ja), (_, jb) in zip(a, b):
            ok = mask(ja) == mask(jb)
            same = same and ok
            label = re.sub(r"&amp;.*", "", pid)[:60]
            print("  %s %s (%d bytes)" % ("same" if ok else "DIFF", label, len(ja)))
            if not ok:
                print("    php:   %s" % summary(json.loads(ja)))
                print("    rupal: %s" % summary(json.loads(jb)))
    print("ALL SAME" if same else "DIFFERENCES")


if __name__ == "__main__":
    main()
