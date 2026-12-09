<?php

/**
 * @file
 * Golden data for rupal-field: viewElements() render arrays of the core
 * formatters for several settings and values. The field items belong to an
 * unsaved article node (nothing is saved). Objects are normalized: markup
 * becomes its string, a Url becomes ['__url' => toUriString()], other
 * objects ['__class' => class]. Read-only. See gen.sh.
 */

use Drupal\Core\Field\BaseFieldDefinition;
use Drupal\node\Entity\Node;

function rupal_norm($v) {
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return (string) $v;
  }
  if ($v instanceof \Drupal\Core\Url) {
    return ['__url' => $v->toUriString(), 'options' => rupal_norm($v->getOptions())];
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

// Run as user 1: entity reference formatters check view access.
\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

// [formatter, field type, storage settings, field settings, formatter settings, values]
$cases = [
  ['string', 'string', [], [], [], [['value' => 'Hello <b>world</b> & co']]],
  ['string', 'string', [], [], ['link_to_entity' => TRUE], [['value' => 'x']]],
  ['basic_string', 'string_long', [], [], [], [['value' => "Line 1\nLine <i>2</i>"]]],
  ['number_integer', 'integer', [], [], [], [['value' => 1234567], ['value' => -5], ['value' => 0]]],
  ['number_integer', 'integer', [], ['prefix' => '$', 'suffix' => ' item| items'], ['thousand_separator' => ','], [['value' => 1], ['value' => 1234]]],
  ['number_integer', 'integer', [], ['prefix' => '<b>a</b>'], ['prefix_suffix' => FALSE, 'thousand_separator' => ' '], [['value' => 98765]]],
  ['number_decimal', 'decimal', [], [], [], [['value' => '1234.5']]],
  ['number_decimal', 'decimal', [], ['suffix' => ' kg'], ['thousand_separator' => '.', 'decimal_separator' => ',', 'scale' => 3], [['value' => '1234567.891']]],
  ['number_decimal', 'float', [], [], ['scale' => 0], [['value' => 2.5], ['value' => -0.4]]],
  ['number_unformatted', 'integer', [], [], [], [['value' => 1234]]],
  ['boolean', 'boolean', [], [], [], [['value' => 1], ['value' => 0]]],
  ['boolean', 'boolean', [], ['on_label' => 'Yes!', 'off_label' => 'Nope'], ['format' => 'default'], [['value' => 1], ['value' => 0]]],
  ['boolean', 'boolean', [], [], ['format' => 'yes-no'], [['value' => 1]]],
  ['boolean', 'boolean', [], [], ['format' => 'unicode-yes-no'], [['value' => 0]]],
  ['boolean', 'boolean', [], [], ['format' => 'custom', 'format_custom_true' => 'Y', 'format_custom_false' => 'N'], [['value' => 1], ['value' => 0]]],
  ['email_mailto', 'email', [], [], [], [['value' => 'someone@example.com']]],
  ['uri_link', 'uri', [], [], [], [['value' => 'https://example.com/a?b=c']]],
  ['list_default', 'list_string', ['allowed_values' => ['a' => 'Apple <b>bold</b>', 'b' => 'Banana']], [], [], [['value' => 'a'], ['value' => 'z']]],
  ['list_key', 'list_string', ['allowed_values' => ['a' => 'Apple']], [], [], [['value' => 'a']]],
  ['list_default', 'list_integer', ['allowed_values' => [1 => 'One', 2 => 'Two']], [], [], [['value' => 2]]],
  ['text_default', 'text_long', [], [], [], [['value' => '<p>Hi</p>', 'format' => 'basic_html'], ['value' => 'x', 'format' => NULL]]],
  ['entity_reference_entity_id', 'entity_reference', ['target_type' => 'user'], [], [], [['target_id' => 1]]],
  ['entity_reference_label', 'entity_reference', ['target_type' => 'user'], [], ['link' => FALSE], [['target_id' => 1]]],
  ['entity_reference_label', 'entity_reference', ['target_type' => 'user'], [], [], [['target_id' => 1]]],
];

$ftm = \Drupal::service('plugin.manager.field.formatter');
$node = Node::create(['type' => 'article', 'title' => 'Formatter host', 'langcode' => 'en']);
$out = ['cases' => []];
foreach ($cases as $n => [$formatter, $type, $storage_settings, $field_settings, $settings, $values]) {
  $name = 'field_rupal_' . $n;
  $def = BaseFieldDefinition::create($type)
    ->setName($name)
    ->setLabel('Rupal ' . $n)
    ->setTargetEntityTypeId('node')
    ->setTargetBundle('article')
    ->setSettings($storage_settings + $field_settings);
  $items = \Drupal::typedDataManager()->create($def, $values, $name, $node->getTypedData());
  $instance = $ftm->createInstance($formatter, [
    'field_definition' => $def,
    'settings' => $settings,
    'label' => 'above',
    'view_mode' => 'default',
    'third_party_settings' => [],
  ]);
  $case = [
    'formatter' => $formatter,
    'field_type' => $type,
    'storage_settings' => $storage_settings,
    'field_settings' => $field_settings,
    'settings' => $settings,
    'merged_settings' => rupal_norm($instance->getSettings()),
    'values' => $values,
    'summary' => rupal_norm($instance->settingsSummary()),
  ];
  try {
    $instance->prepareView([$items]);
    $case['elements'] = rupal_norm($instance->viewElements($items, 'en'));
  }
  catch (\Throwable $e) {
    $case['exception'] = get_class($e) . ': ' . $e->getMessage();
  }
  $out['cases'][] = $case;
}
\Drupal::service('account_switcher')->switchBack();

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
