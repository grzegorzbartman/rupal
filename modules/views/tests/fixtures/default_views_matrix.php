<?php

/**
 * @file
 * Golden data of the default views of Phase 6.4: the `files` view (`/admin/content/files`, aggregation with
 * `SUM(file_usage.count)`, and the usage page `/admin/content/files/usage/{fid}`).
 *
 * Same loop as query_matrix.php (read-only: rolled-back transaction, cache
 * plugin `none` in memory). Usage:
 *   docker cp default_views_matrix.php ddev-rupal-ref-web:/tmp/views-default-matrix.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush php:script /tmp/views-default-matrix.php > default_views_matrix.json
 */

use Drupal\Core\Form\FormState;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;
use Drupal\views\Views;
use Symfony\Component\HttpFoundation\Request;

$cases = [];
foreach ([
  'files-default' => [],
  'files-filename' => ['filename' => 's3'],
  'files-filename-words' => ['filename' => 'spike "s3 sp" png'],
  'files-filemime' => ['filemime' => 'image'],
  'files-status-1' => ['status' => '1'],
  'files-status-0' => ['status' => '0'],
  'files-status-bogus' => ['status' => '7'],
  'files-order-filename' => ['order' => 'filename', 'sort' => 'asc'],
  'files-order-filesize-desc' => ['order' => 'filesize', 'sort' => 'desc'],
  'files-order-created' => ['order' => 'created', 'sort' => 'asc'],
  'files-order-filemime' => ['order' => 'filemime', 'sort' => 'desc'],
  'files-order-count' => ['order' => 'count', 'sort' => 'desc'],
  'files-page-1' => ['page' => '1'],
] as $name => $query) {
  $cases[] = ['name' => $name, 'view' => 'files', 'display' => 'page_1', 'uid' => 1, 'path' => '/admin/content/files', 'query' => $query, 'items_per_page' => NULL];
}
foreach ([
  'files-usage-1' => [[], '1'],
  'files-usage-1-order-type' => [['order' => 'type', 'sort' => 'desc'], '1'],
  'files-usage-1-order-entity-label' => [['order' => 'entity_label', 'sort' => 'desc'], '1'],
  'files-usage-1-page-1' => [['page' => '1'], '1'],
  'files-usage-999' => [[], '999'],
] as $name => [$query, $fid]) {
  $cases[] = ['name' => $name, 'view' => 'files', 'display' => 'page_2', 'uid' => 1, 'path' => "/admin/content/files/usage/$fid", 'query' => $query, 'items_per_page' => NULL, 'args' => [$fid]];
}
$cases[] = ['name' => 'files-usage-1-ipp2-page1', 'view' => 'files', 'display' => 'page_2', 'uid' => 1, 'path' => '/admin/content/files/usage/1', 'query' => ['page' => '1'], 'items_per_page' => 2, 'args' => ['1']];

$db = \Drupal::database();
$switcher = \Drupal::service('account_switcher');
$stack = \Drupal::requestStack();
$out = [];
foreach ($cases as $case) {
  $txn = $db->startTransaction();
  try {
    // FormState::$anyErrors is static: an invalid exposed input of one case
    // would stop the exposed form of every later case.
    \Closure::bind(static function () {
      static::$anyErrors = FALSE;
    }, NULL, FormState::class)();
    $switcher->switchTo($case['uid'] ? User::load($case['uid']) : new AnonymousUserSession());
    $request = Request::create($case['path'], 'GET', $case['query']);
    $request->setSession(\Drupal::request()->getSession());
    $stack->push($request);
    if (!empty($case['yaml'])) {
      $values = \Drupal\Core\Serialization\Yaml::decode(file_get_contents($case['yaml']));
      $view = \Drupal::service('views.executable')->get(\Drupal::entityTypeManager()->getStorage('view')->create($values));
    }
    else {
      $view = Views::getView($case['view']);
    }
    $view->setRequest($request);
    $view->setDisplay($case['display']);
    $view->display_handler->setOption('cache', ['type' => 'none', 'options' => []]);
    if (!empty($case['args'])) {
      $view->setArguments($case['args']);
    }
    if ($case['items_per_page'] !== NULL) {
      $view->setItemsPerPage($case['items_per_page']);
    }
    // A disabled view (promoted_content) runs like the Views UI preview.
    // Its feed display would attach to the page and needs its route, which a
    // disabled view does not have: switch the feed off in memory.
    $view->live_preview = !$view->storage->status();
    if ($view->live_preview && $view->displayHandlers->has('feed_1')) {
      $view->displayHandlers->get('feed_1')->setOption('enabled', FALSE);
    }
    $view->preExecute();
    $view->execute();
    $q = $view->build_info['query'];
    $cq = $view->build_info['count_query'];
    // The pager render array and its HTML (FullPager::render()).
    $pager_build = NULL;
    $pager_html = NULL;
    if (empty($view->build_info['abort']) && $view->pager && $view->pager->usePager()) {
      \Drupal\Component\Utility\Html::resetSeenIds();
      $pager_build = $view->pager->render($view->exposed_raw_input ?? NULL);
      $copy = $pager_build;
      $pager_html = (string) \Drupal::service('renderer')->renderInIsolation($copy);
    }
    $row_ids = [];
    foreach ($view->result as $row) {
      $row_ids[] = (int) $row->{$view->storage->get('base_field')};
    }
    $out[] = [
      'name' => $case['name'],
      'view' => $case['view'],
      'display' => $case['display'],
      'uid' => $case['uid'],
      'query' => (object) $case['query'],
      'items_per_page' => $case['items_per_page'],
      'sql' => is_object($q) ? (string) $q : NULL,
      'args' => is_object($q) ? (object) $q->arguments() : NULL,
      'count_sql' => is_object($cq) ? (string) $cq : NULL,
      'count_args' => is_object($cq) ? (object) $cq->arguments() : NULL,
      'view_args' => $case['args'] ?? [],
      'abort' => !empty($view->build_info['abort']),
      'fail' => !empty($view->build_info['fail']),
      'row_ids' => $row_ids,
      'raw_rows' => array_map(fn($r) => array_filter(get_object_vars($r), 'is_scalar'), $view->result),
      'total_rows' => $view->total_rows,
      'current_page' => $view->getCurrentPage(),
      'exposed_input' => (object) $view->getExposedInput(),
      'pager_build' => $pager_build,
      'pager_html' => $pager_html,
    ];
    $stack->pop();
    $switcher->switchBack();
  }
  finally {
    $txn->rollBack();
    unset($txn);
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
