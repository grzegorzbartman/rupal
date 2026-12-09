<?php

/**
 * @file
 * Content for a minimal-profile import test site: run on a scratch site only (never on rupal-ref),
 * after `drush site:install minimal --sites-subdir=<site>`:
 *   drush --uri=http://<site> php:script import_setup_minimal.php
 *
 * The minimal profile has no content type, no taxonomy and no file module:
 * creates the page type with a body field and a default view display, a
 * published and an unpublished page, an editor user, a private temp store
 * item with array data, a queue item with array data (converted to JSON)
 * and one with an object (kept in PHP format, listed in the report).
 * Not idempotent.
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

NodeType::create(['type' => 'page', 'name' => 'Basic page'])->save();
FieldStorageConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'type' => 'text_long'])->save();
FieldConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'bundle' => 'page', 'label' => 'Body'])->save();
EntityViewDisplay::create(['targetEntityType' => 'node', 'bundle' => 'page', 'mode' => 'default', 'status' => TRUE])
  ->setComponent('body', ['type' => 'text_default', 'label' => 'hidden', 'settings' => [], 'weight' => 0, 'region' => 'content'])
  ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
  ->save();

$editor = User::create(['name' => 'editor', 'mail' => 'editor@example.com', 'pass' => 'editor', 'status' => 1]);
$editor->save();

foreach ([['About the import', 1], ['Unpublished page', 0]] as $i => [$title, $status]) {
  Node::create([
    'type' => 'page',
    'title' => $title,
    'uid' => $i === 0 ? $editor->id() : 1,
    'status' => $status,
    'body' => ['value' => "<p>Body of <em>$title</em>, café.</p>", 'format' => 'plain_text'],
  ])->save();
}

// Runtime values of the import rules.
\Drupal::service('tempstore.private')->get('imp_test')->set('arrays', ['a' => 1, 'list' => [1, 2], 'label' => 'Été']);
\Drupal::queue('imp_test')->createItem(['nid' => 1, 'op' => 'index', 'label' => 'Été']);
\Drupal::queue('imp_test')->createItem((object) ['nid' => 2]);
echo "import test content created\n";
