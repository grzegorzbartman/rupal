<?php

/**
 * @file
 * Golden data of workspaces' read alterations on the scratch site of query_parity.sh, in Live and in the
 * `stage` workspace:
 * - entity_queries: for each case of cases.json (next to this file when
 *   copied) the SQL of the compiled select (as relationship_query/golden.php
 *   captures it), its arguments, and the result IDs or the count;
 * - alias: the SQL of `WorkspacesAliasRepository::getBaseQuery()` with the
 *   fields of a lookup, and `lookupBySystemPath()`/`lookupByAlias()` results;
 * - menu: `MenuLinkTree::load('main')` (all links, and enabled links only):
 *   plugin ID, title, enabled, route and parameters of each element.
 *
 * Read-only. Never on `db`.
 */

use Drupal\Core\Menu\MenuTreeParameters;

function rupal_wsq_apply($query, $group, array $conditions) {
  foreach ($conditions as $c) {
    if (isset($c['or']) || isset($c['and'])) {
      $g = isset($c['or']) ? $query->orConditionGroup() : $query->andConditionGroup();
      rupal_wsq_apply($query, $g, $c['or'] ?? $c['and']);
      $group->condition($g);
    }
    elseif (isset($c['exists'])) {
      $group->exists($c['exists']);
    }
    elseif (isset($c['notExists'])) {
      $group->notExists($c['notExists']);
    }
    else {
      $group->condition($c[0], $c[1], $c[2] ?? NULL);
    }
  }
}

$cases = json_decode(file_get_contents(__DIR__ . '/cases.json'), TRUE);
\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));
$manager = \Drupal::service('workspaces.manager');

$run = function (string $ws_name) use ($cases) {
  $out = ['entity_queries' => [], 'alias' => [], 'menu' => []];
  foreach ($cases['cases'] as $case) {
    $row = ['name' => "$ws_name-" . $case['name']];
    try {
      $query = \Drupal::entityQuery($case['entity_type'])->accessCheck(FALSE);
      rupal_wsq_apply($query, $query, $case['conditions']);
      foreach ($case['sort'] as [$field, $direction]) {
        $query->sort($field, $direction);
      }
      if (isset($case['range'])) {
        $query->range($case['range'][0], $case['range'][1]);
      }
      if (!empty($case['count'])) {
        $query->count();
      }
      $sql = \Closure::bind(function () {
        $clone = clone $this;
        $clone->alter()->prepare()->compile()->addSort()->finish();
        $args = [];
        foreach ($clone->sqlQuery->getArguments() as $k => $v) {
          $args[$k] = (string) $v;
        }
        return [(string) $clone->sqlQuery, $args];
      }, $query, get_class($query))();
      $row['sql'] = $sql[0];
      $row['args'] = (object) $sql[1];
      if (!empty($case['count'])) {
        $row['count'] = (int) $query->execute();
      }
      else {
        $row['ids'] = array_map('intval', array_values($query->execute()));
      }
    }
    catch (\Throwable $e) {
      $row['error'] = get_class($e) . ': ' . $e->getMessage();
    }
    $out['entity_queries'][] = $row;
  }

  // The alias repository.
  $repository = \Drupal::service('path_alias.repository');
  $base = \Closure::bind(function () {
    return $this->getBaseQuery();
  }, $repository, get_class($repository))();
  $base->fields('base_table', ['id', 'path', 'alias', 'langcode']);
  $out['alias']['base_sql'] = (string) $base;
  $args = [];
  foreach ($base->getArguments() as $k => $v) {
    $args[$k] = (string) $v;
  }
  $out['alias']['base_args'] = (object) $args;
  foreach (['/node/1', '/node/2', '/node/3', '/node/4'] as $path) {
    $r = $repository->lookupBySystemPath($path, 'en');
    $out['alias']['by_path'][$path] = $r ? $r['alias'] : NULL;
  }
  foreach (['/wsq-alpha', '/wsq-alpha-stage', '/wsq-gamma', '/wsq-delta'] as $alias) {
    $r = $repository->lookupByAlias($alias, 'en');
    $out['alias']['by_alias'][$alias] = $r ? $r['path'] : NULL;
  }

  // The menu tree.
  $tree = \Drupal::menuTree();
  foreach (['all' => FALSE, 'enabled' => TRUE] as $key => $only_enabled) {
    $parameters = new MenuTreeParameters();
    if ($only_enabled) {
      $parameters->onlyEnabledLinks();
    }
    $items = [];
    foreach ($tree->load('main', $parameters) as $element) {
      $link = $element->link;
      $items[] = [
        'id' => $link->getPluginId(),
        'title' => (string) $link->getTitle(),
        'enabled' => (bool) $link->isEnabled(),
        'route_name' => $link->getRouteName(),
        'route_parameters' => (object) $link->getRouteParameters(),
      ];
    }
    $out['menu'][$key] = $items;
  }
  return $out;
};

\Drupal::cache('menu')->deleteAll();
$result = ['live' => $run('live')];
$result['stage'] = $manager->executeInWorkspace('stage', fn () => $run('stage'));
echo json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
