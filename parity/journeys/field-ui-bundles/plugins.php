<?php

/**
 * @file
 * PHP's facts of the Field UI plugins.
 *
 * For each field type of the Field UI (an unsaved field `field_fx` on the
 * content type `fu_page` of the journey's scratch site): the applicable
 * widget and formatter options (`EntityDisplayFormBase::
 * getApplicablePluginOptions()`), each plugin's default settings,
 * `settingsForm()` and `settingsSummary()` with the defaults and with the
 * variants below, and the field type's default storage and field settings
 * (the forms: `fieldforms.php`). Printed as JSON; `plugins.py` writes the fixture
 * `modules/field_ui/tests/fixtures/plugins.json` from it.
 *
 * Runs as user 1 (the image formatter's link needs `administer image styles`):
 *   ddev drush --uri=http://<site> php:script rupal-spikes/fui2/plugins.php
 */

use Drupal\Component\Plugin\Factory\DefaultFactory;
use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Form\FormState;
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

$types = [
  'string' => [[], []],
  'string_long' => [[], []],
  'text' => [[], []],
  'text_long' => [[], []],
  'integer' => [[], []],
  'decimal' => [[], []],
  'boolean' => [[], []],
  'email' => [[], []],
  'link' => [[], []],
  'timestamp' => [[], []],
  'datetime' => [['datetime_type' => 'datetime'], []],
  'datetime:date' => [['datetime_type' => 'date'], []],
  'list_string' => [['allowed_values' => ['a' => 'Alpha', 'b' => 'Beta']], []],
  'list_integer' => [['allowed_values' => [1 => 'One', 2 => 'Two']], []],
  'file' => [[], []],
  'image' => [[], []],
  'entity_reference:node' => [['target_type' => 'node'], ['handler' => 'default:node', 'handler_settings' => ['target_bundles' => NULL, 'auto_create' => FALSE]]],
  'entity_reference:taxonomy_term' => [['target_type' => 'taxonomy_term'], ['handler' => 'default:taxonomy_term', 'handler_settings' => ['target_bundles' => ['fu_tags' => 'fu_tags'], 'auto_create' => TRUE, 'auto_create_bundle' => '', 'sort' => ['field' => 'name', 'direction' => 'asc']]]],
  'entity_reference:user' => [['target_type' => 'user'], ['handler' => 'default:user', 'handler_settings' => ['include_anonymous' => TRUE, 'filter' => ['type' => '_none'], 'target_bundles' => NULL, 'sort' => ['field' => '_none', 'direction' => 'ASC'], 'auto_create' => FALSE]]],
];

