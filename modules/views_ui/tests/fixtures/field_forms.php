<?php

/**
 * @file
 * Dumps the options forms of the views field plugins (the field plugins the views runtime ported in revision 11) as
 * JSON for tests/field_forms_golden.rs. Read-only; run on the views plugins
 * scratch site (parity/views-plugins/scratch.sh up, fixed clock):
 *
 *   drush --uri=http://<scratch> php:script field_forms.php > field_forms.json
 *
 * Each case builds `$handler->buildOptionsForm()` on the `content` view's
 * `page_1` display (a table) for an item {id, table, field, plugin_id} plus
 * the case's options; a case with `views_data` replaces the views data's
 * field handler first (the views data decides the handler;
 * Drupal 12's standard profile has no `boolean`, `markup`, `url`, `date`
 * field in its views data). Markup is {"$markup": text}, a callable
 * [object, method] is "::method". Also dumped: the option defaults and
 * option definitions of each plugin and of the `taxonomy_index_tid` and
 * `many_to_one` arguments (`src/data/handler_info.rs`), the facts
 * the forms read (views.settings field_rewrite_elements, the date formats,
 * the request time and the site time zone) and the view.
 */

use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Form\FormState;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\Url;
use Drupal\views\Views;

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

$definitions = function (array $tree) use (&$definitions) {
  $out = [];
  foreach ($tree as $key => $info) {
    $out[$key] = isset($info['contains']) ? $definitions($info['contains']) : TRUE;
  }
  return $out;
};

$node = 'node_field_data';
// [name, table, field, views data replacement or NULL, options].
$cases = [
  ['standard', $node, 'title', ['id' => 'standard'], []],
  ['custom', 'views', 'nothing', NULL, []],
  ['custom-set', 'views', 'nothing', NULL, ['alter' => ['text' => '<b>{{ title }}</b>'], 'hide_alter_empty' => TRUE]],
  ['counter', 'views', 'counter', NULL, []],
  ['counter-set', 'views', 'counter', NULL, ['counter_start' => '5']],
  ['dropbutton', 'views', 'dropbutton', NULL, []],
  ['dropbutton-set', 'views', 'dropbutton', NULL, ['fields' => ['title' => 'title', 'type' => 0], 'destination' => FALSE]],
  ['entity_link', 'node', 'view_node', NULL, []],
  ['entity_link-set', 'node', 'view_node', NULL, ['text' => 'Open', 'output_url_as_text' => TRUE, 'absolute' => TRUE]],
  ['entity_link_edit', 'node', 'edit_node', NULL, []],
  ['entity_link_delete', 'node', 'delete_node', NULL, []],
  ['entity_operations', 'node', 'operations', NULL, []],
  ['entity_operations-set', 'node', 'operations', NULL, ['destination' => TRUE]],
  ['boolean', $node, 'status', ['id' => 'boolean'], []],
  ['boolean-set', $node, 'status', ['id' => 'boolean'], ['type' => 'custom', 'type_custom_true' => 'Live', 'type_custom_false' => 'Draft', 'not' => TRUE]],
  ['markup', $node, 'title', ['id' => 'markup', 'format' => 'basic_html'], []],
  ['url', $node, 'title', ['id' => 'url'], []],
  ['url-set', $node, 'title', ['id' => 'url'], ['display_as_link' => FALSE]],
  ['date', $node, 'created', ['id' => 'date'], []],
  ['date-set', $node, 'created', ['id' => 'date'], ['date_format' => 'custom', 'custom_date_format' => 'Y-m', 'timezone' => 'Europe/Paris']],
  ['numeric', $node, 'nid', ['id' => 'numeric'], []],
  ['numeric-set', $node, 'nid', ['id' => 'numeric'], ['separator' => ' ', 'format_plural' => TRUE, 'format_plural_string' => "1 item\x03@count items", 'prefix' => '#', 'suffix' => '!']],
  ['numeric-float', $node, 'nid', ['id' => 'numeric', 'float' => TRUE], ['set_precision' => TRUE, 'precision' => 2, 'decimal' => ',']],
];

