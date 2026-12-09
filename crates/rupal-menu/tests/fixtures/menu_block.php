<?php

/**
 * @file
 * Golden data of `SystemMenuBlock` (system_menu_block:<menu>) on the
 * reference site: per request path and block configuration the block's
 * cache contexts and tags, the built render array (items with title, URL,
 * flags) and the HTML of `renderInIsolation()` (active theme of drush: the
 * default theme). Read-only: no configuration or entity is saved.
 *
 * Usage (copy the script into the DDEV project):
 *   cp menu_block.php /home/dev/rupal-ref/fix-menu-block.php
 *   su - dev -c "cd ~/rupal-ref && ddev drush php:script fix-menu-block.php" > menu_block.json
 */

use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Session\Session;
use Symfony\Component\HttpFoundation\Session\Storage\MockArraySessionStorage;

function menu_block_items(array $items): array {
  $out = [];
  foreach ($items as $id => $item) {
    $out[] = [
      'id' => $id,
      'title' => (string) $item['title'],
      'url' => $item['url']->toString(),
      'is_expanded' => $item['is_expanded'],
      'is_collapsed' => $item['is_collapsed'],
      'in_active_trail' => $item['in_active_trail'],
      'below' => menu_block_items($item['below']),
    ];
  }
  return $out;
}

$router = \Drupal::service('router.no_access_checks');
$stack = \Drupal::requestStack();
$context = \Drupal::service('router.request_context');
$current = \Drupal::service('current_route_match');
$renderer = \Drupal::service('renderer');
$manager = \Drupal::service('plugin.manager.block');
$configs = [
  'default' => [],
  'depth_1' => ['depth' => 1],
  'expand_all' => ['expand_all_items' => TRUE],
  'ignore_trail' => ['depth' => 1, 'ignore_active_trail' => TRUE],
  'level_2' => ['level' => 2],
];
$out = ['theme' => \Drupal::theme()->getActiveTheme()->getName(), 'cases' => []];
foreach (['/node/1', '/', '/user'] as $path) {
  $request = Request::create($path);
  $request->setSession(new Session(new MockArraySessionStorage()));
  $request->attributes->add($router->matchRequest($request));
  $stack->push($request);
  $context->fromRequest($request);
  $current->resetRouteMatch();
  \Drupal::service('menu.active_trail')->clear();
  // PathMatcher caches isFrontPage() for the request: reset it per path.
  (fn() => $this->isCurrentFrontPage = NULL)->call(\Drupal::service('path.matcher'));
  $is_front = \Drupal::service('path.matcher')->isFrontPage();
  $raw = $request->attributes->get('_raw_variables') ? $request->attributes->get('_raw_variables')->all() : [];
  foreach (['main', 'account', 'footer'] as $menu) {
    foreach ($configs as $name => $config) {
      $block = $manager->createInstance('system_menu_block:' . $menu, $config);
      $build = $block->build();
      $case = [
        'path' => $path,
        'route' => $request->attributes->get('_route'),
        'raw_parameters' => $raw,
        'is_front' => $is_front,
        'menu' => $menu,
        'config' => $name,
        'configuration' => $block->getConfiguration(),
        'contexts' => $block->getCacheContexts(),
        'tags' => $block->getCacheTags(),
        'build_cache' => $build['#cache'] ?? NULL,
        'theme_hook' => $build['#theme'] ?? NULL,
        'items' => isset($build['#items']) ? menu_block_items($build['#items']) : NULL,
      ];
      $case['html'] = (string) $renderer->renderInIsolation($build);
      $out['cases'][] = $case;
    }
  }
  $stack->pop();
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
