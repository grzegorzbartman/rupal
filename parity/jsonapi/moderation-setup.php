<?php

/**
 * @file
 * JSON:API and REST writes of a moderated bundle.
 *
 * Run once on a scratch site restored from the dump made after
 * rest-setup.php (never on rupal-ref), after
 *   ddev drush --uri=http://<scratch> en -y content_moderation
 * then:
 *   ddev drush --uri=http://<scratch> php:script moderation-setup.php
 * and dump the database (`parity/jsonapi/writes.sh dump`).
 *
 * Adds the node type `moderated` (body field, new revisions) moderated by
 * the `editorial` workflow, the role `moderator` (create/edit/delete
 * moderated content, the transitions create_new_draft and publish, not
 * archive) with the user `moderator` (password `moderator`), and one
 * published moderated node with a fixed UUID. The REST resource of nodes
 * (rest-setup.php) and JSON:API writes (write-setup.php) are already on.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;
use Drupal\workflows\Entity\Workflow;

\Drupal::service('account_switcher')->switchTo(User::load(1));

NodeType::create([
  'type' => 'moderated',
  'name' => 'Moderated',
  'uuid' => '0a000000-0000-4000-8000-000000000003',
  'new_revision' => TRUE,
])->save();
FieldConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'bundle' => 'moderated',
  'label' => 'Body',
])->save();

$workflow = Workflow::load('editorial');
$workflow->getTypePlugin()->addEntityTypeAndBundle('node', 'moderated');
$workflow->save();

Role::create(['id' => 'moderator', 'label' => 'Moderator', 'uuid' => '0c000000-0000-4000-8000-000000000003'])
  ->grantPermission('access content')
  ->grantPermission('create moderated content')
  ->grantPermission('edit any moderated content')
  ->grantPermission('delete any moderated content')
  ->grantPermission('view any unpublished content')
  ->grantPermission('use editorial transition create_new_draft')
  ->grantPermission('use editorial transition publish')
  ->save();

User::create([
  'uuid' => '0d000000-0000-4000-8000-000000000005',
  'name' => 'moderator',
  'mail' => 'moderator@example.com',
  'pass' => 'moderator',
  'status' => 1,
  'roles' => ['moderator'],
  'created' => 1767000200,
])->save();

$node = Node::create([
  'uuid' => '01000000-0000-4000-8000-000000000101',
  'type' => 'moderated',
  'title' => 'Moderated published',
  'uid' => 1,
  'created' => 1767400000,
  'body' => ['value' => '<p>Moderated</p>', 'format' => 'basic_html'],
  'moderation_state' => 'published',
]);
$node->save();
echo "ok\n";