$view = Views::getView('content');
$view->setDisplay('page_1');
// Like ConfigHandler::buildForm(): no initHandlers() (its access checks
// drop the `field_language` field of a monolingual site; the form lists it).
$view->initStyle();
$display = $view->display_handler;
$views_data = \Drupal::service('views.views_data');
$storage = new \ReflectionProperty($views_data, 'storage');
$manager = Views::handlerManager('field');
$out = ['cases' => [], 'defaults' => [], 'definitions' => []];
foreach ($cases as [$name, $table, $field, $replace, $options]) {
  $saved = NULL;
  if ($replace) {
    $views_data->get($table);
    $saved = $storage->getValue($views_data);
    $changed = $saved;
    $changed[$table][$field]['field'] = $replace + ['title' => $changed[$table][$field]['title'] ?? $field];
    $storage->setValue($views_data, $changed);
  }
  $item = ['id' => $field, 'table' => $table, 'field' => $field];
  $handler = $manager->getHandler($item);
  $plugin = $handler->getPluginId();
  $item['plugin_id'] = $plugin;
  $none = $item;
  $handler->init($view, $display, $none);
  $defaults = $handler->options;
  unset($defaults['id'], $defaults['table'], $defaults['field'], $defaults['plugin_id']);
  $all = $options + $item;
  $handler = $manager->getHandler($item);
  $handler->init($view, $display, $all);
  $form = [];
  $form_state = new FormState();
  $context = new RenderContext();
  \Drupal::service('renderer')->executeInRenderContext($context, function () use ($handler, &$form, $form_state) {
    $handler->buildOptionsForm($form, $form_state);
  });
  $out['cases'][$name] = [
    'plugin' => $plugin,
    'item' => $options + $item,
    'definition' => $replace,
    'form' => rupal_plain_form($form),
  ];
  if (!isset($out['defaults']['field'][$plugin])) {
    $out['defaults']['field'][$plugin] = $defaults;
    $define = \Closure::bind(fn() => $this->defineOptions(), $handler, get_class($handler));
    $out['definitions']['field'][$plugin] = $definitions($define());
  }
  if ($saved !== NULL) {
    $storage->setValue($views_data, $saved);
  }
}

// The option defaults and definitions of the many-to-one arguments.
foreach ([NULL, ['id' => 'many_to_one']] as $replace) {
  $saved = NULL;
  if ($replace) {
    $views_data->get('taxonomy_index');
    $saved = $storage->getValue($views_data);
    $changed = $saved;
    $changed['taxonomy_index']['tid']['argument'] = $replace + $changed['taxonomy_index']['tid']['argument'];
    $storage->setValue($views_data, $changed);
  }
  $item = ['id' => 'tid', 'table' => 'taxonomy_index', 'field' => 'tid'];
  $handler = Views::handlerManager('argument')->getHandler($item);
  $handler->init($view, $display, $item);
  $defaults = $handler->options;
  unset($defaults['id'], $defaults['table'], $defaults['field'], $defaults['plugin_id']);
  $out['defaults']['argument'][$handler->getPluginId()] = $defaults;
  $define = \Closure::bind(fn() => $this->defineOptions(), $handler, get_class($handler));
  $out['definitions']['argument'][$handler->getPluginId()] = $definitions($define());
  if ($saved !== NULL) {
    $storage->setValue($views_data, $saved);
  }
}

$out['view'] = \Drupal::config('views.view.content')->getRawData();
$out['rewrite_elements'] = \Drupal::config('views.settings')->get('field_rewrite_elements');
$out['request_time'] = \Drupal::time()->getRequestTime();
$out['timezone'] = \Drupal::config('system.date')->get('timezone.default');
foreach (\Drupal::entityTypeManager()->getStorage('date_format')->loadMultiple() as $id => $format) {
  $out['date_formats'][] = [$id, $format->label(), $format->getPattern()];
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n";
