<?php

/**
 * @file
 * Prepares a fresh scratch site (standard profile) for the save parity test:
 * content type "article" with body (text_long), field_tags (unlimited
 * references to "tags" terms) and field_image (image), and one permanent
 * file entity `public://rupal-parity.png`. Idempotent.
 *
 * Usage: php setup.php sites/rupal-scratch-<driver>
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Vocabulary;

require __DIR__ . '/boot.inc.php';
rupal_boot($argv[1]);

if (!NodeType::load('article')) {
  NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
}
if (!Vocabulary::load('tags')) {
  Vocabulary::create(['vid' => 'tags', 'name' => 'Tags'])->save();
}
$fields = [
  'body' => ['type' => 'text_long', 'cardinality' => 1, 'settings' => []],
  'field_tags' => ['type' => 'entity_reference', 'cardinality' => -1, 'settings' => ['target_type' => 'taxonomy_term']],
  'field_image' => ['type' => 'image', 'cardinality' => 1, 'settings' => []],
];
foreach ($fields as $name => $def) {
  if (!FieldStorageConfig::loadByName('node', $name)) {
    FieldStorageConfig::create([
      'field_name' => $name,
      'entity_type' => 'node',
      'type' => $def['type'],
      'cardinality' => $def['cardinality'],
      'settings' => $def['settings'],
    ])->save();
  }
  if (!FieldConfig::loadByName('node', 'article', $name)) {
    $settings = $name === 'field_tags'
      ? ['handler' => 'default:taxonomy_term', 'handler_settings' => ['target_bundles' => ['tags' => 'tags']]]
      : [];
    FieldConfig::create([
      'field_name' => $name,
      'entity_type' => 'node',
      'bundle' => 'article',
      'label' => $name,
      'settings' => $settings,
    ])->save();
  }
}
$files = \Drupal::entityTypeManager()->getStorage('file')->loadByProperties(['uri' => 'public://rupal-parity.png']);
if (!$files) {
  File::create([
    'uri' => 'public://rupal-parity.png',
    'filename' => 'rupal-parity.png',
    'filemime' => 'image/png',
    'filesize' => 68,
    'status' => 1,
    'uid' => 1,
  ])->save();
}
\Drupal::service('cache_tags.invalidator')->invalidateTags(['entity_field_info']);
echo json_encode(['ok' => TRUE, 'driver' => \Drupal::database()->driver()]), "\n";
