<?php

/**
 * @file
 * Dumps the Views UI options forms as
 * JSON for tests/plugin_forms_golden.rs: the filter plugins `boolean`,
 * `bundle`, `language` (the `in_operator` family), the field plugins
 * `bulk_form`, `node_bulk_form`, `user_bulk_form`, `rendered_entity` and the
 * `grid_responsive` style options. For each case: the options form
 * (`buildOptionsForm()` on `$form['options']`, like ConfigHandler), and for
 * a case with submitted values the validation errors
 * (`ConfigHandler::validateForm()`) and the handler item stored after
 * `ConfigHandler::submitForm()` (submitOptionsForm(),
 * submitFormCalculateOptions(), unpackOptions()). Also dumped: the views
 * data filter definitions the forms read, the actions, view modes, bundles,
 * languages and roles of the site, and the views.
 *
 * Run on the views plugins scratch site with the media module (never on
 * the shared site): parity/views-plugins/scratch.sh up, then
 * `drush pm:install media`:
 *
 *   drush --uri=http://<scratch> php:script plugin_forms.php > plugin_forms.json
 *
 * It saves nothing but tempstore rows of the copies `vui2_*` (deleted at the
 * end) and creates the media type `document` when missing. The FAPI
 * `#value` of a checkboxes element (only the checked keys, `[key => key]`)
 * that InOperator::valueSubmit() reads is set the way
 * Checkboxes::valueCallback() computes it from the submitted values.
 * Markup is {"$markup": text}; a callable is "::method".
 */

use Drupal\Component\Render\MarkupInterface;
use Drupal\Component\Utility\NestedArray;
use Drupal\Core\Form\FormState;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\Url;
use Drupal\media\Entity\MediaType;
use Drupal\views\Entity\View;
use Drupal\views_ui\Form\Ajax\ConfigHandler;
use Drupal\views_ui\ViewUI;

function rupal_plain_form($v) {
  if (is_array($v)) {
    if (count($v) === 2 && isset($v[0], $v[1]) && is_object($v[0]) && is_string($v[1]) && array_keys($v) === [0, 1]) {
      return '::' . $v[1];
    }
    $out = [];
    foreach ($v as $k => $c) {
      $out[$k] = rupal_plain_form($c);
    }
    return $out;
  }
  if ($v instanceof MarkupInterface) {
    return ['$markup' => (string) $v];
  }
  if ($v instanceof Url) {
    return $v->toString();
  }
  if (is_string($v) && str_contains($v, '::')) {
    return '::' . substr($v, strrpos($v, '::') + 2);
  }
  if (is_object($v)) {
    return '__object:' . get_class($v);
  }
  return $v;
}

/**
 * The values FAPI submits for an untouched form: each input element's
 * default (a checkbox 1 or 0, checkboxes [key => key or 0], a `value`
 * element its #value) at its array path (the options form is #tree) or at
 * its `#parents` below `options`.
 */
function rupal_default_values(array $form, array $path = [], array &$out = []) {
  foreach ($form as $k => $el) {
    if (!is_array($el) || (is_string($k) && $k[0] === '#')) {
      continue;
    }
    $type = $el['#type'] ?? NULL;
    $here = isset($el['#parents']) ? array_slice($el['#parents'], 1) : array_merge($path, [$k]);
    $value = NULL;
    $set = TRUE;
    if ($type === 'value') {
      $value = $el['#value'];
    }
    elseif ($type === 'checkbox') {
      $value = empty($el['#default_value']) ? 0 : 1;
    }
    elseif ($type === 'checkboxes') {
      $default = (array) ($el['#default_value'] ?? []);
      $value = [];
      foreach ($el['#options'] as $key => $label) {
        $value[$key] = in_array($key, $default, TRUE) || !empty($default[$key]) ? $key : 0;
      }
    }
    elseif (in_array($type, ['textfield', 'textarea', 'radios', 'select', 'number'], TRUE)) {
      $value = $el['#default_value'] ?? '';
    }
    else {
      $set = FALSE;
      rupal_default_values($el, $here, $out);
    }
    if ($set) {
      NestedArray::setValue($out, $here, $value);
    }
  }
  return $out;
}

if (!MediaType::load('document')) {
  $type = MediaType::create(['id' => 'document', 'label' => 'Document', 'source' => 'file']);
  $type->save();
  $field = $type->getSource()->createSourceField($type);
  $field->getFieldStorageDefinition()->save();
  $field->save();
  $type->set('source_configuration', ['source_field' => $field->getName()])->save();
}

$n = 0;
/**
 * A copy of a view, wrapped like the Views UI does.
 */
function rupal_ui(string $id, int &$n): ViewUI {
  $view = View::load($id)->createDuplicate();
  $view->set('id', 'vui2_' . $n++);
  return new ViewUI($view);
}

