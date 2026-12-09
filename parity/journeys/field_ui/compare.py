"""Compare the per-step dumps of the PHP and the Rupal Field UI journey.

python3 -I -B compare.py <dir> [php label] [rupal label]

Per step: config rows (equal modulo `uuid`), dedicated table DDL (byte-equal), the
key_value rows of the journey (semantic), the cache tags each step invalidated (other agents'
tags filtered: only tags of config, entity, field and views caches), watchdog rows of the node
channel, tempstore entry names.
"""
import json
import os
import sys

STEPS = ["type", "text", "int", "form", "display", "deltext", "deltype"]
TAG_PREFIXES = ("config:node", "config:field", "config:core.", "config:entity_", "config:base_field",
                "entity_", "node_view", "views_data", "routes", "route_match", "local_task",
                "config:system.menu", "4xx-response", "http_response")


def load(d, label, step):
    with open(os.path.join(d, "%s-%s.json" % (label, step))) as f:
        return json.load(f)


def mask(v):
    if isinstance(v, dict):
        return {k: ("UUID" if k == "uuid" else mask(x)) for k, x in v.items()}
    return v


def tag_delta(prev, cur):
    return sorted(t for t, n in cur["cachetags"].items()
                  if prev["cachetags"].get(t) != n and t.startswith(TAG_PREFIXES))


def main():
    d = sys.argv[1]
    a = sys.argv[2] if len(sys.argv) > 2 else "php"
    b = sys.argv[3] if len(sys.argv) > 3 else "rupal"
    pa, pb = load(d, a, "baseline"), load(d, b, "baseline")
    total = 0
    for step in STEPS:
        x, y = load(d, a, step), load(d, b, step)
        out = []
        for name in sorted(set(x["config"]) | set(y["config"])):
            cx, cy = x["config"].get(name), y["config"].get(name)
            if cx is None or cy is None:
                out.append("config %s only in %s" % (name, a if cy is None else b))
            elif mask(cx) != mask(cy):
                for k in sorted(set(cx) | set(cy)):
                    if k != "uuid" and mask(cx.get(k)) != mask(cy.get(k)):
                        out.append("config %s.%s: %s=%s %s=%s" % (name, k, a, json.dumps(cx.get(k)), b, json.dumps(cy.get(k))))
        for t in sorted(set(x["tables"]) | set(y["tables"])):
            if x["tables"].get(t) != y["tables"].get(t):
                out.append("table %s: DDL differs (%s: %s, %s: %s)" % (
                    t, a, "present" if t in x["tables"] else "missing", b, "present" if t in y["tables"] else "missing"))
        for k in sorted(set(x["key_value"]) | set(y["key_value"])):
            if k.startswith("config.entity.key_store."):
                continue
            if mask(x["key_value"].get(k)) != mask(y["key_value"].get(k)):
                out.append("key_value %s: %s has %s, %s has %s" % (
                    k, a, sorted(x["key_value"].get(k) or {}) or None, b, sorted(y["key_value"].get(k) or {}) or None))
        ks = lambda z: sorted(v["0"] for kk, v in z["key_value"].items() if kk.startswith("config.entity.key_store."))  # noqa: E731
        if ks(x) != ks(y):
            out.append("key_value config.entity.key_store.*: %s=%s %s=%s" % (a, ks(x), b, ks(y)))
        tx, ty = tag_delta(pa, x), tag_delta(pb, y)
        if tx != ty:
            out.append("cachetags invalidated: only %s %s, only %s %s" % (
                a, sorted(set(tx) - set(ty)), b, sorted(set(ty) - set(tx))))
        wx = [(w["type"], w["message"]) for w in x["watchdog"] if w["type"] == "node" and w["wid"] > pa["counts"]["max_wid"]]
        wy = [(w["type"], w["message"]) for w in y["watchdog"] if w["type"] == "node" and w["wid"] > pb["counts"]["max_wid"]]
        if wx != wy:
            out.append("watchdog node: %s=%s %s=%s" % (a, wx, b, wy))
        if sorted(x["tempstore"]) != sorted(y["tempstore"]):
            out.append("tempstore: %s=%s %s=%s" % (a, x["tempstore"], b, y["tempstore"]))
        print("== %s: %d config, %d tables, %d differences" % (step, len(x["config"]), len(x["tables"]), len(out)))
        for line in out:
            print("   " + line)
        total += len(out)
        pa, pb = x, y
    print("total differences:", total)


if __name__ == "__main__":
    main()
