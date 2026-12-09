<?php

/**
 * @file
 * Golden data of the default views on the default views
 * scratch site (parity/default-views/scratch.sh, `vd-scratch`): the
 * `moderated_content` view of content_moderation (`/admin/content/moderated`:
 * the revision base table, `latest_translation_affected_revision`,
 * `moderation_state_filter`, the moderation state click sort) and the
 * `comments_recent` block (the `node` relationship of comments).
 *
 * Same loop as default_views_matrix.php (read-only: rolled-back transaction,
 * cache plugin `none` in memory). Usage:
 *   docker cp moderated_matrix.php ddev-rupal-ref-web:/tmp/views-moderated-matrix.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://vd-scratch php:script /tmp/views-moderated-matrix.php > moderated_matrix.json
 */

use Drupal\Core\Form\FormState;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;
use Drupal\views\Views;
use Symfony\Component\HttpFoundation\Request;

$cases = [];
foreach ([
  'moderated-default' => [],
  'moderated-draft' => ['moderation_state' => 'editorial-draft'],
  'moderated-archived' => ['moderation_state' => 'editorial-archived', 'title' => '', 'type' => 'All', 'langcode' => 'All'],
  'moderated-published-illegal' => ['moderation_state' => 'editorial-published'],
  'moderated-title-type' => ['title' => 'new draft', 'type' => 'article'],
  'moderated-order-title' => ['order' => 'title', 'sort' => 'asc'],
  'moderated-order-moderation-state' => ['order' => 'moderation_state', 'sort' => 'desc'],
  'moderated-order-type-ties' => ['order' => 'type', 'sort' => 'asc'],
  'moderated-all-order-changed' => ['moderation_state' => 'All', 'order' => 'changed', 'sort' => 'asc'],
  'moderated-page-1' => ['page' => '1'],
] as $name => $query) {
  $cases[] = ['name' => $name, 'view' => 'moderated_content', 'display' => 'moderated_content', 'uid' => 1, 'path' => '/admin/content/moderated', 'query' => $query, 'items_per_page' => NULL];
}
$cases[] = ['name' => 'moderated-ipp2-page1', 'view' => 'moderated_content', 'display' => 'moderated_content', 'uid' => 1, 'path' => '/admin/content/moderated', 'query' => ['page' => '1'], 'items_per_page' => 2];
$cases[] = ['name' => 'comments-recent', 'view' => 'comments_recent', 'display' => 'block_1', 'uid' => 0, 'path' => '/node/1', 'query' => [], 'items_per_page' => NULL];
$cases[] = ['name' => 'comments-recent-admin', 'view' => 'comments_recent', 'display' => 'block_1', 'uid' => 1, 'path' => '/node/1', 'query' => [], 'items_per_page' => NULL];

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