$exposed_bool = [
  'exposed' => TRUE,
  'expose' => [
    'operator_id' => '',
    'label' => 'Published',
    'description' => '',
    'use_operator' => FALSE,
    'operator' => 'status_op',
    'operator_limit_selection' => FALSE,
    'operator_list' => [],
    'identifier' => 'status',
    'required' => TRUE,
    'remember' => FALSE,
    'multiple' => FALSE,
    'remember_roles' => ['authenticated' => 'authenticated'],
  ],
];
$exposed_in = [
  'exposed' => TRUE,
  'expose' => [
    'operator_id' => 'type_op',
    'label' => 'Content type',
    'description' => '',
    'use_operator' => FALSE,
    'operator' => 'type_op',
    'operator_limit_selection' => FALSE,
    'operator_list' => [],
    'identifier' => 'type',
    'required' => FALSE,
    'remember' => FALSE,
    'multiple' => FALSE,
    'remember_roles' => ['authenticated' => 'authenticated'],
    'reduce' => TRUE,
  ],
];
$expose_values = function (array $expose, array $changes = []) {
  $values = $changes + $expose;
  unset($values['operator_id']);
  $values['remember_roles'] = ['authenticated' => 'authenticated', 'anonymous' => 0, 'content_editor' => 0, 'administrator' => 0, 'editor' => 0, 'writer' => 0];
  return $values;
};

