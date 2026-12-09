<?php

/**
 * @file
 * Dumps the Views UI preview (`ViewUI::renderPreview()`) for tests/preview_golden.rs: for each case (view,
 * display, contextual filter values) the query the preview prints with
 * `views.settings:ui.show.sql_query.enabled` on (a settings override of
 * this run only, nothing is saved), the title and path rows, the base
 * field column of the rows that the printed query returns (run again
 * here: the executable's result after `renderPreview()` is empty for some
 * displays), and the view's config. Read-only; run as administrator on the
 * views plugins scratch site after parity/views-plugins/journey11.sh and
 * journey12.sh (their saved views):
 *
 *   drush --uri=http://<scratch> php:script preview.php > dump.json
 *
 * tests/fixtures/preview.json is the dump with each view config once
 * (`views`) and the cases without it (`cases`).
 */

use Drupal\user\Entity\User;
use Drupal\views_ui\ViewUI;

$GLOBALS['config']['views.settings']['ui']['show']['sql_query']['enabled'] = TRUE;
\Drupal::configFactory()->reset('views.settings');
\Drupal::service('account_switcher')->switchTo(User::load(1));

// [view, display, args].
$cases = [
  ['content', 'page_1', []],
  ['taxonomy_term', 'page_1', ['1']],
  ['vp_journey12', 'page_1', []],
  ['vp_journey12', 'page_1', ['1']],
  ['vp_journey12', 'page_1', ['1+4']],
  ['vp_journey11', 'page_1', []],
  ['vp_journey11', 'page_1', ['202612']],
  ['vp_journey11', 'page_1', ['202612', 'article']],
  ['vp_journey11', 'page_1', ['202612', 'article', 'A']],
  ['vp_journey11', 'page_1', ['202604']],
  ['vp_journey11', 'page_1', ['202604', 'article']],
  ['vp_journey11', 'page_1', ['202604', 'article', 'A']],
];

$text = function ($element) {
  return trim(strip_tags((string) \Drupal::service('renderer')->renderInIsolation($element)));
};
$out = [];
foreach ($cases as [$id, $display_id, $args]) {
  $storage = \Drupal::entityTypeManager()->getStorage('view')->load($id);
  $ui = new ViewUI($storage);
  $output = $ui->renderPreview($display_id, $args);
  $rows = [];
  foreach ($output['table']['#rows'] as $row) {
    $label = $text($row[0]['data']);
    $value = $row[1]['data'];
    $rows[$label] = isset($value['#context']['query']) ? $value['#context']['query'] : $text($value);
  }
  $base_field = $storage->get('base_field');
  $ids = [];
  foreach (\Drupal::database()->query($rows['Query']) as $record) {
    $ids[] = (int) $record->{$base_field};
  }
  $out[] = [
    'name' => $id . ':' . $display_id . ':' . implode('/', $args),
    'view' => $id,
    'display' => $display_id,
    'args' => $args,
    'rows' => $rows,
    'ids' => $ids,
    'config' => \Drupal::config('views.view.' . $id)->getRawData(),
  ];
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n";
