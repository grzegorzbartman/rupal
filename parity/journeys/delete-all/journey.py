""""Delete all" of the uninstall page (`/admin/modules/uninstall/entity/{entity_type_id}`) for the content entity types comment, media, custom menu link,
URL alias and user, and the config entity types action, date format and role: PHP and Rupal from
the same start state, the responses (the confirm page: status, title, the labels list; the
submit; the batch end: final URL, status, messages) and the rows after each scenario compared.

python3 -I journey.py <php base url> <rupal base url> <out dir> [scenario ...]

    S501_SITE=dall-scratch parity/journeys/standard-501/scratch.sh up
    # then rupal serve (the drupal-themes build) on dall_scratch with Host dall-scratch and the
    # hash_salt of sites/dall-scratch/settings.php (a new one at each `up`)
    S501_SITE=dall-scratch parity/journeys/standard-501/scratch.sh down
    docker exec ddev-rupal-ref-db rm -f /tmp/rupal_dall_s0.sql

The scratch site is `standard` (`Host: dall-scratch`) with the media module installed by
`seed` (its optional media types come with it); the helpers (dump and restore before each side,
`drush cr`, messages, batch follow) are those of `standard-501/journey.py`. `seed` adds an article
of user 2 with three comments (one a reply), two document media items, two custom menu links,
two URL aliases and two users.

Compared rows: `config` (data, new UUIDs masked), the table list, `key_value` and `menu_tree` of
the standard-501 helpers, the tables of the deleted entity types, `file_usage`,
`comment_entity_statistics`, `users_data`, `user__roles`, and the new `watchdog` rows of `system`,
`user`, `media`, `comment`, `menu_link_content` and `path` (without hostname, location, referer and
timestamp). Not compared: caches, sessions, the batch tables.
"""
import json
import os
import sys

os.environ.setdefault("JOURNEY_HOST", "dall-scratch")
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "standard-501"))
import journey as j  # noqa: E402

j.DUMP = "/tmp/rupal_dall_s0.sql"
j.LOG_TYPES = ("system", "user", "media", "comment", "menu_link_content", "path")
j.SEED_PHP = r"""
use Drupal\comment\Entity\Comment;
use Drupal\media\Entity\Media;
use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\node\Entity\Node;
use Drupal\path_alias\Entity\PathAlias;
use Drupal\user\Entity\User;
$u2 = User::create(['name' => 'rupal_two', 'mail' => 'two@example.com', 'status' => 1, 'roles' => ['content_editor']]);
$u2->save();
$u3 = User::create(['name' => 'rupal_three', 'mail' => 'three@example.com', 'status' => 1]);
$u3->save();
\Drupal::service('user.data')->set('rupal', $u3->id(), 'k', 'v');
$n = Node::create(['type' => 'article', 'title' => 'Rupal host', 'uid' => $u2->id()]);
$n->save();
$c1 = Comment::create(['entity_type' => 'node', 'entity_id' => $n->id(), 'field_name' => 'comment', 'comment_type' => 'comment', 'subject' => 'Rupal first', 'uid' => 1, 'status' => 1, 'comment_body' => ['value' => 'one', 'format' => 'basic_html']]);
$c1->save();
Comment::create(['entity_type' => 'node', 'entity_id' => $n->id(), 'field_name' => 'comment', 'comment_type' => 'comment', 'subject' => 'Rupal reply', 'pid' => $c1->id(), 'uid' => $u3->id(), 'status' => 1, 'comment_body' => ['value' => 'two', 'format' => 'basic_html']])->save();
Comment::create(['entity_type' => 'node', 'entity_id' => $n->id(), 'field_name' => 'comment', 'comment_type' => 'comment', 'subject' => 'Rupal second', 'uid' => $u3->id(), 'status' => 1, 'comment_body' => ['value' => 'three', 'format' => 'basic_html']])->save();
foreach ([1, 2] as $i) {
  file_put_contents("public://rupal-dall-$i.txt", "Rupal $i");
  $f = \Drupal\file\Entity\File::create(['uri' => "public://rupal-dall-$i.txt", 'filename' => "rupal-dall-$i.txt", 'uid' => 1, 'status' => 1]);
  $f->save();
  Media::create(['bundle' => 'document', 'name' => "Rupal media $i", 'uid' => 1, 'field_media_document' => ['target_id' => $f->id()]])->save();
}
MenuLinkContent::create(['title' => 'Rupal link one', 'link' => ['uri' => 'internal:/node/' . $n->id()], 'menu_name' => 'main', 'weight' => 3])->save();
MenuLinkContent::create(['title' => 'Rupal link two', 'link' => ['uri' => 'internal:/user'], 'menu_name' => 'footer'])->save();
PathAlias::create(['path' => '/node/' . $n->id(), 'alias' => '/rupal-host'])->save();
PathAlias::create(['path' => '/user/' . $u3->id(), 'alias' => '/rupal-three'])->save();
// The helpers of standard-501 read `key_value_expire` (made on first use).
\Drupal::keyValueExpirable('rupal_dall')->setWithExpire('rupal_dall', 1, 3600);
"""

