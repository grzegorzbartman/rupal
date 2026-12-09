<?php

/**
 * @file
 * Golden data for rupal-field: entity_field.manager->getFieldDefinitions()
 * for every bundle of every content entity type of the site, and the field
 * config entities (field.storage.*, field.field.*, core.base_field_override.*)
 * as stored. Read-only. See gen.sh.
 */

use Drupal\Core\Entity\ContentEntityTypeInterface;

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
$bundle_info = \Drupal::service('entity_type.bundle.info');
$out = ['driver' => \Drupal::database()->driver(), 'config' => [], 'entity_types' => []];

$config = \Drupal::service('config.storage');
foreach (['field.storage.', 'field.field.', 'core.base_field_override.'] as $prefix) {
  $names = $config->listAll($prefix);
  sort($names);
  foreach ($names as $name) {
    $out['config'][$name] = $config->read($name);
  }
}

$ids = array_keys($etm->getDefinitions());
sort($ids);
foreach ($ids as $id) {
  $t = $etm->getDefinition($id);
  if (!$t instanceof ContentEntityTypeInterface) {
    continue;
  }
  $bundles = array_keys($bundle_info->getBundleInfo($id));
  sort($bundles);
  $type = ['id' => $id, 'bundles' => []];
  foreach ($bundles as $bundle) {
    $fields = [];
    foreach ($efm->getFieldDefinitions($id, $bundle) as $name => $f) {
      $s = $f->getFieldStorageDefinition();
      $class = get_class($f);
      $fields[] = [
        'name' => $name,
        'kind' => substr($class, strrpos($class, '\\') + 1),
        'type' => $f->getType(),
        'label' => rupal_norm($f->getLabel()),
        'description' => rupal_norm($f->getDescription()),
        'required' => $f->isRequired(),
        'translatable' => $f->isTranslatable(),
        'computed' => $f->isComputed(),
        'read_only' => $f->isReadOnly(),
        'target_bundle' => $f->getTargetBundle(),
        'settings' => rupal_norm($f->getSettings()),
        'default_value' => rupal_norm($f->getDefaultValueLiteral()),
        'default_value_callback' => $f->getDefaultValueCallback(),
        'storage' => [
          'provider' => $s->getProvider(),
          'base_field' => $s->isBaseField(),
          'cardinality' => $s->getCardinality(),
          'revisionable' => $s->isRevisionable(),
          'translatable' => $s->isTranslatable(),
          'custom_storage' => $s->hasCustomStorage(),
          'unique_storage_id' => $s->getUniqueStorageIdentifier(),
          'main_property' => $s->getMainPropertyName(),
          'property_names' => $s->getPropertyNames(),
          'settings' => rupal_norm($s->getSettings()),
          'schema' => $s->hasCustomStorage() ? NULL : rupal_norm($s->getSchema()),
        ],
      ];
    }
    $type['bundles'][] = ['bundle' => $bundle, 'fields' => $fields];
  }
  $out['entity_types'][] = $type;
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
