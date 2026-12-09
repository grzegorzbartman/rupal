<?php

/**
 * @file
 * The REST export scratch site: three nodes with
 * fixed timestamps and the views of PHP's wizards with "Provide a REST
 * export" (`WizardPluginBase::restExportDisplayOptions()`), plus a copy
 * with the `formats` and `auth` options. Run with Drush on the scratch
 * site only (scratch.sh); idempotent for the nodes, it re-creates the
 * views.
 */

use Drupal\Core\Form\FormState;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;
use Drupal\views\Entity\View;

\Drupal::service('account_switcher')->switchTo(User::load(1));

// Drupal 12's `standard` ships no node types: `article` and `page` with a
// body field.
foreach (['article' => 'Article', 'page' => 'Basic page'] as $type => $name) {
  if (!NodeType::load($type)) {
    NodeType::create(['type' => $type, 'name' => $name])->save();
  }
  if (!FieldStorageConfig::loadByName('node', 'body')) {
    FieldStorageConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'type' => 'text_long'])->save();
  }
  if (!FieldConfig::loadByName('node', $type, 'body')) {
    FieldConfig::create(['field_name' => 'body', 'entity_type' => 'node', 'bundle' => $type, 'label' => 'Body'])->save();
  }
}

if (!Node::load(1)) {
  $nodes = [
    ['article', 'First REST article', 'Body <strong>one</strong>.', 1796100000],
    ['page', 'A REST page', 'Page body.', 1796110000],
    ['article', 'Second REST article', 'Body two & more.', 1796120000],
  ];
  foreach ($nodes as [$type, $title, $body, $time]) {
    $node = Node::create([
      'type' => $type,
      'title' => $title,
      'uid' => 1,
      'status' => 1,
      'created' => $time,
      'changed' => $time,
      'body' => ['value' => $body, 'format' => 'basic_html'],
    ]);
    $node->setChangedTime($time);
    $node->save();
  }
}

$wizards = \Drupal::service('plugin.manager.views.wizard');
$cases = [
  // A page and a REST export (the export overrides the page's options).
  'vr_both' => ['node', [
    'show' => ['wizard_key' => 'node', 'type' => 'article', 'sort' => 'node_field_data-created:DESC'],
    'page' => [
      'create' => 1, 'title' => 'Articles VR', 'path' => 'vr-both',
      'style' => ['style_plugin' => 'default', 'row_plugin' => 'titles_linked'],
      'items_per_page' => '10', 'pager' => 1, 'link' => 0, 'feed' => 0,
    ],
    'block' => ['create' => 0],
    'rest_export' => ['create' => 1, 'path' => 'vr-both/rest'],
  ]],
  // Only a REST export: its options become the defaults.
  'vr_rest' => ['node', [
    'show' => ['wizard_key' => 'node', 'type' => 'all', 'sort' => 'node_field_data-title:ASC'],
    'page' => ['create' => 0],
    'block' => ['create' => 0],
    'rest_export' => ['create' => 1, 'path' => 'vr-rest'],
  ]],
  // A block and a REST export.
  'vr_block' => ['node', [
    'show' => ['wizard_key' => 'node', 'type' => 'all', 'sort' => 'node_field_data-created:DESC'],
    'page' => ['create' => 0],
    'block' => [
      'create' => 1, 'title' => 'Block VR',
      'style' => ['style_plugin' => 'html_list', 'row_plugin' => 'titles'],
      'items_per_page' => '5', 'pager' => 0,
    ],
    'rest_export' => ['create' => 1, 'path' => 'vr-block'],
  ]],
  // The users wizard with a page and a REST export.
  'vr_users' => ['users', [
    'show' => ['wizard_key' => 'users', 'sort' => 'created:DESC'],
    'page' => [
      'create' => 1, 'title' => 'Users VR', 'path' => 'vr-users',
      'style' => ['style_plugin' => 'default', 'row_plugin' => 'fields'],
      'items_per_page' => '10', 'pager' => 1, 'link' => 0, 'feed' => 0,
    ],
    'block' => ['create' => 0],
    'rest_export' => ['create' => 1, 'path' => 'vr-users/rest'],
  ]],
];
foreach ($cases as $id => [$wizard_id, $values]) {
  if ($existing = View::load($id)) {
    $existing->delete();
  }
  $wizard = $wizards->createInstance($wizard_id);
  $form_state = new FormState();
  $form_state->setValues($values + ['id' => $id, 'label' => ucfirst(str_replace('_', ' ', $id)), 'description' => '']);
  $form = [];
  $errors = $wizard->validateView($form, $form_state);
  if ($errors) {
    echo "$id: ", json_encode($errors), "\n";
    continue;
  }
  $view = $wizard->createView($form, $form_state);
  $view->save();
  echo "saved $id\n";
}

// The `formats` option of the serializer style and the `auth` option of
// the display (Views UI options, not the wizard): JSON only, cookie auth.
if ($existing = View::load('vr_json')) {
  $existing->delete();
}
$copy = View::load('vr_rest')->createDuplicate();
$copy->set('id', 'vr_json');
$copy->set('label', 'Vr json');
$displays = $copy->get('display');
$displays['rest_export_1']['display_options']['path'] = 'vr-json';
$displays['rest_export_1']['display_options']['auth'] = ['cookie'];
$displays['rest_export_1']['display_options']['style']['options']['formats'] = ['json' => 'json'];
$copy->set('display', $displays);
$copy->save();
echo "saved vr_json\n";
