"""The content block revisions UI and "Delete all" of content
blocks and taxonomy terms: PHP and Rupal from the same start
state, the responses (status, redirect, messages, title, the version history table) and the
rows after each scenario compared.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

    S501_SITE=bcr-scratch parity/journeys/standard-501/scratch.sh up
    # then rupal serve (the drupal-themes build) on bcr_scratch with Host bcr-scratch and the
    # hash_salt of sites/bcr-scratch/settings.php (a new one at each `up`)
    S501_SITE=bcr-scratch parity/journeys/standard-501/scratch.sh down
    docker exec ddev-rupal-ref-db rm -f /tmp/rupal_bcr_s0.sql

The scratch site is `parity/journeys/standard-501/scratch.sh up` with `S501_SITE=bcr-scratch`
(`Host: bcr-scratch`); the helpers (dump and restore before each side, `drush cr`,
messages, batch follow) are those of `standard-501/journey.py`. `seed` adds two content blocks
(the first with three revisions, an image of the `editor_file_reference` filter in each body
and a placed block in the `content` region of the default theme) and three tags terms (one a child).

Compared rows: `config` (data, new UUIDs masked), the table list, the `block_content*` and
`taxonomy_term*` tables, `taxonomy_index`, `path_alias`, `file_usage`, and the new `watchdog` rows of
`block_content` and `taxonomy` (without hostname, location, referer and timestamp). Not compared:
caches, sessions, the batch tables.
"""
import html
import json
import os
import re
import sys

os.environ.setdefault("JOURNEY_HOST", "bcr-scratch")
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "standard-501"))
import journey as j  # noqa: E402

j.DUMP = "/tmp/rupal_bcr_s0.sql"
j.LOG_TYPES = ("block_content", "taxonomy", "system")
j.SEED_PHP = r"""
use Drupal\block_content\Entity\BlockContent;
use Drupal\taxonomy\Entity\Term;
file_put_contents('public://rupal-bcr.png', base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAMAAAACCAIAAAASFvFNAAAAEElEQVR4nGP4z8AAQQxwFgBB0gX7h/C5SAAAAABJRU5ErkJggg=='));
$file = \Drupal\file\Entity\File::create(['uri' => 'public://rupal-bcr.png', 'filename' => 'rupal-bcr.png', 'uid' => 1, 'status' => 1]);
$file->save();
$img = '<img data-entity-type="file" data-entity-uuid="' . $file->uuid() . '" src="/old/path.png" alt="Rupal image">';
$b = BlockContent::create(['type' => 'basic', 'info' => 'Rupal block v1', 'body' => ['value' => '<p>One</p>' . $img, 'format' => 'basic_html'], 'reusable' => TRUE]);
$b->setRevisionLogMessage('first');
$b->save();
foreach (['v2', 'v3'] as $v) {
  $b->setNewRevision(TRUE);
  $b->set('info', 'Rupal block ' . $v);
  $b->set('body', ['value' => '<p>' . $v . '</p>' . $img, 'format' => 'basic_html']);
  $b->setRevisionLogMessage('log ' . $v);
  $b->setRevisionCreationTime(\Drupal::time()->getRequestTime());
  $b->setRevisionUserId(1);
  $b->save();
}
BlockContent::create(['type' => 'basic', 'info' => 'Rupal block two', 'reusable' => TRUE])->save();
\Drupal\block\Entity\Block::create(['id' => 'rupal_bcr_block', 'theme' => \Drupal::config('system.theme')->get('default'), 'region' => 'content', 'weight' => -20, 'plugin' => 'block_content:' . $b->uuid(), 'settings' => ['label' => 'Rupal block']])->save();
$parent = Term::create(['vid' => 'tags', 'name' => 'Rupal parent']);
$parent->save();
Term::create(['vid' => 'tags', 'name' => 'Rupal child', 'parent' => [$parent->id()]])->save();
Term::create(['vid' => 'tags', 'name' => 'Rupal other'])->save();
// The helpers of standard-501 read `key_value_expire` (made on first use).
\Drupal::keyValueExpirable('rupal_bcr')->setWithExpire('rupal_bcr', 1, 3600);
"""

TABLES = {
    "block_content": "id, revision_id, type, uuid, langcode",
    "block_content_field_data": "id, revision_id, type, langcode, status, info, changed, reusable, default_langcode, revision_translation_affected",
    "block_content_revision": "id, revision_id, langcode, revision_created, revision_user, revision_log, revision_default",
    "block_content_field_revision": "id, revision_id, langcode, status, info, changed, default_langcode, revision_translation_affected",
    "block_content__body": "entity_id, revision_id, body_value, body_format",
    "block_content_revision__body": "entity_id, revision_id, body_value, body_format",
    "taxonomy_term_data": "tid, revision_id, vid, uuid",
    "taxonomy_term_field_data": "tid, revision_id, vid, name, weight",
    "taxonomy_term_revision": "tid, revision_id",
    "taxonomy_term_field_revision": "tid, revision_id, name",
    "taxonomy_term__parent": "entity_id, revision_id, parent_target_id",
    "taxonomy_term_revision__parent": "entity_id, revision_id, parent_target_id",
    "taxonomy_index": "nid, tid",
    "path_alias": "id, path, alias",
    "file_usage": "fid, module, type, id, count",
}


