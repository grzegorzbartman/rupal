<?php

/**
 * @file
 * Comments of the default views scratch site: after
 * setup.php, `drush pm:install comment`, `drush recipe
 * core/recipes/comment_base` and parity/journeys/comment/setup.php (the
 * `comment` field on articles). Adds 13 comments with fixed times (published
 * and unpublished, on published and unpublished articles, an anonymous
 * author with a name, a subject with markup) and places the
 * `comments_recent` views block (`views_block:comments_recent-block_1`) in
 * the `content` region of `default_admin`, the default theme of `standard`;
 * a `tags` vocabulary with one term (the `taxonomy_term` feed of an admin,
 * a dynamic page cache HIT on the second request). Idempotent. Run with
 * Drush on the scratch site only: see scratch.sh.
 */

use Drupal\block\Entity\Block;
use Drupal\comment\Entity\Comment;
use Drupal\taxonomy\Entity\Term;
use Drupal\taxonomy\Entity\Vocabulary;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

if (!Block::load('default_admin_views_block__comments_recent_block_1')) {
  Block::create([
    'id' => 'default_admin_views_block__comments_recent_block_1',
    'theme' => 'default_admin',
    'region' => 'content',
    'weight' => 20,
    'plugin' => 'views_block:comments_recent-block_1',
    'settings' => [
      'id' => 'views_block:comments_recent-block_1',
      'label' => '',
      'label_display' => 'visible',
      'provider' => 'views',
      'views_label' => '',
      'items_per_page' => 'none',
    ],
    'visibility' => [],
  ])->save();
}

if (!Vocabulary::load('tags')) {
  Vocabulary::create(['vid' => 'tags', 'name' => 'Tags'])->save();
}
if (!Term::load(1)) {
  Term::create(['vid' => 'tags', 'name' => 'Rust', 'changed' => 1796100000])->save();
}

if (Comment::load(1)) {
  echo "comments exist\n";
  return;
}

$t0 = 1796100000;
// [nid, subject, uid, name, status, created offset]
$comments = [
  [1, 'First comment', 1, NULL, 1, 60000],
  [1, 'Second <em>comment</em> & more', 1, NULL, 1, 61000],
  [3, 'On article 3', 1, NULL, 1, 62000],
  [2, 'On the draft article 2', 1, NULL, 1, 63000],
  [5, 'Unapproved comment', 0, 'Visitor', 0, 64000],
  [5, 'Anonymous comment', 0, 'Visitor two', 1, 65000],
  [7, 'Café comment', 1, NULL, 1, 66000],
  [8, 'Comment on 8', 1, NULL, 1, 67000],
  [8, 'Another on 8', 1, NULL, 1, 67000],
  [10, 'Comment on 10', 1, NULL, 1, 68000],
  [11, 'Comment on 11', 1, NULL, 1, 69000],
  [12, 'Comment on 12', 1, NULL, 1, 70000],
  [12, 'Old comment on 12', 1, NULL, 1, 1000],
];
foreach ($comments as [$nid, $subject, $uid, $name, $status, $offset]) {
  $values = [
    'entity_type' => 'node',
    'entity_id' => $nid,
    'field_name' => 'comment',
    'comment_type' => 'comment',
    'subject' => $subject,
    'comment_body' => ['value' => "Body of $subject", 'format' => 'basic_html'],
    'uid' => $uid,
    'status' => $status,
    'created' => $t0 + $offset,
    'changed' => $t0 + $offset + 30,
  ];
  if ($name !== NULL) {
    $values['name'] = $name;
  }
  Comment::create($values)->save();
}
echo "comments, comments_recent block\n";
