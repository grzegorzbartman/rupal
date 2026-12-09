"""Read-only helpers for the block and menu journeys on the shared reference DB.

python3 -I db.py counts            table counts (baseline check)
python3 -I db.py cachetags <out>   all cachetags rows as JSON (tag -> invalidations)
python3 -I db.py config <prefix>   config rows whose name starts with <prefix> (decoded)
"""
import json
import os
import subprocess
import sys

# A sites-subdir scratch site (for example http://std-php): drush --uri.
URI = os.environ.get("JOURNEY_DRUSH_URI", "")
DRUSH = "ddev drush" + (" --uri=" + URI if URI else "")

TABLES = ["config", "menu_link_content", "menu_link_content_data", "menu_tree", "cachetags",
          "watchdog", "sessions", "key_value", "flood", "router"]


def q(sql):
    cmd = 'cd ~/rupal-ref && %s sql:query "%s"' % (DRUSH, sql.replace('"', '\\"'))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return [line.split("\t") for line in out.stdout.splitlines() if line.strip()]


def counts():
    return {t: int(q("SELECT COUNT(*) FROM %s" % t)[0][0]) for t in TABLES} | {
        "max_wid": int(q("SELECT COALESCE(MAX(wid), 0) FROM watchdog")[0][0])}


def cachetags():
    return {r[0]: int(r[1]) for r in q("SELECT tag, invalidations FROM cachetags")}


def php(code):
    cmd = "cd ~/rupal-ref && %s php:eval %s" % (DRUSH, json.dumps(code).replace("$", "\\$"))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return out.stdout


def config(prefix):
    code = ("$o=[];foreach(\\Drupal::database()->query(\"SELECT name, data FROM {config} WHERE collection = '' "
            "AND name LIKE :p\", [':p' => '%s%%'])->fetchAllKeyed() as $n => $d){$o[$n]=unserialize($d);} "
            "echo json_encode($o);" % prefix)
    out = json.loads(php(code) or "{}")
    return out if isinstance(out, dict) else {}


if __name__ == "__main__":
    what = sys.argv[1]
    if what == "counts":
        print(json.dumps(counts()))
    elif what == "cachetags":
        json.dump(cachetags(), open(sys.argv[2], "w"), indent=0, sort_keys=True)
    elif what == "config":
        print(json.dumps(config(sys.argv[2]), indent=1))
