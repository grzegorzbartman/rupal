<?php

/**
 * @file
 * Golden data of the menu system (crates/rupal-menu, docs/guides/menu.md).
 *
 * Read-only on the reference site: it reads menu_tree, plugin definitions,
 * local tasks, local actions and breadcrumbs as uid 1 (account switcher,
 * switched back at the end). Run with generate.sh.
 *
 * Usage: drush php:script generate.php -- <out.json>
 */

use Drupal\Core\Menu\MenuTreeParameters;
use Drupal\Core\Routing\RouteMatch;
use Drupal\Core\StringTranslation\TranslatableMarkup;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Session\Session;
use Symfony\Component\HttpFoundation\Session\Storage\MockArraySessionStorage;

$out = $extra[0] ?? '/tmp/menu.json';

/** A value as JSON: markup objects as {"__markup": string, "context"?}. */
function menu_json($v) {
  if ($v instanceof TranslatableMarkup) {
    $o = ['__translatable' => $v->getUntranslatedString()];
    if ($v->getOption('context') !== NULL) {
      $o['context'] = $v->getOption('context');
    }
    return $o;
  }
  if (is_object($v)) {
    return ['__object' => get_class($v)];
  }
  if (is_array($v)) {
    $r = [];
    foreach ($v as $k => $x) {
      $r[$k] = menu_json($x);
    }
    return $r;
  }
  return $v;
}

$data = [];
$data['modules'] = [];
foreach (\Drupal::moduleHandler()->getModuleList() as $name => $ext) {
  $data['modules'][] = ['name' => $name, 'path' => $ext->getPath()];
}
$data['node_types'] = [];
foreach (\Drupal::entityTypeManager()->getStorage('node_type')->loadMultiple() as $t) {
  $data['node_types'][] = ['id' => $t->id(), 'label' => $t->label(), 'weight' => (int) ($t->get('weight') ?? 0)];
}
$data['default_theme'] = \Drupal::config('system.theme')->get('default');
$data['front'] = \Drupal::config('system.site')->get('page.front');
$data['themes'] = [];
foreach (\Drupal::service('theme_handler')->listInfo() as $name => $t) {
  $data['themes'][] = ['name' => $name, 'label' => $t->info['name'], 'hidden' => !empty($t->info['hidden']), 'has_ui' => \Drupal::service('theme_handler')->hasUi($name)];
}

// 1. menu_tree rows, the materialized path as plugin IDs.
$rows = \Drupal::database()->select('menu_tree', 't')->fields('t')->orderBy('mlid')->execute()->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative);
$ids = [];
foreach ($rows as $r) {
  $ids[$r['mlid']] = $r['id'];
}
$data['menu_tree'] = [];
foreach ($rows as $r) {
  $path = [];
  for ($i = 1; $i <= 9; $i++) {
    if ($r["p$i"]) {
      $path[] = $ids[$r["p$i"]] ?? ('?' . $r["p$i"]);
    }
  }
  $r['path'] = $path;
  foreach (['route_parameters', 'title', 'description', 'options', 'metadata'] as $k) {
    $r[$k] = $r[$k] === NULL ? NULL : bin2hex($r[$k]);
  }
  $data['menu_tree'][] = $r;
}

// 2. Menu link definitions (after alters and processDefinition).
$manager = \Drupal::service('plugin.manager.menu.link');
$defs = (fn() => $this->getDefinitions())->call($manager);
$data['menu_link_definitions'] = menu_json($defs);
$data['static_overrides'] = \Drupal::config('core.menu.static_menu_link_overrides')->get('definitions') ?? [];

// 3. Local task and action definitions.
$tasks = \Drupal::service('plugin.manager.menu.local_task');
$data['local_task_definitions'] = menu_json($tasks->getDefinitions());
$actions = \Drupal::service('plugin.manager.menu.local_action');
$data['local_action_definitions'] = menu_json($actions->getDefinitions());