TABLES = {
    "comment_field_data": "cid, pid, entity_id, subject, uid, thread",
    "comment": "cid, comment_type, uuid",
    "comment__comment_body": "entity_id, comment_body_value",
    "comment_entity_statistics": "entity_id, field_name, cid, last_comment_name, last_comment_uid, comment_count",
    "media": "mid, vid, bundle, uuid",
    "media_field_data": "mid, vid, name, uid, thumbnail__target_id",
    "media_field_revision": "mid, vid, name",
    "media__field_media_document": "entity_id, field_media_document_target_id",
    "menu_link_content": "id, uuid",
    "menu_link_content_data": "id, title, menu_name, link__uri",
    "path_alias": "id, path, alias",
    "path_alias_revision": "id, revision_id, path, alias",
    "users": "uid, uuid",
    "users_field_data": "uid, name, mail, status",
    "user__roles": "entity_id, roles_target_id",
    "users_data": "uid, module, name, value",
    "node_field_data": "nid, uid, title",
    "file_usage": "fid, module, type, id, count",
}


def rows():
    out = j.rows()
    for k in ("node_access", "key_value_expire"):
        out.pop(k, None)
    for table, cols in TABLES.items():
        out[table] = j.sql("SELECT %s FROM %s ORDER BY %s" % (cols, table, cols))
    return out


def prepare():
    """media and comment, an `article` type (Drupal 12's `standard` has none) with the
    comment field of `parity/journeys/comment/setup.php`."""
    j.drush("pm:install media comment -y")
    j.drush("recipe core/recipes/comment_base")
    j.drush("php:eval '\\Drupal\\node\\Entity\\NodeType::load(\"article\") ?: "
            "\\Drupal\\node\\Entity\\NodeType::create([\"type\" => \"article\", \"name\" => \"Article\"])->save();'")
    path = "/home/dev/rupal-ref/dall_cmt.php"
    with open(os.path.join(HERE, "..", "comment", "setup.php")) as src, open(path, "w") as f:
        f.write(src.read())
    os.chmod(path, 0o644)
    try:
        j.drush("php:script /var/www/html/dall_cmt.php")
    finally:
        os.remove(path)
    # The recipe leaves an active config checkpoint: PHP's `CheckpointStorage` then records every
    # later config save and delete in `config.checkpoint.<id>`, Rupal only during a recipe run.
    # No active checkpoint in the start state.
    j.drush("php:eval '\\Drupal::service(\"config.checkpoints\")->deleteAll();'")


def as_admin_no_logout(fn):
    """"Delete all users" deletes user 1: the session's account is gone, there is no logout
    form (the restore of the dump before each side drops the session)."""
    def run(base):
        c = j.Client(base)
        c.login()
        return fn(c)
    return run


def delete_all(entity_type, button):
    wrap = as_admin_no_logout if entity_type == "user" else j.as_admin

    @wrap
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


SCENARIOS = {
    "comments": delete_all("comment", "Delete all comments"),
    "media": delete_all("media", "Delete all media items"),
    "menu-links": delete_all("menu_link_content", "Delete all custom menu links"),
    "aliases": delete_all("path_alias", "Delete all URL aliases"),
    "users": delete_all("user", "Delete all users"),
    "actions": delete_all("action", "Delete all actions"),
    "date-formats": delete_all("date_format", "Delete all date format entities"),
    "roles": delete_all("user_role", "Delete all roles"),
}


def main():
    php, rupal, out = sys.argv[1], sys.argv[2], sys.argv[3]
    names = sys.argv[4:] or list(SCENARIOS)
    os.makedirs(out, exist_ok=True)
    if not os.environ.get("DALL_SKIP_SEED"):
        prepare()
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
