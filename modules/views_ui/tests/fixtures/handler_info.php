<?php

/**
 * @file
 * Dumps the views handlers whose options forms the Views UI port builds,
 * as JSON. Run on a standard site with an
 * `article` node type (read-only):
 *
 *   drush --uri=http://<scratch> php:script handler_info.php > handler_info.json
 *
 * For each handler type and every field of the tables below that offers it:
 * the plugin ID, `$handler->options` after `init()` on the `content` view's
 * `page_1` display (a table style) with the item {id, table, field,
 * plugin_id} (top-level keys that differ from the plugin's `defaults`, the
 * options of its first handler without id, table, field and plugin_id), and
 * the facts its options form reads:
 * - fields (`EntityField`): the field type, columns, `multiple`; per field
 *   type the formatter options (`getOptions()`), per formatter its default
 *   settings;
 * - filters: `operatorOptions()`, the value options of `InOperator`
 *   filters, `always_multiple`/`always_required`/`no_operator`;
 * - arguments: `validate type`, the argument default and validator plugins.
 * Per plugin ID: the option definitions (`defineOptions()`, `contains`
 * trees).
 */

use Drupal\views\Views;

$view = Views::getView('content');
$view->setDisplay('page_1');
$view->initStyle();
$display = $view->display_handler;
$data = Views::viewsData();
$define = function ($plugin) {
  return \Closure::bind(fn() => $this->defineOptions(), $plugin, get_class($plugin))();
};
$prop = function ($plugin, $name) {
  return \Closure::bind(fn() => $this->{$name} ?? NULL, $plugin, get_class($plugin))();
};
$definitions = function (array $tree) use (&$definitions) {
  $out = [];
  foreach ($tree as $key => $info) {
    $out[$key] = isset($info['contains']) ? $definitions($info['contains']) : TRUE;
  }
  return $out;
};
$strings = function ($options) {
  $out = [];
  foreach ($options as $k => $v) {
    $out[$k] = is_array($v) ? array_map('strval', $v) : (string) $v;
  }
  return $out;
};
$tables = ['node_field_data', 'users_field_data', 'views'];
$types = ['field', 'filter', 'argument', 'sort', 'relationship', 'area'];
$out = ['defaults' => [], 'definitions' => [], 'handlers' => [], 'formatters' => [], 'formatter_settings' => []];
foreach ($tables as $table) {
  foreach ($data->get($table) as $field => $info) {
    if (!is_array($info) || $field === 'table') {
      continue;
    }
    foreach ($types as $type) {
      if (empty($info[$type]['id'])) {
        continue;
      }
      $item = ['id' => $field, 'table' => $table, 'field' => $field, 'plugin_id' => $info[$type]['id']];
      try {
        $handler = Views::handlerManager($type)->getHandler($item);
        $handler->init($view, $display, $item);
      }
      catch (\Throwable $e) {
        continue;
      }
      $plugin_id = $handler->getPluginId();
      $options = $handler->options;
      unset($options['id'], $options['table'], $options['field'], $options['plugin_id']);
      if (!isset($out['defaults'][$type][$plugin_id])) {
        $out['defaults'][$type][$plugin_id] = $options;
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
        $formatters = \Drupal::service('plugin.manager.field.formatter');
        $entry['field_type'] = $definition->getType();
        $entry['columns'] = array_keys($definition->getColumns());
        $entry['multiple'] = (bool) $prop($handler, 'multiple');
        $field_type = $definition->getType();
        if (!isset($out['formatters'][$field_type])) {
          $out['formatters'][$field_type] = $strings($formatters->getOptions($field_type));
          foreach (array_keys($out['formatters'][$field_type]) as $f) {
            $out['formatter_settings'][$f] = $formatters->getDefaultSettings($f);
          }
        }
      }
      if ($type === 'filter') {
        $entry['operators'] = $strings($handler->operatorOptions());
        if ($handler instanceof \Drupal\views\Plugin\views\filter\InOperator) {
          $entry['value_options'] = $strings($handler->getValueOptions() ?? []);
        }
        $entry['always_multiple'] = (bool) $prop($handler, 'alwaysMultiple');
        $entry['always_required'] = (bool) $prop($handler, 'always_required');
        $entry['no_operator'] = (bool) $prop($handler, 'no_operator');
      }
      if ($type === 'argument') {
        $entry['validate_type'] = $handler->definition['validate type'] ?? NULL;
      }
      $out['handlers'][$type][$table . '.' . $field] = $entry;
      if (!isset($out['definitions'][$type][$plugin_id])) {
        $out['definitions'][$type][$plugin_id] = $definitions($define($handler));
      }
    }
  }
}
foreach (['argument_default', 'argument_validator'] as $plugin_type) {
  foreach (Views::pluginManager($plugin_type)->getDefinitions() as $id => $def) {
    $entry = ['id' => $id, 'title' => (string) ($def['title'] ?? ''), 'no_ui' => !empty($def['no_ui']), 'type' => $def['type'] ?? NULL];
    $out['plugins'][$plugin_type][] = $entry;
  }
}
$out['roles'] = array_map(fn($r) => $r->label(), \Drupal\user\Entity\Role::loadMultiple());
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION), "\n";
