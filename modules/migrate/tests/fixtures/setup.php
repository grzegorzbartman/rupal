<?php

/**
 * @file
 * The starting point of the migrate parity proof, run
 * with `drush php:script` on a scratch `standard` site after
 * `drush pm:install migrate rupal_migrate_test rupal_parity`: the node types
 * and fields the test migrations write, and the source table of the
 * `rmt_sql` source plugin.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\NodeType;

foreach (['article' => 'Article', 'page' => 'Basic page'] as $type => $name) {
  NodeType::create(['type' => $type, 'name' => $name])->save();
}
FieldStorageConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'type' => 'text_long',
])->save();
foreach (['article', 'page'] as $bundle) {
  FieldConfig::create([
    'field_name' => 'body',
    'entity_type' => 'node',
    'bundle' => $bundle,
    'label' => 'Body',
  ])->save();
}
FieldStorageConfig::create([
  'field_name' => 'field_tags',
  'entity_type' => 'node',
  'type' => 'entity_reference',
  'cardinality' => -1,
  'settings' => ['target_type' => 'taxonomy_term'],
])->save();
FieldConfig::create([
  'field_name' => 'field_tags',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Tags',
  'settings' => [
    'handler' => 'default:taxonomy_term',
    'handler_settings' => ['target_bundles' => ['tags' => 'tags']],
  ],
])->save();
FieldStorageConfig::create([
  'field_name' => 'field_attachment',
  'entity_type' => 'node',
  'type' => 'file',
  'cardinality' => -1,
])->save();
FieldConfig::create([
  'field_name' => 'field_attachment',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Attachment',
  'settings' => ['file_extensions' => 'txt', 'file_directory' => 'rmt'],
])->save();

$database = \Drupal::database();
$database->schema()->createTable('rmt_source', [
  'description' => 'Source rows of the rmt_sql migrate source plugin.',
  'fields' => [
    'id' => ['type' => 'int', 'unsigned' => TRUE, 'not null' => TRUE],
    'kind' => ['type' => 'varchar', 'length' => 32, 'not null' => TRUE, 'default' => ''],
    'title' => ['type' => 'varchar', 'length' => 255, 'not null' => TRUE, 'default' => ''],
    'body' => ['type' => 'text', 'not null' => FALSE],
    'changed' => ['type' => 'int', 'not null' => TRUE, 'default' => 0],
  ],
  'primary key' => ['id'],
]);
$rows = [
  [1, 'page', 'Hello', 'Body one', 1700000100],
  [2, 'page', 'Second page', 'Body two', 1700000200],
  [3, 'page', 'Third page', NULL, 1700000300],
  [5, 'tracked', 'Tracked one', 'T1', 1700000500],
  [6, 'tracked', 'Tracked two', 'T2', 1700000600],
];
foreach ($rows as [$id, $kind, $title, $body, $changed]) {
  $database->insert('rmt_source')
    ->fields(['id' => $id, 'kind' => $kind, 'title' => $title, 'body' => $body, 'changed' => $changed])
    ->execute();
}
echo "setup done\n";
