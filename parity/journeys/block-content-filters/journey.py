"""The exposed filters of the content block list, the contextual links of a placed content block
 and a file reference in a term description: PHP and Rupal read the same scratch database; the listed rows, the exposed form
values, the contextual links and the rendered `<img>` attributes are compared.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

    S501_SITE=bce-scratch parity/journeys/standard-501/scratch.sh up
    # then rupal serve (the drupal-themes build) on bce_scratch with Host bce-scratch and the
    # hash_salt of sites/bce-scratch/settings.php (a new one at each `up`)
    S501_SITE=bce-scratch parity/journeys/standard-501/scratch.sh down
    docker exec ddev-rupal-ref-db rm -f /tmp/rupal_bce_s0.sql

The script refuses to run unless `sites/<JOURNEY_HOST>` exists and its database answers
. `seed` adds a second block type (`other`), three content blocks (one of them
placed in the `content` region of the default theme) and two tags terms whose descriptions have
an `editor_file_reference` image (the second with an unknown UUID); each side starts from that dump (`standard-501/journey.py`).
Masked: the `src` of `filter_html_image_secure`'s error icon (Drupal's
`core/misc/icons/e32700/error.svg`, Rupal's own icon. Both sides
use the same database, private key and hash salt (contextual tokens are equal).
"""
import base64
import hashlib
import hmac
import html
import json
import os
import re
import sys

os.environ.setdefault("JOURNEY_HOST", "bce-scratch")
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "standard-501"))
import journey as j  # noqa: E402

SITE_DIR = "/home/dev/rupal-ref/web/sites/" + os.environ["JOURNEY_HOST"]
j.DUMP = "/tmp/rupal_bce_s0.sql"
j.SEED_PHP = r"""
use Drupal\block_content\Entity\BlockContent;
use Drupal\block_content\Entity\BlockContentType;
use Drupal\taxonomy\Entity\Term;
BlockContentType::create(['id' => 'other', 'label' => 'Other type', 'revision' => FALSE])->save();
$a = BlockContent::create(['type' => 'basic', 'info' => 'Rupal alpha block', 'body' => ['value' => '<p>Alpha</p>', 'format' => 'basic_html'], 'reusable' => TRUE]);
$a->save();
BlockContent::create(['type' => 'other', 'info' => 'Rupal beta block', 'reusable' => TRUE])->save();
BlockContent::create(['type' => 'basic', 'info' => 'Gamma', 'reusable' => TRUE])->save();
\Drupal\block\Entity\Block::create(['id' => 'rupal_bce_block', 'theme' => \Drupal::config('system.theme')->get('default'), 'region' => 'content', 'weight' => -20, 'plugin' => 'block_content:' . $a->uuid(), 'settings' => ['label' => 'Rupal alpha']])->save();
file_put_contents('public://rupal-bce.png', base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAIAAAASFvFNAAAAEElEQVR4nGP4z8AAQQxwFgBB0gX7h/C5SAAAAABJRU5ErkJggg=='));
$file = \Drupal\file\Entity\File::create(['uri' => 'public://rupal-bce.png', 'filename' => 'rupal-bce.png', 'uid' => 1, 'status' => 1]);
$file->save();
$img = '<img data-entity-type="file" data-entity-uuid="' . $file->uuid() . '" src="/old/path.png" alt="Rupal term image">';
Term::create(['vid' => 'tags', 'name' => 'Rupal pictured', 'description' => ['value' => '<p>Term</p>' . $img, 'format' => 'basic_html']])->save();
Term::create(['vid' => 'tags', 'name' => 'Rupal missing', 'description' => ['value' => '<img data-entity-type="file" data-entity-uuid="00000000-0000-0000-0000-000000000000" src="/gone.png" alt="Gone">', 'format' => 'basic_html']])->save();
\Drupal::keyValueExpirable('rupal_bce')->setWithExpire('rupal_bce', 1, 3600);
"""

QUERIES = [
    "",
    "?info=beta",
    "?info=RUPAL",
    "?info=nothing",
    "?type=other",
    "?type=basic",
    "?type=All",
    "?langcode=en",
    "?langcode=***LANGUAGE_language_interface***",
    "?langcode=zxx",
    "?info=rupal&type=basic",
    "?info=Gamma&type=basic&langcode=en&order=info&sort=desc",
    "?type=nonexistent",
]


def text(fragment):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", fragment))).strip()


def listing(page):
    """The rows of the list table (cell texts, link targets), the exposed form values and the
    empty text."""
    rows = []
    m = re.search(r"<tbody>(.*?)</tbody>", page, re.S)
    if m:
        for tr in re.findall(r"<tr\b[^>]*>(.*?)</tr>", m.group(1), re.S):
            cells = [text(c) for c in re.findall(r"<td\b[^>]*>(.*?)</td>", tr, re.S)]
            hrefs = [html.unescape(h) for h in re.findall(r'href="([^"]*)"', tr)]
            rows.append({"cells": cells, "hrefs": hrefs})
    form = {}
    fm = re.search(r'<form[^>]*id="views-exposed-form-block-content-page-1".*?</form>', page, re.S)
    if fm:
        f = fm.group(0)
        for name in ("info",):
            v = re.search(r'<input[^>]*name="%s"[^>]*>' % name, f)
            form[name] = html.unescape(re.search(r'value="([^"]*)"', v.group(0)).group(1)) if v and 'value="' in v.group(0) else None
        for name in ("type", "langcode"):
            s = re.search(r'<select[^>]*name="%s"[^>]*>(.*?)</select>' % name, f, re.S)
            if s:
                opts = re.findall(r'<option([^>]*)value="([^"]*)"([^>]*)>(.*?)</option>', s.group(1), re.S)
                form[name] = {
                    "options": [(html.unescape(v), text(t)) for _, v, _, t in opts],
                    "selected": [html.unescape(v) for a, v, b, _ in opts if "selected" in a + b],
                }
    empty = re.search(r'<div class="view-empty">(.*?)</div>\s*</div>', page, re.S)
    return {"rows": rows, "form": form, "empty": text(empty.group(1)) if empty else None,
            "messages": j.messages(page)}