// Settings variants of the summaries (merged over the defaults).
$variants = [
  'number_integer' => [['thousand_separator' => ',', 'prefix_suffix' => FALSE]],
  'number_decimal' => [['thousand_separator' => ' ', 'decimal_separator' => ',', 'scale' => 3, 'prefix_suffix' => FALSE]],
  'boolean' => [['format' => 'yes-no'], ['format' => 'custom', 'format_custom_true' => 'Ja', 'format_custom_false' => 'Nein']],
  'string' => [['link_to_entity' => TRUE]],
  'link' => [['trim_length' => '', 'url_only' => TRUE, 'url_plain' => TRUE, 'rel' => 'nofollow', 'target' => '_blank']],
  'link_separate' => [['trim_length' => 40, 'rel' => 'nofollow', 'target' => '_blank']],
  'link_default' => [['placeholder_url' => 'https://x', 'placeholder_title' => 'T']],
  'timestamp' => [['date_format' => 'custom', 'custom_date_format' => 'Y', 'timezone' => 'Europe/Berlin', 'tooltip' => ['date_format' => '', 'custom_date_format' => ''], 'time_diff' => ['enabled' => TRUE, 'future_format' => '@interval hence', 'past_format' => '@interval ago', 'granularity' => 1, 'refresh' => 0]]],
  'timestamp_ago' => [['future_format' => 'in @interval', 'past_format' => '@interval before', 'granularity' => 3]],
  'datetime_default' => [['format_type' => 'long', 'timezone_override' => 'Europe/Berlin']],
  'datetime_custom' => [['date_format' => 'Y-m-d', 'timezone_override' => '']],
  'datetime_plain' => [['timezone_override' => 'Europe/Berlin']],
  'datetime_time_ago' => [['future_format' => 'in @interval', 'past_format' => '@interval before', 'granularity' => 1]],
  'datetime_datelist' => [['increment' => 5, 'date_order' => 'DMY', 'time_type' => '12']],
  'image' => [['image_style' => 'thumbnail', 'image_link' => 'content', 'image_loading' => ['attribute' => 'eager']], ['image_style' => 'large', 'image_link' => 'file']],
  'image_url' => [['image_style' => 'medium']],
  'image_image' => [['preview_image_style' => '']],
  'entity_reference_entity_view' => [['view_mode' => 'teaser', 'link' => FALSE], ['view_mode' => 'nope']],
  'entity_reference_label' => [['link' => FALSE]],
  'text_trimmed' => [['trim_length' => 200]],
  'string_textfield' => [['size' => 30, 'placeholder' => 'P']],
  'string_textarea' => [['rows' => 3, 'placeholder' => 'P']],
  'text_textfield' => [['size' => 30, 'placeholder' => 'P']],
  'text_textarea' => [['rows' => 3, 'placeholder' => 'P']],
  'email_default' => [['size' => 30, 'placeholder' => 'P']],
  'number' => [['placeholder' => 'P']],
  'boolean_checkbox' => [['display_label' => FALSE]],
  'entity_reference_autocomplete' => [['match_operator' => 'STARTS_WITH', 'match_limit' => 0, 'size' => 30, 'placeholder' => 'P']],
  'entity_reference_autocomplete_tags' => [['match_operator' => 'STARTS_WITH', 'match_limit' => 5, 'size' => 30, 'placeholder' => '']],
  'file_default' => [['use_description_as_link_text' => FALSE]],
  'file_table' => [['use_description_as_link_text' => FALSE]],
  'file_video' => [['controls' => FALSE, 'autoplay' => TRUE, 'loop' => TRUE, 'multiple_file_display_type' => 'sources', 'muted' => TRUE, 'width' => '', 'height' => '']],
  'file_audio' => [['controls' => FALSE, 'autoplay' => TRUE, 'loop' => TRUE, 'multiple_file_display_type' => 'sources']],
];

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));
$wm = \Drupal::service('plugin.manager.field.widget');
$fm = \Drupal::service('plugin.manager.field.formatter');
$ftm = \Drupal::service('plugin.manager.field.field_type');
$out = [];
foreach ($types as $key => [$storage_settings, $field_settings]) {
  $type = explode(':', $key)[0];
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
    $entry[$kind . '_options'] = fui2_data($options);
    $plugins = [];
    foreach (array_keys($options) as $id) {
      $settings_list = [[]];
      foreach ($variants[$id] ?? [] as $v) {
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
          'settings' => fui2_data($plugin->getSettings()),
          'form' => fui2_data($plugin->settingsForm($form, $form_state)),
          'summary' => array_map('strval', $plugin->settingsSummary()),
        ];
      }
      $plugins[$id] = [
        'defaults' => fui2_data($manager->getDefaultSettings($id)),
        'cases' => $cases,
      ];
    }
    $entry[$kind . 's'] = $plugins;
  }
  $class = $ftm->getDefinition($type)['class'];
  $entry['storage_defaults'] = fui2_data($class::defaultStorageSettings());
  $entry['field_defaults'] = fui2_data($class::defaultFieldSettings());
  $out[$key] = $entry;
}
// The site facts the forms and summaries read.
$facts = [
  'request_time' => \Drupal::time()->getRequestTime(),
  'timezone' => date_default_timezone_get(),
  'date_formats' => [],
  'image_styles' => fui2_data(\Drupal::service(\Drupal\image\ImageDerivativeUtilities::class)->styleOptions(FALSE)),
  'view_modes' => [],
];
foreach (\Drupal::entityTypeManager()->getStorage('date_format')->loadMultiple() as $id => $format) {
  $facts['date_formats'][] = [$id, $format->label(), $format->getPattern()];
}
foreach (['node', 'taxonomy_term', 'user'] as $target) {
  $facts['view_modes'][$target] = fui2_data(\Drupal::service('entity_display.repository')->getViewModeOptions($target));
}
echo json_encode(['facts' => $facts, 'types' => $out], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
