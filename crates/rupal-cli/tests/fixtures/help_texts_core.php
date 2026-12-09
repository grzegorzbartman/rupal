<?php

/**
 * @file
 * PHP's `hook_help()` texts of the core modules without a Rupal crate:
 * breakpoint, dynamic_page_cache, field,
 * mysql, options, page_cache, path, pgsql, sqlite, text. Run by
 * `drush php:script` on a `standard` scratch site (`help_texts_core.sh`);
 * the output is `help_texts_core.json` (test `help_texts_golden` of
 * rupal-cli).
 *
 * Each `#[Hook('help')]` method is called on its hook class with the route
 * match of `help.page`, as user 1, in the admin theme (field renders its
 * module list with the admin theme's `item_list` template). pgsql and
 * sqlite are not installed on the MySQL scratch site: their hook class
 * files are loaded directly. `modules` is the site's module list (field's
 * text lists the enabled field plugin providers).
 */

use Drupal\Core\Render\RenderContext;
use Drupal\Core\Routing\RouteMatch;
use Drupal\user\Entity\User;

$hooks = [
  'breakpoint' => \Drupal\breakpoint\Hook\BreakpointHooks::class,
  'dynamic_page_cache' => \Drupal\dynamic_page_cache\Hook\DynamicPageCacheHooks::class,
  'field' => \Drupal\field\Hook\FieldHooks::class,
  'mysql' => \Drupal\mysql\Hook\MysqlHooks::class,
  'options' => \Drupal\options\Hook\OptionsHooks::class,
  'page_cache' => \Drupal\page_cache\Hook\PageCacheHooks::class,
  'path' => \Drupal\path\Hook\PathHooks::class,
  'pgsql' => \Drupal\pgsql\Hook\PgsqlHooks::class,
  'sqlite' => \Drupal\sqlite\Hook\SqliteHooks::class,
  'text' => \Drupal\text\Hook\TextHooks::class,
];
foreach (['pgsql' => 'PgsqlHooks', 'sqlite' => 'SqliteHooks'] as $module => $short) {
  require_once DRUPAL_ROOT . "/core/modules/$module/src/Hook/$short.php";
}
\Drupal::currentUser()->setAccount(User::load(1));
$admin_theme = \Drupal::config('system.theme')->get('admin');
\Drupal::theme()->setActiveTheme(\Drupal::service('theme.initialization')->initTheme($admin_theme));
$provider = \Drupal::service('router.route_provider');
$route_match = new RouteMatch('help.page', $provider->getRouteByName('help.page'));
$modules = array_keys(\Drupal::moduleHandler()->getModuleList());
sort($modules);
$out = ['modules' => $modules, 'texts' => []];
foreach ($hooks as $module => $class) {
  $hook = \Drupal::classResolver($class);
  $name = "help.page.$module";
  $text = \Drupal::service('renderer')->executeInRenderContext(new RenderContext(), fn() => $hook->help($name, $route_match));
  $out['texts'][$module] = $text === NULL ? NULL : (string) $text;
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
