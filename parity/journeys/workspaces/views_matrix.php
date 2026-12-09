<?php

/**
 * @file
 * Golden data of the workspaces views alteration (`ViewsOperations::viewsQueryAlter()`): the `content` and
 * `promoted_content` views (page_1) and the in-memory `rupal_fields` view
 * (modules/views/tests/fixtures: dedicated field tables) as admin, in Live and in the `stage`
 * workspace of the scratch site of views_parity.sh. For each case: the SQL
 * after execute (`(string) $view->build_info['query']`), its arguments, the
 * count query, the result row IDs and the label of each row's entity.
 *
 * Read-only: each case runs in a transaction that is rolled back, with the
 * view's cache plugin set to `none` in memory (like
 * modules/views/tests/fixtures/query_matrix.php).
 */

use Drupal\Core\Form\FormState;
use Drupal\user\Entity\User;
use Drupal\views\Views;
use Symfony\Component\HttpFoundation\Request;

$cases = [];
foreach (['live' => NULL, 'stage' => 'stage'] as $ws_name => $ws) {
  foreach ([
    'content' => ['content', 'page_1', '/admin/content', []],
    'content-title' => ['content', 'page_1', '/admin/content', ['title' => 'Beta']],
    'content-status' => ['content', 'page_1', '/admin/content', ['status' => '1']],
    'content-order-title' => ['content', 'page_1', '/admin/content', ['order' => 'title', 'sort' => 'asc']],
    'frontpage' => ['promoted_content', 'page_1', '/node', []],
    'fields' => ['rupal_fields', 'default', '/', []],
  ] as $name => [$view_id, $display, $path, $query]) {
    $cases[] = ['name' => "$ws_name-$name", 'workspace' => $ws, 'view' => $view_id, 'display' => $display, 'path' => $path, 'query' => $query];
  }
}

$db = \Drupal::database();
$switcher = \Drupal::service('account_switcher');
$stack = \Drupal::requestStack();
$manager = \Drupal::service('workspaces.manager');
$out = [];
foreach ($cases as $case) {
  $run = function () use ($case, $db, $switcher, $stack) {
    $txn = $db->startTransaction();
    try {
      \Closure::bind(static function () {
        static::$anyErrors = FALSE;
      }, NULL, FormState::class)();
      $switcher->switchTo(User::load(1));
      $request = Request::create($case['path'], 'GET', $case['query']);
      $request->setSession(\Drupal::request()->getSession());
      $stack->push($request);
      if ($case['view'] === 'rupal_fields') {
        $values = \Drupal\Core\Serialization\Yaml::decode(file_get_contents(__DIR__ . '/views.view.rupal_fields.yml'));
        $view = \Drupal::service('views.executable')->get(\Drupal::entityTypeManager()->getStorage('view')->create($values));
      }
      else {
        $view = Views::getView($case['view']);
      }
      $view->setRequest($request);
      $view->setDisplay($case['display']);
      $view->display_handler->setOption('cache', ['type' => 'none', 'options' => []]);
      $view->preExecute();
      $view->execute();
      $q = $view->build_info['query'];
      $cq = $view->build_info['count_query'];
      $rows = [];
      foreach ($view->result as $row) {
        $rows[] = [(int) $row->nid, $row->_entity ? $row->_entity->label() : NULL, $row->_entity ? (int) $row->_entity->getRevisionId() : NULL];
      }
      $stack->pop();
      $switcher->switchBack();
      return [
        'name' => $case['name'],
        'workspace' => $case['workspace'],
        'view' => $case['view'],
        'display' => $case['display'],
        'query' => (object) $case['query'],
        'sql' => (string) $q,
        'args' => (object) $q->arguments(),
        'count_sql' => (string) $cq,
        'count_args' => (object) $cq->arguments(),
        'rows' => $rows,
        'total_rows' => $view->total_rows,
      ];
    }
    finally {
      $txn->rollBack();
      unset($txn);
    }
  };
  $out[] = $case['workspace'] ? $manager->executeInWorkspace($case['workspace'], $run) : $run();
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
