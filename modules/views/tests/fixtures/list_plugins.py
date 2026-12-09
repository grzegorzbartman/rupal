"""Lists the Views plugins of Drupal core: type, id, module. Usage: python3 -I list_plugins.py <drupal root>"""
import os
import re
import sys

root = sys.argv[1]
pat = re.compile(r"""#\[Views(\w+)\(\s*(?:id:\s*)?["']([^"']+)["']""", re.S)
out = []
for d, _, files in os.walk(os.path.join(root, "core")):
    if "/tests/" in d + "/" or "/node_modules" in d:
        continue
    for f in files:
        if not f.endswith(".php"):
            continue
        p = os.path.join(d, f)
        s = open(p, encoding="utf-8", errors="replace").read()
        for m in pat.finditer(s):
            mod = re.search(r"core/(?:modules|lib/Drupal/Core)/?(\w*)", p)
            out.append((m.group(1), m.group(2), mod.group(1) if mod else "?"))
for t, i, m in sorted(out):
    print("%s\t%s\t%s" % (t, i, m))
print(len(out), file=sys.stderr)
