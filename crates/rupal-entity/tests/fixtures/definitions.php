<?php

/**
 * @file
 * Golden data for rupal-entity: content entity type definitions, base field
 * definitions, configurable field storage, field type defaults and the SQL
 * table mapping of every content entity type of the reference site.
 *
 * Run with Drush (read-only): see definitions.sh.
 */

use Drupal\Core\Entity\ContentEntityTypeInterface;
use Drupal\Core\Field\BaseFieldDefinition;

function rupal_props($def) {
  $out = [];
  foreach ($def->getPropertyDefinitions() as $name => $p) {
    $out[] = [
      'name' => $name,
      'type' => $p->getDataType(),
      'label' => rupal_norm($p->getLabel()),
      'required' => $p->isRequired(),
      'computed' => $p->isComputed(),
      'read_only' => $p->isReadOnly(),
      'internal' => $p->isInternal(),
      'constraints' => rupal_norm($p->getConstraints()),
      'settings' => rupal_norm($p->getSettings()),
    ];
  }
  return $out;
}

function rupal_norm($v) {
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return (string) $v;
  }
  if (is_array($v)) {
    $out = [];
    foreach ($v as $k => $x) {
      $out[$k] = rupal_norm($x);
    }
    return $out;
  }
  if (is_object($v)) {
    return ['__class' => get_class($v)];
  }
  return $v;
}

$etm = \Drupal::entityTypeManager();
$efm = \Drupal::service('entity_field.manager');
$ftm = \Drupal::service('plugin.manager.field.field_type');

$out = ['entity_types' => [], 'field_types' => []];
$used_types = [];
$ids = array_keys($etm->getDefinitions());
sort($ids);
foreach ($ids as $id) {
  $t = $etm->getDefinition($id);
  if (!$t instanceof ContentEntityTypeInterface) {
    continue;
  }
  $type = [
    'id' => $id,
    'provider' => $t->getProvider(),
    'label' => (string) $t->getLabel(),
    'entity_keys' => $t->getKeys(),
    'revision_metadata_keys' => $t->getRevisionMetadataKeys(),
    'base_table' => $t->getBaseTable(),
    'data_table' => $t->getDataTable(),
    'revision_table' => $t->getRevisionTable(),
    'revision_data_table' => $t->getRevisionDataTable(),
    'translatable' => $t->isTranslatable(),
    'revisionable' => $t->isRevisionable(),
    'bundle_entity_type' => $t->getBundleEntityType(),
    'admin_permission' => $t->getAdminPermission(),
    'constraints' => rupal_norm($t->getConstraints()),
    'base_fields' => [],
    'configurable_fields' => [],
    'tables' => [],
  ];
  foreach ($efm->getBaseFieldDefinitions($id) as $name => $f) {
    $used_types[$f->getType()] = TRUE;
    $item = $f->getItemDefinition();
    $type['base_fields'][] = [
      'name' => $name,
      'type' => $f->getType(),
      'label' => rupal_norm($f->getLabel()),
      'description' => rupal_norm($f->getDescription()),
      'provider' => $f->getProvider(),
      'cardinality' => $f->getCardinality(),
      'required' => $f->isRequired(),
      'translatable' => $f->isTranslatable(),
      'revisionable' => $f->isRevisionable(),
      'read_only' => $f->isReadOnly(),
      'computed' => $f->isComputed(),
      'has_custom_storage' => $f->hasCustomStorage(),
      'settings' => rupal_norm($f->getSettings()),
      'default_value' => rupal_norm($f->getDefaultValueLiteral()),
      'default_value_callback' => $f->getDefaultValueCallback(),
      'constraints' => rupal_norm($f->getConstraints()),
      'item_constraints' => rupal_norm($item->getConstraints()),
      'main_property' => $f->getMainPropertyName(),
      'properties' => rupal_props($f),
      'columns' => $f->hasCustomStorage() ? NULL : rupal_norm($f->getColumns()),
    ];
  }
  foreach ($efm->getFieldStorageDefinitions($id) as $name => $f) {
    if ($f instanceof BaseFieldDefinition) {
      continue;
    }
    $used_types[$f->getType()] = TRUE;
    $type['configurable_fields'][] = [
      'name' => $name,
      'type' => $f->getType(),
      'cardinality' => $f->getCardinality(),
      'translatable' => $f->isTranslatable(),
      'revisionable' => $f->isRevisionable(),
      'settings' => rupal_norm($f->getSettings()),
      'unique_storage_id' => $f->getUniqueStorageIdentifier(),
      'properties' => rupal_props($f),
      'columns' => rupal_norm($f->getColumns()),
    ];
  }
  $mapping = $etm->getStorage($id)->getTableMapping();
  foreach ($mapping->getTableNames() as $table) {
    $fields = [];
    foreach ($mapping->getFieldNames($table) as $field_name) {
      $fields[$field_name] = $mapping->getColumnNames($field_name);
    }
    $type['tables'][] = [
      'name' => $table,
      'columns' => array_values($mapping->getAllColumns($table)),
      'fields' => $fields,
      'extra_columns' => array_values($mapping->getExtraColumns($table)),
    ];
  }
  $out['entity_types'][] = $type;
}

ksort($used_types);
foreach (array_keys($used_types) as $ft) {
  $def = $ftm->getDefinition($ft);
  $class = $def['class'];
  $out['field_types'][$ft] = [
    'storage_settings' => rupal_norm($class::defaultStorageSettings()),
    'field_settings' => rupal_norm($class::defaultFieldSettings()),
    'list_class' => $def['list_class'] ?? NULL,
    'provider' => $def['provider'],
  ];
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
