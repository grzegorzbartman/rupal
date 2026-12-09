"""Tempstore and config rows of a view on a scratch site.

  rows.py dump <db> <view> <out prefix>   writes <prefix>.tempstore (the `ViewUI` row of
                                          `tempstore.shared.views`, or nothing) and
                                          <prefix>.config (`views.view.<view>`), raw bytes
  rows.py cmp <prefix a> <prefix b>       compares both files; in the tempstore row the
                                          10-digit `updated` times and the value of
                                          `stringTranslation` (PHP's TranslationManager,
                                          Rupal's `N;`) are masked; with MASK_UUID=1 the
                                          UUIDs too (a view the wizard created on each side)
  rows.py clear <db> <view>               deletes the view's tempstore row
  rows.py drop <db> <view>                deletes the view's tempstore row, config row and
                                          cached config (a view a journey created; scratch
                                          sites only, never a cachetags row)

The rows are read with `mysql --raw` in the ddev database container (copy bytes,
never displayed text).
"""
import os
import re
import subprocess
import sys

CONTAINER = "ddev-rupal-ref-db"


def query(db, sql):
    r = subprocess.run(
        ["docker", "exec", CONTAINER, "mysql", "-uroot", "-proot", "--raw", "-N", "-B", "-e", sql, db],
        capture_output=True,
    )
    # PHP creates key_value_expire on its first write: a missing
    # table holds no row.
    if r.returncode and b"doesn't exist" in r.stderr and b"key_value_expire" in r.stderr:
        return b""
    r.check_returncode()
    return r.stdout


def unescape(raw):
    # mysql -B escapes \0, \t, \n and \\ even with --raw for binary-safe output.
    out = bytearray()
    i = 0
    while i < len(raw):
        c = raw[i]
        if c == 0x5C and i + 1 < len(raw):
            n = raw[i + 1]
            out += {0x30: b"\0", 0x74: b"\t", 0x6E: b"\n", 0x5C: b"\\"}.get(n, bytes([c, n]))
            i += 2
            continue
        out.append(c)
        i += 1
    return bytes(out)


def mask(b):
    b = re.sub(rb'(s:7:"updated";i:)\d{10}', rb"\1T", b)
    b = re.sub(rb'(s:\d+:"\\0Drupal\\\\Core\\\\TempStore\\\\Lock\\0updated";i:)\d{10}', rb"\1T", b)
    b = re.sub(rb'(Lock\x00updated";i:)\d{10}', rb"\1T", b)
    pat = re.compile(rb's:20:"\x00\*\x00stringTranslation";')
    pos = 0
    while True:
        m = pat.search(b, pos)
        if not m:
            break
        start = m.end()
        if b[start:start + 2] == b"N;":
            end = start + 2
        else:
            # An object: skip to its matching closing brace (strings skipped by length).
            depth, j = 0, b.index(b"{", start)
            while True:
                if b[j:j + 2] == b"s:" and b[j - 1:j] in (b";", b"{", b"}"):
                    n = int(b[j + 2:b.index(b":", j + 2)])
                    j = b.index(b':"', j + 2) + 2 + n + 2
                    continue
                if b[j:j + 1] == b"{":
                    depth += 1
                elif b[j:j + 1] == b"}":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            end = j + 1
        b = b[:start] + b"X;" + b[end:]
        pos = start + 2
    return b


cmd = sys.argv[1]
if cmd == "dump":
    db, view, prefix = sys.argv[2:5]
    t = query(db, "SELECT value FROM key_value_expire WHERE collection='tempstore.shared.views' AND name='%s'" % view)
    c = query(db, "SELECT data FROM config WHERE collection='' AND name='views.view.%s'" % view)
    open(prefix + ".tempstore", "wb").write(unescape(t.rstrip(b"\n")))
    open(prefix + ".config", "wb").write(unescape(c.rstrip(b"\n")))
    print("tempstore %d bytes, config %d bytes" % (len(t), len(c)))
elif cmd == "cmp":
    a, b = sys.argv[2:4]
    bad = 0
    for ext in ("tempstore", "config"):
        x, y = open(a + "." + ext, "rb").read(), open(b + "." + ext, "rb").read()
        if ext == "tempstore":
            x, y = mask(x), mask(y)
        if os.environ.get("MASK_UUID"):
            # A view each side created (the wizard's random UUID).
            uuid = rb'(s:36:")[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"'
            x, y = re.sub(uuid, rb'\1UUID"', x), re.sub(uuid, rb'\1UUID"', y)
        if x == y:
            print("%s: equal (%d bytes)" % (ext, len(x)))
        else:
            bad += 1
            i = next((i for i in range(min(len(x), len(y))) if x[i] != y[i]), min(len(x), len(y)))
            print("%s: DIFFER at byte %d (%d vs %d bytes)" % (ext, i, len(x), len(y)))
            print("  a: %r" % x[max(0, i - 150):i + 150])
            print("  b: %r" % y[max(0, i - 150):i + 150])
    sys.exit(1 if bad else 0)
elif cmd == "clear":
    db, view = sys.argv[2:4]
    query(db, "DELETE FROM key_value_expire WHERE collection='tempstore.shared.views' AND name='%s'" % view)
elif cmd == "drop":
    db, view = sys.argv[2:4]
    name = "views.view.%s" % view
    query(db, "DELETE FROM key_value_expire WHERE collection='tempstore.shared.views' AND name='%s'" % view)
    query(db, "DELETE FROM config WHERE collection='' AND name='%s'" % name)
    query(db, "DELETE FROM cache_config WHERE cid='%s'" % name)
elif cmd == "restore":
    # Scratch sites only: writes the config bytes of <prefix>.config back and
    # drops the cached copy (never a cachetags row).
    db, view, prefix = sys.argv[2:5]
    data = open(prefix + ".config", "rb").read()
    name = "views.view.%s" % view
    query(db, "UPDATE config SET data=0x%s WHERE collection='' AND name='%s'" % (data.hex(), name))
    query(db, "DELETE FROM cache_config WHERE cid='%s'" % name)