// [case, view, display, type, item (id, table, field, plugin_id + options),
// submitted `options` values or NULL].
$cases = [
  ['bool-status', 'content', 'page_1', 'filter', ['id' => 'status', 'table' => 'node_field_data', 'field' => 'status', 'plugin_id' => 'boolean', 'value' => '1'],
    ['operator' => '!=', 'value' => '0']],
  ['bool-promote', 'content', 'page_1', 'filter', ['id' => 'promote', 'table' => 'node_field_data', 'field' => 'promote', 'plugin_id' => 'boolean'],
    ['operator' => '=', 'value' => 'All']],
  ['bool-sticky-empty', 'content', 'page_1', 'filter', ['id' => 'sticky', 'table' => 'node_field_data', 'field' => 'sticky', 'plugin_id' => 'boolean', 'operator' => 'empty'],
    ['operator' => 'not empty', 'value' => '1']],
  ['bool-users-status', 'user_admin_people', 'page_1', 'filter', ['id' => 'status', 'table' => 'users_field_data', 'field' => 'status', 'plugin_id' => 'boolean', 'value' => '1'],
    ['operator' => '=', 'value' => '1']],
  ['bool-default-langcode', 'content', 'page_1', 'filter', ['id' => 'default_langcode', 'table' => 'node_field_data', 'field' => 'default_langcode', 'plugin_id' => 'boolean', 'value' => '1'], NULL],
  ['bool-exposed', 'content', 'page_1', 'filter', ['id' => 'status', 'table' => 'node_field_data', 'field' => 'status', 'plugin_id' => 'boolean', 'value' => '1'] + $exposed_bool,
    ['operator' => '=', 'value' => '1', 'expose' => $expose_values($exposed_bool['expose'], ['label' => 'Status', 'identifier' => 'pub'])]],
  ['bool-exposed-all-required', 'content', 'page_1', 'filter', ['id' => 'status', 'table' => 'node_field_data', 'field' => 'status', 'plugin_id' => 'boolean', 'value' => '1'] + $exposed_bool,
    ['operator' => '=', 'value' => 'All', 'expose' => $expose_values($exposed_bool['expose'])]],
  ['bundle-type', 'content', 'page_1', 'filter', ['id' => 'type', 'table' => 'node_field_data', 'field' => 'type', 'plugin_id' => 'bundle', 'value' => ['article' => 'article']],
    ['operator' => 'not in', 'value' => ['all' => 0, 'article' => 0, 'page' => 'page']]],
  ['bundle-type-new', 'content', 'page_1', 'filter', ['id' => 'type', 'table' => 'node_field_data', 'field' => 'type', 'plugin_id' => 'bundle'],
    ['operator' => 'in', 'value' => ['all' => 0, 'article' => 'article', 'page' => 'page']]],
  ['bundle-type-exposed', 'content', 'page_1', 'filter', ['id' => 'type', 'table' => 'node_field_data', 'field' => 'type', 'plugin_id' => 'bundle', 'value' => ['page' => 'page']] + $exposed_in,
    ['operator' => 'in', 'value' => ['all' => 0, 'article' => 'article', 'page' => 0], 'expose' => $expose_values($exposed_in['expose'], ['reduce' => 0, 'identifier' => 'kind'])]],
  ['bundle-media', 'media', 'media_page_list', 'filter', ['id' => 'bundle', 'table' => 'media_field_data', 'field' => 'bundle', 'plugin_id' => 'bundle'],
    ['operator' => 'in', 'value' => ['all' => 0, 'document' => 'document']]],
  ['lang-node', 'content', 'page_1', 'filter', ['id' => 'langcode', 'table' => 'node_field_data', 'field' => 'langcode', 'plugin_id' => 'language', 'value' => ['***LANGUAGE_language_content***' => '***LANGUAGE_language_content***']],
    ['operator' => 'in', 'value' => ['all' => 0, '***LANGUAGE_site_default***' => '***LANGUAGE_site_default***', '***LANGUAGE_language_interface***' => 0, '***LANGUAGE_language_content***' => 0, 'en' => 'en', 'und' => 0, 'zxx' => 0]]],
  ['lang-node-exposed', 'content', 'page_1', 'filter', ['id' => 'langcode', 'table' => 'node_field_data', 'field' => 'langcode', 'plugin_id' => 'language'] + array_replace_recursive($exposed_in, ['expose' => ['identifier' => 'langcode', 'label' => 'Language', 'operator_id' => 'langcode_op', 'operator' => 'langcode_op', 'reduce' => FALSE]]), NULL],
  ['node-bulk', 'content', 'page_1', 'field', ['id' => 'node_bulk_form', 'table' => 'node', 'field' => 'node_bulk_form', 'plugin_id' => 'node_bulk_form'],
    ['action_title' => 'Do', 'include_exclude' => 'include', 'selected_actions' => ['node_delete_action' => 'node_delete_action', 'node_make_sticky_action' => 0, 'node_publish_action' => 'node_publish_action']]],
  ['user-bulk', 'user_admin_people', 'page_1', 'field', ['id' => 'user_bulk_form', 'table' => 'users', 'field' => 'user_bulk_form', 'plugin_id' => 'user_bulk_form', 'selected_actions' => ['user_block_user_action']], NULL],
  ['media-bulk', 'media', 'media_page_list', 'field', ['id' => 'media_bulk_form', 'table' => 'media', 'field' => 'media_bulk_form', 'plugin_id' => 'bulk_form', 'label' => 'Bulk update'],
    ['action_title' => 'Action', 'include_exclude' => 'exclude', 'selected_actions' => []]],
  ['media-rendered', 'media', 'media_page_list', 'field', ['id' => 'rendered_entity', 'table' => 'media', 'field' => 'rendered_entity', 'plugin_id' => 'rendered_entity', 'label' => 'Rendered entity', 'view_mode' => 'full'],
    ['view_mode' => 'default']],
  ['comment-bulk', 'comment', 'page_published', 'field', ['id' => 'comment_bulk_form', 'table' => 'comment', 'field' => 'comment_bulk_form', 'plugin_id' => 'comment_bulk_form', 'label' => 'Bulk update'],
    ['include_exclude' => 'include', 'selected_actions' => ['comment_delete_action' => 'comment_delete_action']]],
  ['node-status', 'content', 'page_1', 'filter', ['id' => 'status_extra', 'table' => 'node_field_data', 'field' => 'status_extra', 'plugin_id' => 'node_status'],
    ['admin_label' => 'Published or admin']],
  ['media-status', 'media', 'media_page_list', 'filter', ['id' => 'status_extra', 'table' => 'media_field_data', 'field' => 'status_extra', 'plugin_id' => 'media_status'],
    ['admin_label' => '']],
];

