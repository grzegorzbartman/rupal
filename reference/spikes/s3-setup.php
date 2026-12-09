<?php

/**
 * @file
 * Spike S3 setup: content type "article" with 3 configurable fields and one node.
 *
 * Fields: body (text_long), field_tags (entity_reference to taxonomy
 * terms, unlimited), field_image (image). Idempotent: run it again to reuse.
 * Prints JSON: the PHP node IDs, then golden cases for DefaultTableMapping.
 */

use Drupal\Core\Field\BaseFieldDefinition;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Term;
use Drupal\taxonomy\Entity\Vocabulary;

require __DIR__ . '/bootstrap.inc.php';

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

$term_storage = \Drupal::entityTypeManager()->getStorage('taxonomy_term');
$terms = $term_storage->loadByProperties(['vid' => 'tags']);
if (count($terms) < 3) {
  foreach (['Rust', 'PHP', 'Drupal'] as $name) {
    Term::create(['vid' => 'tags', 'name' => $name])->save();
  }
  $terms = $term_storage->loadByProperties(['vid' => 'tags']);
}
$tids = array_map('intval', array_keys($terms));

$files = \Drupal::entityTypeManager()->getStorage('file')->loadByProperties(['filename' => 's3-spike.png']);
if (!$files) {
  // 1x1 transparent PNG.
  $png = base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==');
  $dir = 'public://s3';
  \Drupal::service('file_system')->prepareDirectory($dir, 1);
  $uri = \Drupal::service('file_system')->saveData($png, 'public://s3/s3-spike.png', \Drupal\Core\File\FileExists::Replace);
  $file = File::create(['uri' => $uri, 'filename' => 's3-spike.png', 'status' => 1, 'uid' => 1]);
  $file->save();
}
else {
  $file = reset($files);
}

$nodes = \Drupal::entityTypeManager()->getStorage('node')->loadByProperties(['title' => 'S3 PHP node']);
if (!$nodes) {
  $node = Node::create([
    'type' => 'article',
    'title' => 'S3 PHP node',
    'uid' => 1,
    'status' => 1,
    'body' => ['value' => '<p>Hello from PHP</p>', 'format' => 'basic_html'],
    'field_tags' => [['target_id' => $tids[0]], ['target_id' => $tids[1]]],
    'field_image' => ['target_id' => $file->id(), 'alt' => 'Pixel', 'title' => 'One pixel', 'width' => 1, 'height' => 1],
  ]);
  $node->save();
  // A second revision, so that node_revision has 2 rows for this node.
  $node->setNewRevision(TRUE);
  $node->setRevisionLogMessage('Second revision');
  $node->body->value = '<p>Hello from PHP, revision 2</p>';
  $node->save();
}
else {
  $node = reset($nodes);
}

echo json_encode([
  'nid' => (int) $node->id(),
  'vid' => (int) $node->getRevisionId(),
  'tids' => $tids,
  'fid' => (int) $file->id(),
]), "\n";

// Golden cases for DefaultTableMapping table names (long names are hashed).
$mapping = \Drupal::entityTypeManager()->getStorage('node')->getTableMapping();
$cases = [];
$fake = [
  ['node', 'field_tags'],
  ['a_long_entity_type_id_for_tests', 'field_with_a_long_name'],
  ['a_very_long_entity_type_id_32chr', 'field_x'],
  ['taxonomy_term', 'field_something_long_enough_x'],
];
foreach ($fake as [$et, $fn]) {
  $def = BaseFieldDefinition::create('string')->setName($fn)->setTargetEntityTypeId($et);
  $cases[] = [$et, $fn, $def->getUniqueStorageIdentifier(), $mapping->getDedicatedDataTableName($def), $mapping->getDedicatedRevisionTableName($def)];
}
foreach (['body', 'field_tags', 'field_image'] as $name) {
  $def = FieldStorageConfig::loadByName('node', $name);
  $cases[] = ['node', $name, $def->getUniqueStorageIdentifier(), $mapping->getDedicatedDataTableName($def), $mapping->getDedicatedRevisionTableName($def)];
}
echo json_encode($cases), "\n";
