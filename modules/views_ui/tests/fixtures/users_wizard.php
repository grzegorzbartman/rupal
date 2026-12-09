<?php

/**
 * @file
 * The `users` wizard of PHP (the default wizard of a site without node):
 * dumps the option defaults of its handlers and plugins (like
 * plugin_defaults.php) and saves the wizard's views of the cases below.
 * Run on a SCRATCH site with views_ui (it saves views; remove them after
 * `drush config:get`):
 *
 *   drush --uri=http://<scratch> php:script users_wizard.php > users_wizard.json
 *   drush --uri=http://<scratch> config:get views.view.uw_<case>
 */

use Drupal\Core\Form\FormState;
use Drupal\views\Views;

$out = ['handlers' => [], 'plugins' => [], 'form' => []];
// A throwaway view of the users base table to init the handlers on.
$tmp = \Drupal\views\Entity\View::create(['id' => 'uw_tmp', 'base_table' => 'users_field_data']);
$exec = $tmp->getExecutable();
$exec->setDisplay('default');
$display = $exec->display_handler;
$handlers = [
  'field' => [['users_field_data', 'name', 'field']],
  'sort' => [['users_field_data', 'created', 'date']],
];
foreach ($handlers as $type => $list) {
  foreach ($list as [$table, $field, $plugin_id]) {
    $options = ['id' => $field, 'table' => $table, 'field' => $field, 'plugin_id' => $plugin_id];
    $handler = Views::handlerManager($type)->getHandler($options);
    $handler->init($exec, $display, $options);
    $out['handlers']["$type:$table.$field"] = $handler->options;
  }
}
foreach (['row' => ['entity:user', 'rss_fields']] as $type => $ids) {
  foreach ($ids as $id) {
    $plugin = Views::pluginManager($type)->createInstance($id);
    $empty = [];
    $plugin->init($exec, $display, $empty);
    $out['plugins']["$type:$id"] = $plugin->options;
  }
}

$wizard = \Drupal::service('plugin.manager.views.wizard')->createInstance('users');
// The wizard's form parts (the "sorted by" options, the row options).
$form = [];
$fs = new FormState();
$fs->setValue(['show', 'wizard_key'], 'users');
$form = $wizard->buildForm($form, $fs);
$out['form']['sort'] = array_map('strval', $form['displays']['show']['sort']['#options'] ?? []);
$out['form']['sort_default'] = $form['displays']['show']['sort']['#default_value'] ?? NULL;
$out['form']['has_type'] = isset($form['displays']['show']['type']);
$out['form']['page_row'] = array_map('strval', $form['displays']['page']['options']['style']['row_plugin']['#options'] ?? []);
$out['form']['page_row_default'] = $form['displays']['page']['options']['style']['row_plugin']['#default_value'] ?? NULL;
$out['form']['block_row_default'] = $form['displays']['block']['options']['style']['row_plugin']['#default_value'] ?? NULL;
$out['form']['feed_row'] = array_map('strval', $form['displays']['page']['options']['feed_properties']['row_plugin']['#options'] ?? []);

$cases = [
  // Fields row, mini pager, newest first.
  'uw_page' => [
    'show' => ['wizard_key' => 'users', 'sort' => 'created:DESC'],
    'page' => [
      'create' => 1, 'title' => 'Users UW', 'path' => 'uw-page',
      'style' => ['style_plugin' => 'default', 'row_plugin' => 'fields'],
      'items_per_page' => '10', 'pager' => 1, 'link' => 0, 'feed' => 0,
    ],
    'block' => ['create' => 0],
  ],
  // User entity rows in an HTML list, a block with a table, unsorted.
  'uw_mixed' => [
    'show' => ['wizard_key' => 'users', 'sort' => 'none'],
    'page' => [
      'create' => 1, 'title' => 'Members UW', 'path' => 'uw-mixed',
      'style' => ['style_plugin' => 'html_list', 'row_plugin' => 'entity:user'],
      'items_per_page' => '5', 'pager' => 0, 'link' => 0, 'feed' => 0,
    ],
    'block' => [
      'create' => 1, 'title' => 'Members block UW',
      'style' => ['style_plugin' => 'table'],
      'items_per_page' => '5', 'pager' => 0,
    ],
  ],
];
foreach ($cases as $id => $values) {
  $form_state = new FormState();
  $form_state->setValues($values + ['id' => $id, 'label' => ucfirst(str_replace('_', ' ', $id)), 'description' => '']);
  $form = [];
  $errors = $wizard->validateView($form, $form_state);
  if ($errors) {
    $out['errors'][$id] = json_encode($errors);
    continue;
  }
  $view = $wizard->createView($form, $form_state);
  $view->save();
  $out['saved'][] = $id;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION), "\n";
