<?php

/**
 * @file
 * Golden data: the plugin definitions that the `link` module provides.
 *
 * Run (see plugins.sh): `ddev drush php:script rupal-spikes/link/plugins.php`
 * in the reference site (Drupal 12.0.0-rc1). Prints JSON: for each plugin
 * manager, the definitions with provider `link`, sorted by plugin ID, with
 * the attribute fields that Rupal keeps in its typed definition structs.
 */

$str = fn ($v) => $v === NULL ? NULL : (string) $v;
$get = fn ($d, $k) => is_array($d) ? ($d[$k] ?? NULL) : $d->get($k);
$provider = fn ($d) => is_array($d) ? ($d['provider'] ?? NULL) : $d->getProvider();

$managers = [
  'field_type' => [
    'plugin.manager.field.field_type',
    fn ($d) => [
      'label' => $str($get($d, 'label')),
      'description' => $str($get($d, 'description')),
      'category' => $str($get($d, 'category')),
      'default_widget' => $get($d, 'default_widget'),
      'default_formatter' => $get($d, 'default_formatter'),
      'no_ui' => (bool) $get($d, 'no_ui'),
    ],
  ],
  'field_widget' => [
    'plugin.manager.field.widget',
    fn ($d) => [
      'label' => $str($get($d, 'label')),
      'field_types' => $get($d, 'field_types'),
      'multiple_values' => (bool) $get($d, 'multiple_values'),
    ],
  ],
  'field_formatter' => [
    'plugin.manager.field.formatter',
    fn ($d) => [
      'label' => $str($get($d, 'label')),
      'field_types' => $get($d, 'field_types'),
    ],
  ],
  'constraint' => [
    'validation.constraint',
    fn ($d) => [
      'label' => $str($get($d, 'label')),
    ],
  ],
];

$out = [];
foreach ($managers as $key => [$service, $fields]) {
  $out[$key] = [];
  foreach (\Drupal::service($service)->getDefinitions() as $id => $definition) {
    if ($provider($definition) === 'link') {
      $out[$key][$id] = ['provider' => 'link'] + $fields($definition);
    }
  }
  ksort($out[$key]);
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
