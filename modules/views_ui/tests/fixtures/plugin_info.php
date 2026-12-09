<?php

/**
 * @file
 * Dumps the views plugins that the display option forms list and build
 * (`Views::fetchPluginNames()`, `usesOptions()`, `defineOptions()` after
 * `init()`), as JSON. Run on a standard site (read-only):
 *
 *   drush --uri=http://<scratch> php:script plugin_info.php > plugin_info.json
 *
 * For each plugin type: the definitions in `getDefinitions()` order (`id`,
 * `title`, `display_types`, `base`, `no_ui`), and for the plugins that
 * `init()` on the `content` view's `page_1` display: `uses_options`, the
 * `options` and the option definitions (`defineOptions()`, `contains` trees).
 */

use Drupal\views\Views;

$view = Views::getView('content');
$view->setDisplay('page_1');
$display = $view->display_handler;
$define = function ($plugin) {
  return \Closure::bind(fn() => $this->defineOptions(), $plugin, get_class($plugin))();
};
$definitions = function (array $tree) use (&$definitions) {
  $out = [];
  foreach ($tree as $key => $info) {
    if (isset($info['contains'])) {
      $out[$key] = ['contains' => $definitions($info['contains'])];
    }
    else {
      $out[$key] = array_key_exists('default', $info) ? ['default' => $info['default']] : [];
    }
  }
  return $out;
};
$out = [];
foreach (['access', 'cache', 'exposed_form', 'pager', 'query', 'row', 'style', 'display'] as $type) {
  $manager = Views::pluginManager($type);
  foreach ($manager->getDefinitions() as $id => $def) {
    $entry = [
      'id' => $id,
      'title' => (string) ($def['title'] ?? ''),
      'display_types' => $def['display_types'] ?? NULL,
      'base' => $def['base'] ?? NULL,
      'no_ui' => !empty($def['no_ui']),
    ];
    if ($type !== 'display') {
      try {
        $plugin = $manager->createInstance($id);
        $empty = [];
        $plugin->init($view, $display, $empty);
        $entry['uses_options'] = $plugin->usesOptions();
        $entry['options'] = $plugin->options;
        $entry['definition'] = $definitions($define($plugin));
      }
      catch (\Throwable $e) {
        $entry['error'] = get_class($e);
      }
    }
    $out[$type][] = $entry;
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION), "\n";
