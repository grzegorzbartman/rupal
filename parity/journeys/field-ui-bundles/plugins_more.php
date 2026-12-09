<?php

/**
 * @file
 * PHP's facts of two more Field UI plugins.
 *
 * The `text_textarea_with_summary` widget of the contributed
 * `text_with_summary` module (Drupal 12 moved the field type out of core;
 * sites imported from Drupal 11 have it) and the `responsive_image`
 * formatter: the applicable plugin options of the `text_with_summary` and
 * `image` field types, each plugin's defaults, `settingsForm()` and
 * `settingsSummary()` with the defaults and the variants below, and the
 * responsive image styles the formatter reads. Same output format as
 * `plugins.php`; `plugins.py` writes `modules/field_ui/tests/fixtures/
 * plugins_more.json`.
 *
 * Scratch site (never the shared `db`): `standard` with `responsive_image`
 * and the node type `fu_page`; the `text_with_summary` entry only when that
 * contributed module is installed (the 2026-12-06 fixture has none: see the
 * README). Runs as user 1:
 *   ddev drush --uri=http://<site> php:script rupal-spikes/fui2/plugins_more.php
 */

use Drupal\Component\Plugin\Factory\DefaultFactory;
use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Form\FormState;
use Drupal\Core\Url;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\responsive_image\Entity\ResponsiveImageStyle;

/**
 * A form array or value as JSON data.
 */
function fui4_data($value) {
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
      $out[] = [$k, fui4_data($v)];
    }
    return ['$a' => $out];
  }
  if (is_float($value)) {
    return ['$f' => $value];
  }
  return $value;
}

// A responsive image style without mappings: not offered by the formatter.
if (!ResponsiveImageStyle::load('fu_empty')) {
  ResponsiveImageStyle::create([
    'id' => 'fu_empty',
    'label' => 'An empty style',
    'breakpoint_group' => 'responsive_image',
    'fallback_image_style' => 'medium',
    'image_style_mappings' => [],
  ])->save();
}

$types = [
  'text_with_summary' => [[], []],
  'image' => [[], []],
];

$variants = [
  'text_textarea_with_summary' => [
    ['rows' => 4, 'summary_rows' => 2, 'placeholder' => 'P', 'show_summary' => TRUE],
    ['rows' => '12', 'summary_rows' => '5', 'placeholder' => '', 'show_summary' => FALSE],
  ],
  'responsive_image' => [
    ['responsive_image_style' => 'wide', 'image_link' => 'content', 'image_loading' => ['attribute' => 'eager']],
    ['responsive_image_style' => 'narrow', 'image_link' => 'file'],
    ['responsive_image_style' => 'nope', 'image_link' => 'content'],
  ],
];

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));
$wm = \Drupal::service('plugin.manager.field.widget');
$fm = \Drupal::service('plugin.manager.field.formatter');
$ftm = \Drupal::service('plugin.manager.field.field_type');
$out = [];
foreach ($types as $key => [$storage_settings, $field_settings]) {
  $type = explode(':', $key)[0];
  // `text_with_summary` only with the contributed module.
  if (!$ftm->hasDefinition($type)) {
    continue;
  }
  $storage = FieldStorageConfig::create([
    'field_name' => 'field_fx',
    'entity_type' => 'node',
    'type' => $type,
    'settings' => $storage_settings,
  ]);
  $field = FieldConfig::create([
    'field_storage' => $storage,
    'bundle' => 'fu_page',
    'label' => 'FX',
    'settings' => $field_settings,
  ]);
  $entry = ['type' => $type];
  foreach (['widget' => $wm, 'formatter' => $fm] as $kind => $manager) {
    $options = [];
    foreach ($manager->getOptions($type) as $id => $label) {
      $class = DefaultFactory::getPluginClass($id, $manager->getDefinition($id));
      if ($class::isApplicable($field)) {
        $options[$id] = (string) $label;
      }
    }
    $entry[$kind . '_options'] = fui4_data($options);
    $plugins = [];
    // Only the two plugins of this script; the others are in plugins.php.
    foreach (array_intersect(array_keys($options), array_keys($variants)) as $id) {
      $settings_list = [[]];
      foreach ($variants[$id] as $v) {
        $settings_list[] = $v;
      }
      $cases = [];
      foreach ($settings_list as $settings) {
        $config = ['type' => $id, 'settings' => $settings, 'third_party_settings' => [], 'label' => 'above'];
        $plugin = $kind === 'widget'
          ? $wm->getInstance(['field_definition' => $field, 'form_mode' => 'default', 'prepare' => TRUE, 'configuration' => $config])
          : $fm->getInstance(['field_definition' => $field, 'view_mode' => 'default', 'prepare' => TRUE, 'configuration' => $config]);
        $form = [];
        $form_state = new FormState();
        $cases[] = [
          'settings' => fui4_data($plugin->getSettings()),
          'form' => fui4_data($plugin->settingsForm($form, $form_state)),
          'summary' => array_map('strval', $plugin->settingsSummary()),
        ];
      }
      $plugins[$id] = [
        'defaults' => fui4_data($manager->getDefaultSettings($id)),
        'cases' => $cases,
      ];
    }
    $entry[$kind . 's'] = $plugins;
  }
  $out[$key] = $entry;
}
$facts = [
  'request_time' => \Drupal::time()->getRequestTime(),
  'timezone' => date_default_timezone_get(),
  'date_formats' => [],
  'image_styles' => fui4_data(\Drupal::service(\Drupal\image\ImageDerivativeUtilities::class)->styleOptions(FALSE)),
  'view_modes' => [],
  // [id, label, image_style_mappings] of every responsive image style.
  'responsive_image_styles' => [],
];
foreach (ResponsiveImageStyle::loadMultiple() as $id => $style) {
  $facts['responsive_image_styles'][] = [$id, $style->label(), fui4_data($style->getImageStyleMappings())];
}
echo json_encode(['facts' => $facts, 'types' => $out], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
