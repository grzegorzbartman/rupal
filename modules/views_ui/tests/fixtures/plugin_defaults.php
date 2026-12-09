<?php

/**
 * @file
 * Dumps the default options (`defineOptions()` after `init()`) of the views
 * handlers and plugins that the node wizard uses, as JSON. Run on a standard
 * site with an `article` node type (read-only):
 *
 *   drush --uri=http://vui-scratch php:script plugin_defaults.php
 *
 * The Rupal wizard merges these like `DisplayPluginBase::mergeDefaults()`
 * (`mergeHandler()`, `mergePlugin()`).
 */

use Drupal\views\Views;

$view = Views::getView('content');
$view->setDisplay('default');
$display = $view->display_handler;
$out = ['handlers' => [], 'plugins' => []];
$handlers = [
  'field' => [['node_field_data', 'title', 'field']],
  'sort' => [
    ['node_field_data', 'created', 'date'],
    ['node_field_data', 'title', 'standard'],
  ],
];
foreach ($handlers as $type => $list) {
  foreach ($list as [$table, $field, $plugin_id]) {
    $options = ['id' => $field, 'table' => $table, 'field' => $field, 'plugin_id' => $plugin_id];
    $handler = Views::handlerManager($type)->getHandler($options);
    $handler->init($view, $display, $options);
    $out['handlers']["$type:$table.$field"] = $handler->options;
  }
}
$plugins = [
  'pager' => ['none', 'some', 'mini', 'full'],
  'exposed_form' => ['basic'],
  'query' => ['views_query'],
  'access' => ['perm', 'none'],
  'cache' => ['tag', 'none'],
  'row' => ['entity:node', 'fields', 'node_rss'],
  'style' => ['default', 'html_list', 'table', 'grid', 'grid_responsive', 'rss'],
];
foreach ($plugins as $type => $ids) {
  foreach ($ids as $id) {
    $plugin = Views::pluginManager($type)->createInstance($id);
    $empty = [];
    $plugin->init($view, $display, $empty);
    $out['plugins']["$type:$id"] = $plugin->options;
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION), "\n";
