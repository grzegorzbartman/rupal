<?php

/**
 * @file
 * PHP's field edit forms of the Field UI field types: for each type a field `field_fy_<n>` on the content type
 * `fu_page` is saved, `FieldConfigEditForm` is built, and the storage
 * settings, field settings and default value elements are printed as JSON
 * (the encoding of `plugins.php`); the fields are deleted again.
 *
 *   ddev drush --uri=http://<site> php:script rupal-spikes/fui2/fieldforms.php
 */

use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Url;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;

/**
 * A form array or value as JSON data.
 */
function fui2_data($value) {
  if ($value instanceof MarkupInterface) {
    return ['$m' => (string) $value];
  }
  if ($value instanceof Url) {
    return ['$url' => $value->isRouted() ? $value->getRouteName() : $value->toString()];
  }
  if ($value instanceof \Closure) {
    return ['$closure' => TRUE];
  }
  if (is_object($value)) {
    return ['$object' => get_class($value)];
  }
  if (is_array($value)) {
    $out = [];
    foreach ($value as $k => $v) {
      $out[] = [$k, fui2_data($v)];
    }
    return ['$a' => $out];
  }
  if (is_float($value)) {
    return ['$f' => $value];
  }
  return $value;
}

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));
$types = [
  'string' => [[], []],
  'integer' => [[], []],
  'decimal' => [[], []],
  'boolean' => [[], []],
  'email' => [[], []],
  'link' => [[], []],
  'timestamp' => [[], []],
  'datetime' => [[], []],
  'list_string' => [['allowed_values' => ['a' => 'Alpha', 'b' => 'Beta']], []],
  'list_integer' => [['allowed_values' => [1 => 'One', 2 => 'Two']], []],
  'file' => [[], []],
  'image' => [[], []],
  'entity_reference:node' => [['target_type' => 'node'], []],
  'entity_reference:taxonomy_term' => [['target_type' => 'taxonomy_term'], ['handler' => 'default:taxonomy_term', 'handler_settings' => ['target_bundles' => ['fu_tags' => 'fu_tags'], 'auto_create' => TRUE, 'auto_create_bundle' => '', 'sort' => ['field' => 'name', 'direction' => 'asc']]]],
  'entity_reference:user' => [['target_type' => 'user'], []],
];
$only = $extra[0] ?? NULL;
$out = [];
$n = 0;
foreach ($types as $key => [$storage_settings, $field_settings]) {
  $n++;
  if ($only && $only !== $key) {
    continue;
  }
  $type = explode(':', $key)[0];
  $name = 'field_fy_' . $n;
  $storage = FieldStorageConfig::create([
    'field_name' => $name,
    'entity_type' => 'node',
    'type' => $type,
    'settings' => $storage_settings,
  ]);
  $storage->save();
  $field = FieldConfig::create([
    'field_storage' => $storage,
    'bundle' => 'fu_page',
    'label' => 'FY',
    'settings' => $field_settings,
  ]);
  $field->save();
  try {
    $form = \Drupal::service('entity.form_builder')->getForm(FieldConfig::load('node.fu_page.' . $name), 'edit');
    $out[$key] = [
      'name' => $name,
      'storage' => fui2_data($form['field_storage']['subform']['settings'] ?? NULL),
      'settings' => fui2_data($form['settings'] ?? NULL),
      'set_default_value' => fui2_data($form['set_default_value'] ?? NULL),
      'default_value' => fui2_data($form['default_value'] ?? NULL),
    ];
  }
  finally {
    FieldConfig::load('node.fu_page.' . $name)?->delete();
    field_purge_batch(100);
  }
}
echo json_encode($out, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