// 4. Per path, as uid 1: route, local tasks (levels 0, 1), local actions, breadcrumb.
$switcher = \Drupal::service('account_switcher');
$switcher->switchTo(User::load(1));
$paths = [
  '/admin', '/admin/index', '/admin/structure', '/admin/config', '/admin/content',
  '/admin/people', '/admin/people/permissions', '/admin/people/roles', '/admin/people/create',
  '/admin/structure/types', '/admin/structure/types/manage/article',
  '/admin/structure/types/manage/article/fields', '/admin/structure/types/manage/article/display',
  '/admin/structure/block', '/admin/structure/block/list/stark', '/admin/structure/menu',
  '/admin/structure/menu/manage/main', '/admin/structure/taxonomy', '/admin/structure/views',
  '/admin/appearance', '/admin/appearance/settings', '/admin/appearance/settings/default_admin',
  '/admin/modules', '/admin/modules/uninstall', '/admin/reports', '/admin/reports/dblog',
  '/admin/reports/status', '/admin/config/system/site-information',
  '/admin/config/development/performance', '/admin/config/people/accounts',
  '/admin/config/people/accounts/fields', '/admin/config/content/formats',
  '/admin/config/media/image-styles', '/admin/config/regional/date-time', '/admin/help',
  '/user/1', '/user/1/edit', '/node/1', '/node/1/edit', '/node/1/revisions', '/node/add',
  '/node/add/article', '/user/login', '/user/password', '/filter/tips', '/search',
  '/admin/structure/display-modes', '/admin/structure/display-modes/view',
  '/admin/config/system/cron', '/admin/config/development/logging',
];
$router = \Drupal::service('router.no_access_checks');
$stack = \Drupal::requestStack();
$context = \Drupal::service('router.request_context');
$current = \Drupal::service('current_route_match');
$data['paths'] = [];
foreach ($paths as $path) {
  $request = Request::create($path);
  $request->setSession(new Session(new MockArraySessionStorage()));
  $item = ["path" => $path];
  try {
    $attrs = $router->matchRequest($request);
  }
  catch (\Exception $e) {
    $item['exception'] = get_class($e);
    $data['paths'][] = $item;
    continue;
  }
  $request->attributes->add($attrs);
  $stack->push($request);
  $context->fromRequest($request);
  $current->resetRouteMatch();
  $route_name = $attrs['_route'];
  $item['route'] = $route_name;
  $item['raw'] = $request->attributes->get('_raw_variables') ? $request->attributes->get('_raw_variables')->all() : [];
  // Fresh local task manager for each path (it keeps per-route data).
  $tasks = \Drupal::service('plugin.manager.menu.local_task');
  (fn() => $this->taskData = [])->call($tasks);
  (fn() => $this->instances = [])->call($tasks);
  foreach ([0, 1] as $level) {
    $t = $tasks->getLocalTasks($route_name, $level);
    $list = [];
    foreach ($t['tabs'] as $id => $tab) {
      $list[] = [
        'id' => $id,
        'title' => (string) $tab['#link']['title'],
        'url' => $tab['#link']['url']->toString(),
        'route' => $tab['#link']['url']->getRouteName(),
        'active' => (bool) $tab['#active'],
        'weight' => $tab['#weight'],
        'access' => $tab['#access']->isAllowed(),
      ];
    }
    $item['tasks'][$level] = $list;
  }
  $build = $actions->getActionsForRoute($route_name);
  $list = [];
  foreach (\Drupal\Core\Render\Element::children($build) as $id) {
    $a = $build[$id];
    $list[] = [
      'id' => $id,
      'title' => (string) $a['#link']['title'],
      'url' => $a['#link']['url']->toString(),
      'access' => $a['#access']->isAllowed(),
      'weight' => $a['#weight'],
    ];
  }
  $item['actions'] = $list;
  $crumbs = [];
  try {
  $breadcrumb = \Drupal::service('breadcrumb')->build($current);
  foreach ($breadcrumb->getLinks() as $link) {
    $crumbs[] = ['text' => (string) (is_array($link->getText()) ? \Drupal::service('renderer')->renderInIsolation($link->getText()) : $link->getText()), 'url' => $link->getUrl()->toString()];
  }
  $item['breadcrumb'] = $crumbs;
  }
  catch (\Exception $e) {
    $item['breadcrumb_exception'] = get_class($e) . ': ' . $e->getMessage();
  }
  $title = \Drupal::service('title_resolver')->getTitle($request, $request->attributes->get('_route_object'));
  $item['title'] = is_array($title) ? (string) \Drupal::service('renderer')->renderInIsolation($title) : (string) $title;
  $data['paths'][] = $item;
  $stack->pop();
}

// 5. Rendered menus (no active trail: request on /node/1: no menu link has its route).
$request = Request::create('/node/1');
$request->setSession(new Session(new MockArraySessionStorage()));
$request->attributes->add($router->matchRequest($request));
$stack->push($request);
$context->fromRequest($request);
$current->resetRouteMatch();
$tree = \Drupal::service('menu.link_tree');
$renderer = \Drupal::service('renderer');
$data['menus'] = [];
foreach (['admin', 'main', 'account', 'tools', 'footer', 'content'] as $menu) {
  foreach ([NULL, 1, 2] as $depth) {
    $p = new MenuTreeParameters();
    $p->onlyEnabledLinks();
    if ($depth) {
      $p->setMaxDepth($depth);
    }
    $t = $tree->load($menu, $p);
    try {
    $t = $tree->transform($t, [
      ['callable' => 'menu.default_tree_manipulators:checkAccess'],
      ['callable' => 'menu.default_tree_manipulators:generateIndexAndSort'],
    ]);
    $b = $tree->build($t);
    $html = (string) $renderer->renderInIsolation($b);
    $data['menus'][] = [
      'menu' => $menu,
      'depth' => $depth,
      'count' => count($t),
      'html' => $html,
      'cache' => $b['#cache'] ?? NULL,
    ];
    }
    catch (\Throwable $e) {
      fwrite(STDERR, "menu $menu: " . $e->getMessage() . "\n" . $e->getTraceAsString() . "\n");
      throw $e;
    }
  }
}
// 6. Admin blocks (SystemManager::getAdminBlock) for admin links.
$sm = \Drupal::service('system.manager');
$data['admin_blocks'] = [];
foreach (['system.admin', 'system.admin_structure', 'system.admin_config', 'system.admin_config_system', 'system.admin_reports'] as $id) {
  $link = $manager->createInstance($id);
  $content = $sm->getAdminBlock($link);
  $list = [];
  foreach ($content as $key => $c) {
    $list[] = ['key' => $key, 'title' => (string) $c['title'], 'description' => (string) $c['description'], 'url' => $c['url']->toString()];
  }
  $data['admin_blocks'][$id] = $list;
}
$stack->pop();
$switcher->switchBack();

file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE));
echo "wrote $out\n";
