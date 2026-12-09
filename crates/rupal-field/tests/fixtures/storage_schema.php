<?php

/**
 * @file
 * Golden data for rupal-field: the dedicated table schema of a new field
 * storage (SqlContentEntityStorageSchema::getDedicatedTableSchema(), what
 * onFieldStorageDefinitionCreate() creates) for every field type with
 * default settings, on node (revisionable), user and taxonomy_term.
 * Read-only: the storage definitions are not saved and no table is created.
 * See gen.sh.
 */

use Drupal\field\Entity\FieldStorageConfig;

$etm = \Drupal::entityTypeManager();
$ftm = \Drupal::service('plugin.manager.field.field_type');
$types = array_keys($ftm->getDefinitions());
sort($types);
$out = ['cases' => []];
foreach (['node', 'user', 'taxonomy_term'] as $entity_type) {
  $storage = $etm->getStorage($entity_type);
  $handler = (fn() => $this->getStorageSchema())->call($storage);
  foreach ($types as $type) {
    if (in_array($type, ['path', 'layout_section'])) {
      // Computed / custom storage, or a type only for layout overrides.
      continue;
    }
    $def = FieldStorageConfig::create([
      'field_name' => 'field_' . $type,
      'entity_type' => $entity_type,
      'type' => $type,
      'cardinality' => -1,
    ]);
    try {
      $schema = (fn($d) => $this->getDedicatedTableSchema($d))->call($handler, $def);
    }
    catch (\Throwable $e) {
      $schema = ['exception' => get_class($e) . ': ' . $e->getMessage()];
    }
    $out['cases'][] = [
      'entity_type' => $entity_type,
      'field_type' => $type,
      'field_name' => 'field_' . $type,
      'tables' => $schema,
    ];
  }
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
