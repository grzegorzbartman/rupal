<?php

/**
 * @file
 * The API DELETE of users who have comments (docs/guides/modules/rest.md).
 *
 * Run once on a scratch site restored from the dump made after setup.php,
 * write-setup.php and rest-setup.php (never on rupal-ref), after
 *   ddev drush --uri=http://<site> en -y comment
 * then:
 *   ddev drush --uri=http://<site> php:script comment-delete-setup.php
 * and dump the database (`parity/jsonapi/writes.sh dump`). Adds:
 * - the comment type `comment` and the default `comment` field on article;
 * - the users ivan, judy, kim, leo (uuids 06...01-04, password = name), each
 *   with one comment on "First article" (nid 1); a reply of admin to judy's
 *   comment and one of kim to ivan's (threads);
 * - `rest.resource.entity.user` (GET, DELETE; json; basic_auth, cookie).
 */

use Drupal\comment\Entity\Comment;
use Drupal\comment\Entity\CommentType;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\rest\Entity\RestResourceConfig;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

CommentType::create([
  'id' => 'comment',
  'label' => 'Default comments',
  'uuid' => '0d000000-0000-4000-8000-000000000001',
  'target_entity_type_id' => 'node',
  'description' => 'Allows commenting on content',
])->save();
\Drupal::service('comment.manager')->addBodyField('comment');
FieldStorageConfig::create([
  'field_name' => 'comment',
  'entity_type' => 'node',
  'type' => 'comment',
  'settings' => ['comment_type' => 'comment'],
])->save();
FieldConfig::create([
  'field_name' => 'comment',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Comments',
  'default_value' => [['status' => 2, 'cid' => 0, 'last_comment_timestamp' => 0, 'last_comment_name' => '', 'last_comment_uid' => 0, 'comment_count' => 0]],
])->save();

$uids = [];
foreach (['ivan', 'judy', 'kim', 'leo'] as $i => $name) {
  $user = User::create([
    'uuid' => sprintf('06000000-0000-4000-8000-%012d', $i + 1),
    'name' => $name,
    'mail' => "$name@example.com",
    'pass' => $name,
    'status' => 1,
    'created' => 1767000300 + $i,
  ]);
  $user->save();
  $uids[$name] = $user->id();
}

$cids = [];
$comment = function ($name, $uid, $pid, $n) use (&$cids) {
  $c = Comment::create([
    'uuid' => sprintf('07000000-0000-4000-8000-%012d', $n),
    'entity_type' => 'node',
    'entity_id' => 1,
    'field_name' => 'comment',
    'comment_type' => 'comment',
    'pid' => $pid,
    'uid' => $uid,
    'name' => $name,
    'mail' => "$name@example.com",
    'hostname' => '127.0.0.1',
    'subject' => "Comment $n by $name",
    'comment_body' => ['value' => "<p>Comment $n by $name.</p>", 'format' => 'basic_html'],
    'status' => 1,
    'created' => 1767130000 + $n,
    'changed' => 1767130000 + $n,
  ]);
  $c->save();
  $cids[$n] = $c->id();
};
$n = 0;
foreach ($uids as $name => $uid) {
  $comment($name, $uid, NULL, ++$n);
}
// Replies: admin to judy's comment, kim to ivan's.
$comment('admin', 1, $cids[2], ++$n);
$comment('kim', $uids['kim'], $cids[1], ++$n);

// Comments open on "First article" (parity/journeys/user/destination.py
// replies to it).
$node = Node::load(1);
$node->set('comment', ['status' => 2]);
$node->save();

if (!RestResourceConfig::load('entity.user')) {
  RestResourceConfig::create([
    'id' => 'entity.user',
    'plugin_id' => 'entity:user',
    'granularity' => RestResourceConfig::RESOURCE_GRANULARITY,
    'configuration' => [
      'methods' => ['GET', 'DELETE'],
      'formats' => ['json'],
      'authentication' => ['basic_auth', 'cookie'],
    ],
  ])->save();
}
echo "ok\n";