@j.as_admin
def run_list_filters(c):
    out = {}
    for q in QUERIES:
        st, h, page = c.get("/admin/content/block" + q)
        out[q or "(none)"] = {"status": st, **listing(page)}
    return out


def token(contextual_id):
    """`Crypt::hmacBase64($id, $hash_salt . $private_key)` of the scratch site."""
    pk = j.sql("SELECT value FROM key_value WHERE collection = 'state' AND name = 'system.private_key'")[0][0]
    pk = re.search(r'"(.*)"', pk).group(1)
    with open(SITE_DIR + "/settings.php") as f:
        salt = re.findall(r"\$settings\['hash_salt'\] = '([^']*)'", f.read())[-1]
    mac = hmac.new((salt + pk).encode(), contextual_id.encode(), hashlib.sha256).digest()
    return base64.urlsafe_b64encode(mac).decode().rstrip("=")


@j.as_admin
def run_contextual(c):
    # A front-end page of the default theme with the placed block (the term page): PHP prints
    # no contextual placeholder for the placeholdered content block (its build is a lazy
    # builder), so the block's IDs are posted as the contextual JS would send them.
    st, h, page = c.get("/taxonomy/term/1")
    pairs = re.findall(r'data-contextual-id="([^"]*)" data-contextual-token="([^"]*)"', page)
    pairs = [(html.unescape(i), html.unescape(t)) for i, t in pairs]
    out = {"status": st, "ids": [i for i, _ in pairs],
           "block": re.findall(r'<div id="block-rupal-bce-block"[^>]*>', page)}
    changed = j.sql("SELECT changed FROM block_content_field_data WHERE id = 1")[0][0]
    for extra in ("block:block=rupal_bce_block:langcode=en|block_content:block_content=1:changed=%s&langcode=en" % changed,
                  "block_content:block_content=1:changed=%s&langcode=en" % changed,
                  "block_content:block_content=2:changed=%s&langcode=en" % changed):
        pairs.append((extra, token(extra)))
    body = [("ids[]", i) for i, _ in pairs] + [("tokens[]", t) for _, t in pairs]
    st, h, resp = c.post("/contextual/render?_wrapper_format=json&destination=/taxonomy/term/1", body)
    out["render_status"] = st
    try:
        out["render"] = json.loads(resp)
    except ValueError:
        out["render"] = resp[:500]
    return out


ERROR_ICONS = ("/core/misc/icons/e32700/error.svg", "/rupal/themes/rupal_base/images/image-removed.svg")


def imgs(page):
    out = []
    for tag in re.findall(r"<img\b[^>]*data-entity-(?:uuid|type)[^>]*>", page):
        attrs = []
        for k, v in re.findall(r'([a-z-]+)="([^"]*)"', tag):
            # filter_html_image_secure's icon: Drupal's file, Rupal's own.
            if k == "src" and v.split("?")[0] in ERROR_ICONS:
                v = "<error icon>"
            attrs.append((k, v))
        out.append(sorted(attrs))
    return out


def term_page(name):
    def run(base):
        tid = j.sql("SELECT tid FROM taxonomy_term_field_data WHERE name = '%s'" % name)[0][0]
        out = {}
        anon = j.Client(base)
        st, h, page = anon.get("/taxonomy/term/" + tid)
        out["anonymous"] = {"status": st, "imgs": imgs(page)}
        admin = j.Client(base)
        admin.login()
        try:
            st, h, page = admin.get("/taxonomy/term/" + tid)
            out["admin"] = {"status": st, "imgs": imgs(page)}
        finally:
            admin.logout()
        return out
    return run


SCENARIOS = {
    "list-filters": run_list_filters,
    "contextual": run_contextual,
    "term-image": term_page("Rupal pictured"),
    "term-missing-file": term_page("Rupal missing"),
}


def main():
    if not os.path.isdir(SITE_DIR):
        raise SystemExit("no scratch site %s" % SITE_DIR)
    j.sql("SELECT 1")
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    names = sys.argv[4:] or list(SCENARIOS)
    os.makedirs(out, exist_ok=True)
    if not os.environ.get("BCE_SKIP_SEED"):
        j.seed(php)
    total = 0
    for name in names:
        result = {}
        for side, base in (("php", php), ("rupal", rupal)):
            j.restore()
            result[side] = SCENARIOS[name](base)
        with open(os.path.join(out, name + ".json"), "w") as f:
            json.dump(result, f, indent=1)
        d = j.diff(result["php"], result["rupal"])
        total += len(d)
        print("%s: %d differences" % (name, len(d)))
        for line in d[:40]:
            print("  " + line)
    j.restore()
    print("TOTAL %d differences in %d scenarios" % (total, len(names)))
    sys.exit(1 if total else 0)


if __name__ == "__main__":
    main()
