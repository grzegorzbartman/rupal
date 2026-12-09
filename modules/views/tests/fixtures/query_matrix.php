<?php

/**
 * @file
 * Golden data for the Views query builder.
 *
 * Runs each case of the matrix through `Views::getView()->execute()` and
 * prints the generated SQL (`(string) $view->build_info['query']` after
 * execute: alters and range applied), its arguments, the count query and
 * the result row IDs as JSON.
 *
 * Read-only: each case runs in a transaction that is rolled back in
 * `finally`, and the view's cache plugin is set to `none`
 * in memory, so no `cache_data` row is written.
 *
 * Usage:
 *   docker cp query_matrix.php ddev-rupal-ref-web:/tmp/views-query-matrix.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush php:script /tmp/views-query-matrix.php > query_matrix.json
 */

use Drupal\Core\Form\FormState;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;
use Drupal\views\Views;
use Symfony\Component\HttpFoundation\Request;

$cases = [];
$content = function (string $name, array $query, ?int $ipp = NULL) use (&$cases) {
  $cases[] = ['name' => $name, 'view' => 'content', 'display' => 'page_1', 'uid' => 1, 'path' => '/admin/content', 'query' => $query, 'items_per_page' => $ipp];
};
$content('default', []);
$content('title-rust', ['title' => 'Rust']);
$content('title-php-lower', ['title' => 'php']);
$content('title-node-3', ['title' => 'node 3']);
$content('title-like-escape', ['title' => '50%_x']);
$content('title-empty-all', ['title' => '', 'type' => 'All', 'status' => 'All', 'langcode' => 'All']);
$content('type-article', ['type' => 'article']);
$content('type-unknown', ['type' => 'page']);
$content('status-published', ['status' => '1']);
$content('status-unpublished', ['status' => '2']);
$content('status-bogus', ['status' => '7']);
$content('langcode-en', ['langcode' => 'en']);
$content('order-title-asc', ['order' => 'title', 'sort' => 'asc']);
$content('order-title-desc', ['order' => 'title', 'sort' => 'desc']);
$content('order-type', ['order' => 'type']);
$content('order-status-desc', ['order' => 'status', 'sort' => 'desc']);
$content('order-changed-asc', ['order' => 'changed', 'sort' => 'asc']);
$content('order-name', ['order' => 'name', 'sort' => 'desc']);
$content('order-bogus', ['order' => 'bogus']);
$content('order-sort-bogus', ['order' => 'title', 'sort' => 'up']);
$content('page-1-of-1', ['page' => '1']);
$content('ipp2-page0', [], 2);
$content('ipp2-page1', ['page' => '1'], 2);
$content('ipp2-page2-title-desc', ['page' => '2', 'order' => 'title', 'sort' => 'desc'], 2);
$content('ipp2-page9-clamped', ['page' => '9'], 2);
$content('ipp2-page-negative', ['page' => '-1'], 2);
$content('ipp2-rust-published-title', ['title' => 'Rust', 'status' => '1', 'type' => 'article', 'order' => 'title', 'sort' => 'asc', 'page' => '1'], 2);
$content('ipp1-page3-pager', ['page' => '3'], 1);
$content('ipp1-page5-last', ['page' => '5'], 1);
$content('ipp1-title-rust-page2', ['title' => 'Rust', 'page' => '2', 'order' => 'title', 'sort' => 'asc'], 1);
$cases[] = ['name' => 'promoted-anonymous', 'view' => 'promoted_content', 'display' => 'page_1', 'uid' => 0, 'path' => '/node', 'query' => [], 'items_per_page' => NULL];
$cases[] = ['name' => 'promoted-admin-page1', 'view' => 'promoted_content', 'display' => 'page_1', 'uid' => 1, 'path' => '/node', 'query' => ['page' => '1'], 'items_per_page' => NULL];
// Configurable field data: a view that exists only in memory.
$cases[] = ['name' => 'fields-in-memory', 'view' => 'rupal_fields', 'yaml' => '/tmp/views.view.rupal_fields.yml', 'display' => 'default', 'uid' => 1, 'path' => '/', 'query' => [], 'items_per_page' => NULL];
// Taxonomy: the term page and feed with the term ID argument.
foreach (['1', '2', '3', '999'] as $tid) {
  $cases[] = ['name' => "taxonomy-term-$tid", 'view' => 'taxonomy_term', 'display' => 'page_1', 'uid' => 0, 'path' => "/taxonomy/term/$tid", 'query' => [], 'items_per_page' => NULL, 'args' => [$tid]];
}
$cases[] = ['name' => 'taxonomy-term-3-page1-admin', 'view' => 'taxonomy_term', 'display' => 'page_1', 'uid' => 1, 'path' => '/taxonomy/term/3', 'query' => ['page' => '1'], 'items_per_page' => 2, 'args' => ['3']];
$cases[] = ['name' => 'taxonomy-feed-3', 'view' => 'taxonomy_term', 'display' => 'feed_1', 'uid' => 0, 'path' => '/taxonomy/term/3/feed', 'query' => [], 'items_per_page' => NULL, 'args' => ['3']];
// The block_content view (/admin/content/block).
foreach ([
  'block-content-default' => [],
  'block-content-info' => ['info' => 'foot'],
  'block-content-type' => ['type' => 'basic'],
  'block-content-order-info' => ['order' => 'info', 'sort' => 'asc'],
] as $name => $query) {
  $cases[] = ['name' => $name, 'view' => 'block_content', 'display' => 'page_1', 'uid' => 1, 'path' => '/admin/content/block', 'query' => $query, 'items_per_page' => NULL];
}
// A view made by the Views UI node wizard (modules/views_ui/tests/fixtures).
$cases[] = ['name' => 'wizard-articles', 'view' => 'vui_articles', 'yaml' => '/tmp/views.view.vui_articles.yml', 'display' => 'page_1', 'uid' => 0, 'path' => '/vui-articles', 'query' => [], 'items_per_page' => NULL];
$cases[] = ['name' => 'wizard-articles-page1', 'view' => 'vui_articles', 'yaml' => '/tmp/views.view.vui_articles.yml', 'display' => 'page_1', 'uid' => 1, 'path' => '/vui-articles', 'query' => ['page' => '1'], 'items_per_page' => 2];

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