$out = ['cases' => [], 'views' => [], 'definitions' => [], 'style' => []];
foreach ($cases as [$case, $view_id, $display_id, $type, $item, $values]) {
  $ui = rupal_ui($view_id, $n);
  $executable = $ui->getExecutable();
  $executable->setDisplay($display_id);
  $id = $item['id'];
  // The item on the display (an override of `default` when defaulted).
  $executable->setHandler($display_id, $type, $id, $item);
  $executable->setDisplay($display_id);
  $handler = $executable->display_handler->getHandler($type, $id);
  $form = [];
  $form_state = new FormState();
  $context = new RenderContext();
  \Drupal::service('renderer')->executeInRenderContext($context, function () use ($handler, &$form, $form_state) {
    $handler->buildOptionsForm($form, $form_state);
  });
  $entry = [
    'view' => $view_id,
    'display' => $display_id,
    'type' => $type,
    'item' => $item,
    'form' => rupal_plain_form($form),
  ];
  if ($values !== NULL) {
    if ($type === 'field') {
      // The other elements of FieldPluginBase's form as submitted.
      $values = array_replace(rupal_default_values($form), $values);
    }
    $full = ['options' => $form];
    // FormBuilder's #parents (setErrorByName() needs none) and the
    // checkboxes' #value (Checkboxes::valueCallback()).
    if (isset($full['options']['value']['#type']) && $full['options']['value']['#type'] === 'checkboxes') {
      $checked = [];
      foreach ($values['value'] as $k => $v) {
        if ($v !== 0 && $v !== NULL) {
          $checked[$k] = $k;
        }
      }
      $full['options']['value']['#value'] = $checked;
    }
    $form_state->setValues(['options' => $values]);
    $form_state->set('view', $ui)->set('display_id', $display_id)->set('type', $type)->set('id', $id)->set('handler', $handler);
    $config = new ConfigHandler();
    $config->validateForm($full, $form_state);
    $entry['values'] = $values;
    $entry['errors'] = rupal_plain_form($form_state->getErrors());
    if (!$form_state->getErrors()) {
      $config->submitForm($full, $form_state);
      // cacheSet() drops the executable's display handlers: read the
      // values (a defaulted section is stored on `default`).
      $plural = $type === 'field' ? 'fields' : 'filters';
      $displays = $ui->get('display');
      $entry['after'] = $displays[$display_id]['display_options'][$plural][$id] ?? $displays['default']['display_options'][$plural][$id];
    }
    \Drupal::service('tempstore.shared')->get('views')->delete($ui->id());
  }
  $out['cases'][$case] = $entry;
  if (!isset($out['views'][$view_id])) {
    $out['views'][$view_id] = \Drupal::config("views.view.$view_id")->getRawData();
  }
  $table_data = \Drupal::service('views.views_data')->get($item['table']);
  $out['definitions'][$item['table'] . '.' . $item['field']] = rupal_plain_form($table_data[$item['field']][$type] ?? NULL) + ['title' => (string) ($table_data[$item['field']]['title'] ?? '')];
}

// The `grid_responsive` style options section (DisplayPluginBase
// `style_options`) on a copy of `content` with that style.
foreach ([
  'grid-responsive' => [['columns' => '3', 'cell_min_width' => '120', 'grid_gutter' => '0', 'alignment' => 'vertical', 'grouping' => [['field' => 'title', 'rendered' => 1, 'rendered_strip' => 0]]], NULL],
  'grid-responsive-defaults' => [NULL, NULL],
] as $case => [$options, $unused]) {
  $ui = rupal_ui('content', $n);
  $executable = $ui->getExecutable();
  $executable->setDisplay('page_1');
  $display = $executable->display_handler;
  $display->setOption('style', ['type' => 'grid_responsive', 'options' => []]);
  $display->setOption('row', ['type' => 'fields', 'options' => []]);
  $executable->setDisplay('page_1');
  $display = $executable->display_handler;
  $form_state = (new FormState())->set('section', 'style_options')->set('view', $ui)->set('display_id', 'page_1');
  $form = [];
  $display->buildOptionsForm($form, $form_state);
  $entry = ['form' => rupal_plain_form($form), 'storage' => json_decode(json_encode($ui->get('display')), TRUE)];
  if ($options !== NULL) {
    $form_state->setValues(['style_options' => $options]);
    $display->validateOptionsForm($form, $form_state);
    $entry['errors'] = rupal_plain_form($form_state->getErrors());
    $display->submitOptionsForm($form, $form_state);
    $entry['values'] = $options;
    $entry['after'] = json_decode(json_encode($ui->get('display')['page_1']), TRUE);
  }
  $out['style'][$case] = $entry;
}

// The site facts the forms read.
foreach (\Drupal::entityTypeManager()->getStorage('action')->loadMultiple() as $aid => $action) {
  $out['actions'][] = [$aid, $action->label(), $action->getType()];
}
foreach (\Drupal::entityTypeManager()->getStorage('entity_view_mode')->loadMultiple() as $mid => $mode) {
  $out['view_modes'][] = [$mid, $mode->label()];
}
foreach (['node', 'media', 'comment'] as $entity_type) {
  foreach (\Drupal::service('entity_type.bundle.info')->getBundleInfo($entity_type) as $bundle => $info) {
    $out['bundles'][$entity_type][$bundle] = (string) $info['label'];
  }
}
foreach (\Drupal::languageManager()->getLanguages(\Drupal\Core\Language\LanguageInterface::STATE_ALL) as $lc => $language) {
  $out['languages'][] = [$lc, $language->getName(), $language->getWeight()];
}
foreach (\Drupal::entityTypeManager()->getStorage('user_role')->loadMultiple() as $rid => $role) {
  $out['roles'][] = [$rid, $role->label()];
}
$out['rewrite_elements'] = \Drupal::config('views.settings')->get('field_rewrite_elements');
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n";
