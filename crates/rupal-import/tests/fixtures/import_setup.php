<?php

/**
 * @file
 * Content for an import test site: run on a scratch
 * site only (never on rupal-ref), after
 * `drush site:install standard --sites-subdir=<site>`:
 *   drush --uri=http://<site> php:script import_setup.php
 *
 * Drupal 12 standard makes no node types: creates the
 * article type (body, tags, image), a vocabulary term, two published
 * articles with a managed image and one unpublished, an editor user, then
 * one temp store item of each kind (array data in private and shared
 * stores; a Views UI and a Field UI edit session with PHP objects) and a
 * private file when `file_private_path` is set. Not idempotent.
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Term;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
FieldStorageConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'type' => 'text_long'])->save();
FieldConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Body'])->save();
FieldStorageConfig::create([
  'field_name' => 'field_tags',
  'entity_type' => 'node',
  'type' => 'entity_reference',
  'cardinality' => -1,
  'settings' => ['target_type' => 'taxonomy_term'],
])->save();
FieldConfig::create(['field_name' => 'field_tags', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Tags'])->save();
FieldStorageConfig::create(['field_name' => 'field_image', 'entity_type' => 'node', 'type' => 'image'])->save();
FieldConfig::create(['field_name' => 'field_image', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Image'])->save();
EntityViewDisplay::create(['targetEntityType' => 'node', 'bundle' => 'article', 'mode' => 'default', 'status' => TRUE])
  ->setComponent('body', ['type' => 'text_default', 'label' => 'hidden', 'settings' => [], 'weight' => 0, 'region' => 'content'])
  ->setComponent('field_tags', ['type' => 'entity_reference_label', 'label' => 'above', 'settings' => ['link' => TRUE], 'weight' => 10, 'region' => 'content'])
  ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
  ->save();

$term = Term::create(['vid' => 'tags', 'name' => 'Import']);
$term->save();
$editor = User::create(['name' => 'editor', 'mail' => 'editor@example.com', 'pass' => 'editor', 'status' => 1]);
$editor->save();

$fs = \Drupal::service('file_system');
$dir = 'public://2026-12';
$fs->prepareDirectory($dir, \Drupal\Core\File\FileSystemInterface::CREATE_DIRECTORY);
// A 1x1 PNG.
file_put_contents("$dir/pixel.png", base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='));
$image = File::create(['uri' => "$dir/pixel.png", 'uid' => 1, 'status' => 1]);
$image->save();

foreach ([['First article', 1], ['Second article', 1], ['Draft', 0]] as $i => [$title, $status]) {
  Node::create([
    'type' => 'article',
    'title' => $title,
    'uid' => $i === 1 ? $editor->id() : 1,
    'status' => $status,
    'body' => ['value' => "<p>Body of <em>$title</em>.</p>", 'format' => 'basic_html'],
    'field_tags' => [['target_id' => $term->id()]],
    'field_image' => $i === 0 ? [['target_id' => $image->id(), 'alt' => 'Pixel']] : [],
  ])->save();
}

if (\Drupal::service('settings')->get('file_private_path')) {
  $private = 'private://imp';
  $fs->prepareDirectory($private, \Drupal\Core\File\FileSystemInterface::CREATE_DIRECTORY);
  file_put_contents("$private/secret.txt", "secret\n");
  File::create(['uri' => "$private/secret.txt", 'uid' => 1, 'status' => 1])->save();
}

// Temp store items.
\Drupal::service('tempstore.private')->get('imp_test')->set('arrays', ['a' => 1, 'list' => [1, 2], 'label' => 'Été']);
\Drupal::service('tempstore.shared')->get('imp_test', 1)->set('scalars', 'text');
$view = \Drupal::entityTypeManager()->getStorage('view')->load('content');
\Drupal::service('tempstore.shared')->get('views')->set('content', new \Drupal\views_ui\ViewUI($view));
$storage = FieldStorageConfig::load('node.field_tags');
\Drupal::service('tempstore.private')->get('field_ui')->set('node.article.field_tags', ['field_storage' => $storage]);
// Queue items: array data converts to JSON, an object stays PHP and is listed.
\Drupal::queue('imp_test')->createItem(['nid' => 1, 'op' => 'index', 'label' => 'Été']);
\Drupal::queue('imp_test')->createItem((object) ['nid' => 2]);
echo "import test content created\n";
