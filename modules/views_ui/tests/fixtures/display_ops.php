<?php

/**
 * @file
 * Dumps the Views UI display operations and display sections as JSON for tests/display_ops_golden.rs: "Add
 * Feed" (`ViewExecutable::newDisplay('feed')`, `Feed::newDisplay()`),
 * "Duplicate as <type>" (`View::duplicateDisplayAsType()`), the display
 * plugins' option definitions (`defineOptions()`, `contains` trees) and the
 * attachment and machine name sections (`buildOptionsForm()`,
 * `validateOptionsForm()`, `submitOptionsForm()`), and the config a save of
 * each operation writes. Run on a standard scratch site (never on the shared
 * site); it saves and deletes the views `vui_ops_*`:
 *
 *   drush --uri=http://<scratch> php:script display_ops.php > display_ops.json
 *
 * Markup is {"$markup": text}.
 */

use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Form\FormState;
use Drupal\views\Entity\View;
use Drupal\views\Views;
use Drupal\views_ui\ViewUI;

function rupal_plain($v) {
  if (is_array($v)) {
    $out = [];
    foreach ($v as $k => $c) {
      $out[$k] = rupal_plain($c);
    }
    return $out;
  }
  if ($v instanceof MarkupInterface) {
    return ['$markup' => (string) $v];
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

/**
 * A copy of a stored view under a new ID, wrapped like the Views UI does.
 */
function rupal_ui_copy(string $id, string $new_id): ViewUI {
  $view = View::load($id)->createDuplicate();
  $view->set('id', $new_id);
  $view->set('label', $new_id);
  return new ViewUI($view);
}

$out = ['definitions' => [], 'ops' => [], 'sections' => [], 'views' => []];

foreach (['content', 'promoted_content', 'user_admin_people', 'taxonomy_term'] as $id) {
  $out['views'][$id] = \Drupal::config("views.view.$id")->getRawData();
}

// The option definitions of each display plugin, on two base tables.
foreach (['content', 'user_admin_people'] as $id) {
  $ui = rupal_ui_copy($id, 'vui_ops_defs');
  $executable = $ui->getExecutable();
  foreach (['attachment', 'block', 'embed', 'entity_reference', 'feed', 'page'] as $type) {
    $display = $executable->newDisplay($type);
    $define = \Closure::bind(fn() => $this->defineOptions(), $display, get_class($display));
    $out['definitions'][$id][$type] = $definitions($define());
  }
}

// [case, view, operation, source display, display type].
$ops = [
  ['add-feed-content', 'content', 'add', NULL, 'feed'],
  ['add-feed-users', 'user_admin_people', 'add', NULL, 'feed'],
  ['add-feed-term', 'taxonomy_term', 'add', NULL, 'feed'],
  ['add-feed-promoted', 'promoted_content', 'add', NULL, 'feed'],
  ['dup-content-page-attachment', 'content', 'duplicate_as', 'page_1', 'attachment'],
  ['dup-content-page-block', 'content', 'duplicate_as', 'page_1', 'block'],
  ['dup-content-page-embed', 'content', 'duplicate_as', 'page_1', 'embed'],
  ['dup-content-page-feed', 'content', 'duplicate_as', 'page_1', 'feed'],
  ['dup-promoted-feed-page', 'promoted_content', 'duplicate_as', 'feed_1', 'page'],
  ['dup-promoted-feed-block', 'promoted_content', 'duplicate_as', 'feed_1', 'block'],
  ['dup-promoted-page-attachment', 'promoted_content', 'duplicate_as', 'page_1', 'attachment'],
  ['dup-promoted-page-feed', 'promoted_content', 'duplicate_as', 'page_1', 'feed'],
  ['dup-term-page-block', 'taxonomy_term', 'duplicate_as', 'page_1', 'block'],
  ['dup-term-feed-attachment', 'taxonomy_term', 'duplicate_as', 'feed_1', 'attachment'],
  ['dup-users-page-block', 'user_admin_people', 'duplicate_as', 'page_1', 'block'],
];
$n = 0;
foreach ($ops as [$case, $id, $op, $source, $type]) {
  $new = 'vui_ops_' . $n++;
  $ui = rupal_ui_copy($id, $new);
  // ViewEditForm: the executable of the edit form (its display set).
  $executable = $ui->getExecutable();
  $executable->setDisplay($source ?? 'default');
  if ($op === 'add') {
    $display = $executable->newDisplay($type);
    $new_id = $display->display['id'];
  }
  else {
    $new_id = $ui->duplicateDisplayAsType($source, $type);
  }
  // A copy without the references of the display handlers (the save
  // below adds `cache_metadata` through them).
  $displays = json_decode(json_encode($ui->get('display')), TRUE);
  $ui->save();
  $saved = \Drupal::config("views.view.$new")->getRawData();
  $out['ops'][$case] = [
    'view' => $id,
    'op' => $op,
    'source' => $source,
    'type' => $type,
    'new_id' => $new_id,
    'display' => rupal_plain($displays[$new_id]),
    'saved_display' => $saved['display'][$new_id] ?? NULL,
    'saved_dependencies' => $saved['dependencies'] ?? NULL,
  ];
  View::load($new)->delete();
}

// The sections: a copy of `promoted_content` with an attachment (display IDs
// page_1, feed_1, attachment_1).
// [case, display, section, submitted values or NULL (build only)].
$sections = [
  ['att-displays', 'attachment_1', 'displays', ['displays' => ['default' => 0, 'page_1' => 'page_1', 'feed_1' => 0]]],
  ['att-position', 'attachment_1', 'attachment_position', ['attachment_position' => 'after']],
  ['att-inherit_arguments', 'attachment_1', 'inherit_arguments', ['inherit_arguments' => 0]],
  ['att-inherit_exposed_filters', 'attachment_1', 'inherit_exposed_filters', ['inherit_exposed_filters' => 1]],
  ['att-inherit_pager', 'attachment_1', 'inherit_pager', ['inherit_pager' => 1]],
  ['att-render_pager', 'attachment_1', 'render_pager', ['render_pager' => 1]],
  ['id-page', 'page_1', 'display_id', ['display_id' => 'page_front']],
  ['id-attachment', 'attachment_1', 'display_id', ['display_id' => 'attachment_x']],
  ['id-invalid', 'page_1', 'display_id', ['display_id' => 'Page 1']],
  ['id-taken', 'page_1', 'display_id', ['display_id' => 'feed_1']],
  ['id-same', 'page_1', 'display_id', ['display_id' => 'page_1']],
];
foreach ($sections as [$case, $display_id, $section, $values]) {
  $ui = rupal_ui_copy('promoted_content', 'vui_ops_sections');
  $executable = $ui->getExecutable();
  $executable->newDisplay('attachment');
  $ui->set('display', $ui->get('display'));
  $executable->setDisplay($display_id);
  $display = $executable->display_handler;
  $form_state = (new FormState())->set('section', $section)->set('view', $ui)->set('display_id', $display_id);
  $form = [];
  $display->buildOptionsForm($form, $form_state);
  // The displays before the section (the same in every case).
  $out['sections_storage'] = rupal_plain($ui->get('display'));
  $entry = [
    'display' => $display_id,
    'section' => $section,
    'form' => rupal_plain($form),
  ];
  if ($values !== NULL) {
    $form_state->setValues($values);
    // FormBuilder's #parents of the top-level elements (setError()).
    foreach ($form as $k => &$element) {
      if (is_array($element) && $k[0] !== '#') {
        $element['#parents'] = [$k];
      }
    }
    unset($element);
    $display->validateOptionsForm($form, $form_state);
    $entry['errors'] = rupal_plain($form_state->getErrors());
    if (!$form_state->getErrors()) {
      $display->submitOptionsForm($form, $form_state);
    }
    $entry['values'] = $values;
    $entry['after'] = rupal_plain($ui->get('display')[$display_id]);
  }
  $out['sections'][$case] = $entry;
}


// The edit page's summaries of attachment displays (the format of
// edit_summaries.php): a saved copy of `promoted_content` with two
// attachments, one with its options set.
$ui = rupal_ui_copy('promoted_content', 'vui_ops_attach');
$executable = $ui->getExecutable();
$attachment = $executable->newDisplay('attachment');
$attachment->setOption('displays', ['page_1' => 'page_1']);
$attachment->setOption('attachment_position', 'both');
$attachment->setOption('inherit_pager', TRUE);
$attachment->setOption('render_pager', TRUE);
$attachment->setOption('inherit_exposed_filters', TRUE);
$executable->newDisplay('attachment');
$ui->save();
$out['attach_view'] = \Drupal::config('views.view.vui_ops_attach')->getRawData();
$view = Views::getView('vui_ops_attach');
$view->initDisplay();
foreach (['attachment_1', 'attachment_2'] as $display_id) {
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
    $out['attach_summaries'][$display_id] = [
      'categories' => $cats,
      'options' => $opts,
      'handlers' => $handlers,
      'uses_fields' => $view->style_plugin && $view->style_plugin->usesFields(),
    ];
}
View::load('vui_ops_attach')->delete();

print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n";
