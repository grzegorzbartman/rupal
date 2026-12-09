<?php

/**
 * @file
 * Scratch-site content of the revision and user cancel journeys: the `article` and `page` types and the `tags`
 * vocabulary (the Drupal 12 standard profile has none), users, nodes and a
 * term with several revisions. Run once on a fresh scratch site (scratch.sh).
 */

use Drupal\comment\Entity\Comment;
use Drupal\field\Entity\FieldConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Term;
use Drupal\taxonomy\Entity\Vocabulary;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

foreach (['article' => 'Article', 'page' => 'Basic page'] as $type => $name) {
  if (!NodeType::load($type)) {
    NodeType::create(['type' => $type, 'name' => $name, 'new_revision' => TRUE])->save();
  }
}
if (!Vocabulary::load('tags')) {
  Vocabulary::create(['vid' => 'tags', 'name' => 'Tags'])->save();
}
// The comment field of articles (scratch.sh applied the comment_base
// recipe: the comment module and the `node.comment` storage), as
// parity/journeys/comment/setup.php: open, threaded.
if (!FieldConfig::loadByName('node', 'article', 'comment')) {
  FieldConfig::create([
    'field_name' => 'comment',
    'entity_type' => 'node',
    'bundle' => 'article',
    'label' => 'Comments',
    'default_value' => [[
      'status' => 2,
      'cid' => 0,
      'last_comment_timestamp' => 0,
      'last_comment_name' => NULL,
      'last_comment_uid' => 0,
      'comment_count' => 0,
    ]],
    'settings' => [
      'default_mode' => 1,
      'per_page' => 50,
      'anonymous' => 1,
      'form_location' => TRUE,
      'preview' => 1,
    ],
  ])->save();
}

// The editor may edit articles (revert access needs `update`); every
// account may cancel itself (`cancel account`).
Role::load('content_editor')->grantPermission('edit any article content')->save();
Role::load('authenticated')->grantPermission('cancel account')->save();

// user.settings: the canceled notification is on (its checkbox shows).
\Drupal::configFactory()->getEditable('user.settings')->set('notify.status_canceled', TRUE)->save();
// Mails go to the test collector (state system.test_mail_collector).
\Drupal::configFactory()->getEditable('system.mail')->set('interface.default', 'test_mail_collector')->save();

$users = [];
foreach (['editor', 'cblock', 'cunpub', 'creassign', 'cdelete', 'cself', 'cmail', 'cmulti1', 'cmulti2', 'creassign2', 'ccunpub', 'ccreassign', 'ccdelete', 'cbulk', 'cbulkr', 'ccblock'] as $name) {
  $account = User::create([
    'name' => $name,
    'mail' => "$name@example.com",
    'pass' => "$name-pass",
    'status' => 1,
    'roles' => $name === 'editor' ? ['content_editor'] : [],
  ]);
  $account->save();
  $users[$name] = $account->id();
}

$node = function (string $type, string $title, int $uid, array $revisions = []) {
  $n = Node::create([
    'type' => $type,
    'title' => $title,
    'uid' => $uid,
    'revision_uid' => $uid,
    'revision_log' => "$title: first",
  ]);
  $n->save();
  foreach ($revisions as $i => [$rev_uid, $log]) {
    $n->setNewRevision(TRUE);
    $n->setTitle("$title v" . ($i + 2));
    $n->setRevisionUserId($rev_uid);
    $n->setRevisionLogMessage($log);
    $n->save();
  }
  return $n->id();
};

// Node 1: three revisions (editor and creassign wrote the later ones).
$node('article', 'Rev article', 1, [
  [$users['editor'], 'second <em>by editor</em>'],
  [$users['creassign'], 'third'],
]);
// Node 2: a page with two revisions.
$node('page', 'Rev page', 1, [[1, 'page second']]);
// Content of the users that the journey cancels.
$node('article', 'Block owned', $users['cblock']);
$node('article', 'Unpub owned 1', $users['cunpub']);
$node('article', 'Unpub owned 2', $users['cunpub'], [[$users['cunpub'], 'unpub second']]);
$node('article', 'Reassign owned', $users['creassign'], [[$users['creassign'], 'reassign second']]);
$node('article', 'Delete owned', $users['cdelete'], [[$users['cdelete'], 'delete second']]);
// Reassign of a node with one revision (PHP 12.0.0-rc1 fails with an
// EntityStorageException on older revisions that were default).
$node('page', 'Reassign single', $users['creassign2']);

// Term 1: three revisions.
$term = Term::create(['vid' => 'tags', 'name' => 'Rev term', 'revision_log_message' => 'term first']);
$term->save();
foreach (['term second', 'term third'] as $i => $log) {
  $term->setNewRevision(TRUE);
  $term->setName('Rev term v' . ($i + 2));
  $term->setRevisionUserId(1);
  $term->setRevisionLogMessage($log);
  $term->save();
}

// More than ten nodes (NodeBulkUpdate's batch set): 12 articles of cbulk (block and unpublish), 12 pages of
// cbulkr (reassign, one revision each), 12 admin articles for the content
// admin bulk form (no batch: the actions save each node).
for ($i = 1; $i <= 12; $i++) {
  $node('article', "Bulk unpublish $i", $users['cbulk']);
  $node('page', "Bulk reassign $i", $users['cbulkr']);
  $node('article', "Bulk form $i", 1);
}

// Comments: two of each commenting
// account on an admin article, an admin reply to ccdelete's first one.
$host = $node('article', 'Comment host', 1);
$comment = function (string $name, int $uid, int $created, ?int $pid = NULL) use ($host) {
  $values = [
    'comment_type' => 'comment',
    'entity_type' => 'node',
    'entity_id' => $host,
    'field_name' => 'comment',
    'uid' => $uid,
    'subject' => $name,
    'comment_body' => ['value' => "$name body", 'format' => 'plain_text'],
    'status' => 1,
    'created' => $created,
    'changed' => $created,
  ];
  if ($pid) {
    $values['pid'] = $pid;
  }
  $c = Comment::create($values);
  $c->save();
  return $c->id();
};
$t = 1767225000;
$comment('unpub one', $users['ccunpub'], $t + 1);
$comment('unpub two', $users['ccunpub'], $t + 2);
$comment('reassign one', $users['ccreassign'], $t + 3);
$comment('reassign two', $users['ccreassign'], $t + 4);
$first = $comment('delete one', $users['ccdelete'], $t + 5);
$comment('delete two', $users['ccdelete'], $t + 6);
$comment('admin reply', 1, $t + 7, (int) $first);
$comment('block one', $users['ccblock'], $t + 8);
$comment('block two', $users['ccblock'], $t + 9);
print json_encode($users) . "\n";
