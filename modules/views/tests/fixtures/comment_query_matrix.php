<?php

/**
 * @file
 * Golden data of the comment admin view (`views.view.comment`): the same loop as query_matrix.php, run on the
 * comment scratch site (docs/guides/modules/comment.md, "Scratch site",
 * after parity/journeys/comment/seed.py and seed_admin.py: four comments with
 * distinct `changed` times, one unapproved). Cases whose name ends with
 * `-ties` sort by a column with equal values: the test compares their row
 * IDs as a set.
 *
 * Usage:
 *   docker cp comment_query_matrix.php ddev-rupal-ref-web:/tmp/views-comment-matrix.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://cmt4-scratch php:script /tmp/views-comment-matrix.php \
 *     > comment_query_matrix.json
 */

use Drupal\Core\Form\FormState;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;
use Drupal\views\Views;
use Symfony\Component\HttpFoundation\Request;

$cases = [];
foreach ([
  'published-default' => [],
  'published-subject' => ['subject' => 'admin'],
  'published-author-visitor' => ['author_name' => 'visit'],
  'published-author-admin' => ['author_name' => 'admin'],
  'published-subject-and-author' => ['subject' => 'Admin', 'author_name' => 'adm'],
  'published-langcode' => ['langcode' => 'en'],
  'published-order-subject-asc' => ['order' => 'subject', 'sort' => 'asc'],
  'published-order-uid-desc-ties' => ['order' => 'uid', 'sort' => 'desc'],
  'published-order-changed-asc' => ['order' => 'changed', 'sort' => 'asc'],
  'published-order-entity-id' => ['order' => 'entity_id'],
  'published-page-1' => ['page' => '1'],
] as $name => $query) {
  $cases[] = ['name' => $name, 'view' => 'comment', 'display' => 'page_published', 'uid' => 1, 'path' => '/admin/content/comment', 'query' => $query, 'items_per_page' => NULL];
}
foreach ([
  'approval-default' => [],
  'approval-subject' => ['subject' => 'queued'],
  'approval-author' => ['author_name' => 'guest'],
  'approval-order-subject-desc' => ['order' => 'subject', 'sort' => 'desc'],
] as $name => $query) {
  $cases[] = ['name' => $name, 'view' => 'comment', 'display' => 'page_unapproved', 'uid' => 1, 'path' => '/admin/content/comment/approval', 'query' => $query, 'items_per_page' => NULL];
}
$cases[] = ['name' => 'published-ipp1-page1', 'view' => 'comment', 'display' => 'page_published', 'uid' => 1, 'path' => '/admin/content/comment', 'query' => ['page' => '1'], 'items_per_page' => 1];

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