def rows():
    out = j.rows()
    for k in ("node", "node_access", "file_managed", "menu_tree", "key_value", "key_value_expire"):
        out.pop(k, None)
    for table, cols in TABLES.items():
        out[table] = j.sql("SELECT %s FROM %s ORDER BY %s" % (cols, table, cols))
    return out


def table(page):
    """The version history table: per row the cell texts and the link targets."""
    m = re.search(r"<table.*?</table>", page, re.S)
    if not m:
        return None
    out = []
    for tr in re.findall(r"<tr\b([^>]*)>(.*?)</tr>", m.group(0), re.S):
        cells = [re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", " ", c))).strip()
                 for c in re.findall(r"<t[dh]\b[^>]*>(.*?)</t[dh]>", tr[1], re.S)]
        hrefs = [html.unescape(h) for h in re.findall(r'href="([^"]*)"', tr[1])]
        current = "revision-current" in tr[0]
        out.append({"cells": cells, "hrefs": hrefs, "current": current})
    return out


@j.as_admin
def run_overview(c):
    st, h, page = c.get("/admin/content/block/1/revisions")
    return {"status": st, "title": j.title(page), "table": table(page)}


def revision_form(rev, op, form_id, button):
    @j.as_admin
    def run(c):
        path = "/admin/content/block/1/revision/%d/%s" % (rev, op)
        st, h, page = c.get(path)
        out = {"page": {"status": st, "title": j.title(page)}}
        st, loc = j.submit(c, path, form_id, {"op": button})
        out["submit"] = j.response_of(c, st, loc)
        st, h, page = c.get("/admin/content/block/1/revisions")
        out["after"] = table(page)
        return out
    return run


@j.as_admin
def run_access(c):
    out = {}
    for path in ("/admin/content/block/1/revision/3/revert", "/admin/content/block/1/revision/3/delete",
                 "/admin/content/block/1/revision/99/revert", "/admin/content/block/9/revisions"):
        out[path] = c.get(path)[0]
    return out


def run_anonymous(base):
    c = j.Client(base)
    return {p: c.get(p)[0] for p in ("/admin/content/block/1/revisions",
                                      "/admin/content/block/1/revision/1/revert")}


def delete_all(entity_type, button):
    @j.as_admin
    def run(c):
        path = "/admin/modules/uninstall/entity/" + entity_type
        st, h, page = c.get(path)
        out = {"page": {"status": st, "title": j.title(page), "items": j.items(page)}}
        st, loc = j.submit(c, path, "system-prepare-modules-entity-uninstall", {"op": button})
        out["submit"] = {"status": st}
        st2, final, page = j.follow(c, loc)
        out["end"] = {"final": final, "status": st2, "messages": j.messages(page)}
        return out
    return run


def run_block_image(base):
    """The placed content block on the front page as anonymous: the `<img>` of the
    `editor_file_reference` filter in a block body."""
    c = j.Client(base)
    st, h, page = c.get("/user/login")
    imgs = re.findall(r"<img\b[^>]*data-entity-uuid[^>]*>", page)
    norm = []
    for tag in imgs:
        attrs = dict(re.findall(r'([a-z-]+)="([^"]*)"', tag))
        norm.append(sorted(attrs.items()))
    return {"status": st, "imgs": norm, "block_title": "Rupal block" in page}


SCENARIOS = {
    "block-image": run_block_image,
    "overview": run_overview,
    "access": run_access,
    "anonymous": run_anonymous,
    "revert": revision_form(1, "revert", "block-content-revision-revert", "Revert"),
    "delete-revision": revision_form(2, "delete", "block-content-revision-delete", "Delete"),
    "delete-all-blocks": delete_all("block_content", "Delete all content blocks"),
    "delete-all-terms": delete_all("taxonomy_term", "Delete all taxonomy terms"),
}


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    names = sys.argv[4:] or list(SCENARIOS)
    os.makedirs(out, exist_ok=True)
    if not os.environ.get("BCR_SKIP_SEED"):
        j.seed(php)
    total = 0
    for name in names:
        result = {}
        for side, base in (("php", php), ("rupal", rupal)):
            j.restore()
            start = rows()["watchdog_max"]
            response = SCENARIOS[name](base)
            r = rows()
            r["watchdog"] = j.new_watchdog(start)
            del r["watchdog_max"]
            result[side] = {"response": response, "rows": r}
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
