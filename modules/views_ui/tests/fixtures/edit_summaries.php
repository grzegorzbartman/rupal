<?php

/**
 * @file
 * Dumps what the Views UI edit page shows for each display of the default
 * views: the display plugin's optionsSummary() (categories and options) and
 * for each handler its admin label and summary (ViewEditForm::getFormBucket()).
 *
 * Run on a scratch site of the standard profile (never on the shared site):
 *   drush --uri=http://<scratch> php:script edit_summaries.php > edit_summaries.json
 */

use Drupal\views\Views;

$out = [];
foreach (['content', 'files', 'promoted_content', 'taxonomy_term', 'user_admin_people', 'block_content', 'watchdog'] as $id) {
  $view = Views::getView($id);
  if (!$view) {
    continue;
  }
  $view->initDisplay();
  foreach (array_keys($view->storage->get('display')) as $display_id) {
    $view->setDisplay($display_id);
    $view->initStyle();
    $display = $view->display_handler;
    $categories = [];
    $options = [];
    $display->optionsSummary($categories, $options);
    $opts = [];
    foreach ($options as $key => $option) {
      $o = [];
      foreach (['category', 'title', 'value', 'setting', 'desc'] as $k) {
        if (isset($option[$k])) {
          $o[$k] = (string) $option[$k];
        }
      }
      if (!empty($option['links'])) {
        $o['links'] = array_map('strval', $option['links']);
      }
      $o['defaulted'] = !empty($display->options['defaults'][$key]);
      $o['overridden'] = !$o['defaulted'] && !$display->isDefaultDisplay() && (bool) $display->defaultableSections($key);
      $opts[$key] = $o;
    }
    $cats = [];
    foreach ($categories as $key => $c) {
      $cats[$key] = ['title' => (string) ($c['title'] ?? ''), 'column' => $c['column'] ?? NULL];
    }
    $handlers = [];
    foreach (['field', 'filter', 'sort', 'header', 'footer', 'empty', 'relationship', 'argument'] as $type) {
      $types = $view->getHandlerTypes();
      foreach ($display->getOption($types[$type]['plural']) as $hid => $item) {
        $handler = $display->getHandler($type, $hid);
        $h = [
          'broken' => $handler->broken(),
          'label' => (string) $handler->adminLabel(TRUE),
          'summary' => (string) $handler->adminSummary(),
          'extra' => $handler->hasExtraOptions(),
        ];
        $handlers[$type][$hid] = $h;
      }
      $handlers[$type . ':defaulted'] = $display->isDefaulted($types[$type]['plural']);
    }
    $out[$id][$display_id] = [
      'categories' => $cats,
      'options' => $opts,
      'handlers' => $handlers,
      'uses_fields' => $view->style_plugin && $view->style_plugin->usesFields(),
      'uses_areas' => $display->usesAreas(),
      'enabled' => $display->isEnabled(),
      'has_path' => $display->hasPath(),
      'path' => $display->hasPath() ? $display->getPath() : NULL,
    ];
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
