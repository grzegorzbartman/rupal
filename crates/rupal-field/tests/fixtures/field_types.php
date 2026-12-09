<?php

/**
 * @file
 * Golden data for rupal-field: every field type plugin definition of the
 * reference site (plugin.manager.field.field_type->getDefinitions()), its
 * default settings, and for several storage settings per type: the schema
 * (columns, indexes, foreign keys, unique keys), the property definitions,
 * the main property and the constraints of a field item.
 *
 * Read-only: definitions are built in memory (FieldStorageConfig::create()
 * and BaseFieldDefinition::create() without save()). See field_types.sh.
 */

use Drupal\Core\Field\BaseFieldDefinition;
use Drupal\Core\Validation\Plugin\Validation\Constraint\ComplexDataConstraint;
use Drupal\field\Entity\FieldStorageConfig;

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

/**
 * Constraints of a field item instance: the plugin ID of each constraint
 * object, and the `properties` option of ComplexData.
 */
function rupal_item_constraints($def) {
  $ids = [];
  $cm = \Drupal::typedDataManager()->getValidationConstraintManager();
  foreach ($cm->getDefinitions() as $id => $d) {
    $ids[$d['class']] = $ids[$d['class']] ?? $id;
  }
  $list = \Drupal::typedDataManager()->create($def, [[]]);
  $item = $list->get(0);
  if ($item === NULL) {
    $item = \Drupal::service('plugin.manager.field.field_type')->createFieldItem($list, 0);
  }
  $out = [];
  foreach ($item->getConstraints() as $c) {
    $entry = ['id' => $ids[get_class($c)] ?? get_class($c)];
    if ($c instanceof ComplexDataConstraint) {
      $props = [];
      foreach ($c->properties as $prop => $cs) {
        foreach ($cs as $name => $obj) {
          $vars = is_object($obj) ? get_object_vars($obj) : $obj;
          unset($vars['groups'], $vars['payload']);
          $props[$prop][$name] = rupal_norm($vars);
        }
      }
      $entry['properties'] = $props;
    }
    $out[] = $entry;
  }
  return $out;
}

// Storage settings variants per field type (besides the defaults).
const RUPAL_VARIANTS = [
  'string' => [['max_length' => 64, 'is_ascii' => TRUE], ['case_sensitive' => TRUE]],
  'string_long' => [['case_sensitive' => TRUE]],
  'integer' => [['unsigned' => TRUE, 'size' => 'big'], ['size' => 'tiny']],
  'decimal' => [['precision' => 12, 'scale' => 4]],
  'float' => [],
  'entity_reference' => [['target_type' => 'taxonomy_term'], ['target_type' => 'user'], ['target_type' => 'node_type'], ['target_type' => 'file']],
  'list_string' => [['allowed_values' => ['a' => 'A', 'b' => 'B']]],
  'list_integer' => [['allowed_values' => [1 => 'One', 2 => 'Two']]],
  'list_float' => [['allowed_values' => [['value' => 1.5, 'label' => 'x']]]],
  'datetime' => [['datetime_type' => 'date']],
  'daterange' => [['datetime_type' => 'date'], ['datetime_type' => 'allday']],
  'text' => [['max_length' => 100]],
  'file' => [['target_type' => 'file', 'uri_scheme' => 'private']],
  'image' => [['uri_scheme' => 'private']],
  'uri' => [['max_length' => 512, 'case_sensitive' => TRUE]],
];

$ftm = \Drupal::service('plugin.manager.field.field_type');
$defs = $ftm->getDefinitions();
ksort($defs);
$out = ['modules' => array_keys(\Drupal::moduleHandler()->getModuleList()), 'field_types' => []];
foreach ($defs as $id => $d) {
  $class = $d['class'];
  $entry = [
    'id' => $id,
    'provider' => $d['provider'],
    'class' => $class,
    'label' => rupal_norm($d['label']),
    'description' => rupal_norm($d['description'] ?? NULL),
    'category' => rupal_norm($d['category'] ?? NULL),
    'weight' => $d['weight'] ?? NULL,
    'default_widget' => $d['default_widget'] ?? NULL,
    'default_formatter' => $d['default_formatter'] ?? NULL,
    'no_ui' => $d['no_ui'] ?? NULL,
    'list_class' => $d['list_class'] ?? NULL,
    'cardinality' => $d['cardinality'] ?? NULL,
    'constraints' => rupal_norm($d['constraints'] ?? []),
    'column_groups' => rupal_norm($d['column_groups'] ?? []),
    'serialized_property_names' => rupal_norm($d['serialized_property_names'] ?? []),
    'storage_settings' => rupal_norm($class::defaultStorageSettings()),
    'field_settings' => rupal_norm($class::defaultFieldSettings()),
    'main_property' => $class::mainPropertyName(),
    'variants' => [],
  ];
  $variants = array_merge([[]], RUPAL_VARIANTS[$id] ?? []);
  foreach ($variants as $n => $settings) {
    $storage = FieldStorageConfig::create([
      'field_name' => 'field_rupal_' . $n,
      'entity_type' => 'node',
      'type' => $id,
      'settings' => $settings,
    ]);
    $base = BaseFieldDefinition::create($id)
      ->setName('field_rupal_' . $n)
      ->setTargetEntityTypeId('node')
      ->setLabel('Rupal ' . $n)
      ->setSettings($settings);
    $v = [
      'settings' => $settings,
      'merged_settings' => rupal_norm($storage->getSettings()),
      'schema' => rupal_norm($storage->getSchema()),
      'properties' => rupal_props($storage),
      'main_property' => $storage->getMainPropertyName(),
      'item_constraints' => NULL,
    ];
    try {
      $v['item_constraints'] = rupal_item_constraints($base);
    }
    catch (\Throwable $e) {
      $v['item_constraints'] = ['exception' => get_class($e) . ': ' . $e->getMessage()];
    }
    $entry['variants'][] = $v;
  }
  $out['field_types'][] = $entry;
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
