<?php

/**
 * @file
 * Golden data of PagerManager + PagerPreprocess::preprocessPager()
 * (crates/rupal-page/tests/pager.rs). Read-only on the reference site.
 *
 * Usage: drush php:script pager.php -- <out.json>
 */

use Drupal\Core\Pager\PagerManager;
use Drupal\Core\Pager\PagerParameters;
use Drupal\Core\Pager\PagerPreprocess;
use Symfony\Component\HttpFoundation\Request;

$out = $extra[0] ?? '/tmp/pager.json';
$cases = [];
foreach ([
  [100, 10, '', 9, 0], [100, 10, 'page=3', 9, 0], [100, 10, 'page=9', 9, 0],
  [100, 10, 'page=99', 9, 0], [100, 10, 'page=-2', 9, 0], [5, 10, '', 9, 0],
  [1000, 10, 'page=50', 9, 0], [1000, 10, 'page=50', 5, 0], [1000, 10, 'page=50&x=y', 9, 0],
  [30, 10, 'page=1,2', 9, 1], [30, 7, 'page=2', 4, 0], [95, 10, 'page=8&sort=asc', 9, 0],
] as [$total, $limit, $query, $quantity, $element]) {
  $request = Request::create('/admin/content' . ($query !== '' ? "?$query" : ''));
  $stack = \Drupal::requestStack();
  $stack->push($request);
  $manager = new PagerManager(new PagerParameters($stack));
  if ($element == 1) {
    $manager->createPager($total, $limit, 0);
  }
  $pager = $manager->createPager($total, $limit, $element);
  $vars = ['pager' => ['#element' => $element, '#parameters' => [], '#quantity' => $quantity, '#route_name' => '<none>', '#tags' => []]];
  (new PagerPreprocess($manager, $stack))->preprocessPager($vars);
  $items = [];
  foreach ($vars['items'] ?? [] as $k => $item) {
    if ($k === 'pages') {
      foreach ($item as $n => $p) {
        $items['pages'][$n] = ['href' => $p['href'], 'attributes' => (string) $p['attributes']];
      }
    }
    else {
      $items[$k] = ['href' => $item['href']];
    }
  }
  $cases[] = [
    'total' => $total, 'limit' => $limit, 'query' => $query, 'quantity' => $quantity, 'element' => $element,
    'current_page' => $pager->getCurrentPage(), 'total_pages' => $pager->getTotalPages(),
    'items' => $items, 'current' => $vars['current'] ?? NULL, 'ellipses' => $vars['ellipses'] ?? [],
  ];
  $stack->pop();
}
file_put_contents($out, json_encode($cases, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
echo "wrote $out\n";
