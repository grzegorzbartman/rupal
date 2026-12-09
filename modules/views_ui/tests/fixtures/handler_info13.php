<?php

/**
 * @file
 * Dumps the handler facts added to
 * `src/data/handler_info.rs` (the format of handler_info.php), as JSON. Run
 * on a standard site (read-only):
 *
 *   drush --uri=http://<scratch> php:script handler_info13.php > handler_info13.json
 *
 * - the aggregation handlers (`Sql::getAggregationInfo()`): `groupby_numeric`
 *   filters, sorts and arguments on `node_field_data.nid` (the override of
 *   `ViewsHandlerManager::getHandler()`);
 * - the `taxonomy_index_tid` filter (its extra options form);
 * - the relationships of the views data stand-in with the `entity_reverse`
 *   plugin, and the relationship facts of `users_field_data.uid`.
 */

use Drupal\views\Views;

$view = Views::getView('content');
$view->setDisplay('page_1');
$view->initStyle();
$display = $view->display_handler;
$define = function ($plugin) {
  return \Closure::bind(fn() => $this->defineOptions(), $plugin, get_class($plugin))();
};
$definitions = function (array $tree) use (&$definitions) {
  $out = [];
  foreach ($tree as $key => $info) {
    $out[$key] = isset($info['contains']) ? $definitions($info['contains']) : TRUE;
  }
  return $out;
};
$cases = [
  ['filter', 'node_field_data', 'nid', 'groupby_numeric'],
  ['sort', 'node_field_data', 'nid', 'groupby_numeric'],
  ['argument', 'node_field_data', 'nid', 'groupby_numeric'],
  ['filter', 'taxonomy_index', 'tid', NULL],
  ['relationship', 'file_managed', 'reverse_user_picture_user', NULL],
  ['relationship', 'users_field_data', 'uid', NULL],
  ['relationship', 'node_field_data', 'uid', NULL],
  ['relationship', 'node_field_data', 'term_node_tid', NULL],
  // The `field` defaults of handler_info.php come from the first field
  // (node_field_data.nid); the multiple value field Tags is compared to it.
  ['field', 'node_field_data', 'nid', NULL],
  ['field', 'node__field_tags', 'field_tags', NULL],
];
$out = ['defaults' => [], 'definitions' => [], 'handlers' => []];
foreach ($cases as [$type, $table, $field, $override]) {
  $item = ['id' => $field, 'table' => $table, 'field' => $field];
  $handler = Views::handlerManager($type)->getHandler($item, $override);
  $handler->init($view, $display, $item);
  $plugin_id = $handler->getPluginId();
  $options = $handler->options;
  unset($options['id'], $options['table'], $options['field'], $options['plugin_id']);
  if (!isset($out['defaults'][$type][$plugin_id])) {
    $out['defaults'][$type][$plugin_id] = $options;
    $out['definitions'][$type][$plugin_id] = $definitions($define($handler));
  }
  if ($override) {
    continue;
  }
  $changed = [];
  foreach ($options as $k => $v) {
    if ($out['defaults'][$type][$plugin_id][$k] !== $v) {
      $changed[$k] = $v;
    }
  }
  $entry = ['plugin_id' => $plugin_id];
  if ($changed) {
    $entry['options'] = $changed;
  }
  if ($type === 'field' && $handler instanceof \Drupal\views\Plugin\views\field\EntityField) {
    $definition = \Closure::bind(fn() => $this->getFieldDefinition(), $handler, get_class($handler))();
    $entry['field_type'] = $definition->getType();
    $entry['columns'] = array_keys($definition->getColumns());
    $entry['multiple'] = (bool) \Closure::bind(fn() => $this->multiple, $handler, get_class($handler))();
    $entry['cardinality'] = $definition->getFieldStorageDefinition()->getCardinality();
  }
  if ($type === 'filter') {
    $entry['operators'] = array_map('strval', $handler->operatorOptions());
    $entry['always_multiple'] = FALSE;
    $entry['always_required'] = FALSE;
    $entry['no_operator'] = FALSE;
  }
  $out['handlers'][$type][$table . '.' . $field] = $entry;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION), "\n";
