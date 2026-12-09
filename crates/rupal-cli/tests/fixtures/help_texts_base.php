<?php

/**
 * @file
 * PHP's `hook_help()` texts of the
 * `help.page.<module>` texts of config, field_ui, filter, image, language,
 * system, taxonomy and user, and their route texts without route
 * parameters. Run by `drush php:script` on a `standard` scratch site with
 * language, locale, content_translation, config_translation, views_ui,
 * field_ui and config enabled (`help_texts_base.sh`), as user 1 (`admin`)
 * and as the anonymous user (`anon`); the output is `help_texts_base.json`
 * (test `help_texts_golden` of rupal-cli). Each hook class is called
 * directly.
 */

use Drupal\Core\Render\RenderContext;
use Drupal\Core\Routing\RouteMatch;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;

$hooks = [
  'config' => \Drupal\config\Hook\ConfigHooks::class,
  'field_ui' => \Drupal\field_ui\Hook\FieldUiHooks::class,
  'filter' => \Drupal\filter\Hook\FilterHooks::class,
  'image' => \Drupal\image\Hook\ImageHooks::class,
  'language' => \Drupal\language\Hook\LanguageHooks::class,
  'system' => \Drupal\system\Hook\SystemHooks::class,
  'taxonomy' => \Drupal\taxonomy\Hook\TaxonomyHooks::class,
  'user' => \Drupal\user\Hook\UserHooks::class,
];
// The route texts that read no route parameter.
$routes = [
  'config' => ['config.sync', 'config.export_full', 'config.import_full', 'config.export_single', 'config.import_single'],
  'field_ui' => ['entity.field_storage_config.collection'],
  'filter' => ['filter.admin_overview', 'entity.filter_format.edit_form'],
  'image' => ['entity.image_style.collection'],
  'language' => [
    'entity.configurable_language.collection',
    'language.add',
    'language.negotiation',
    'language.negotiation_session',
    'language.negotiation_browser',
    'language.negotiation_selected',
    'language.content_settings_page',
  ],
  'system' => [
    'system.admin_index',
    'system.themes_page',
    'system.theme_settings',
    'system.modules_list',
    'system.modules_uninstall',
    'system.site_maintenance_mode',
    'system.status',
  ],
  'taxonomy' => ['entity.taxonomy_vocabulary.collection'],
  'user' => [
    'user.admin_create',
    'user.admin_permissions',
    'entity.user_role.collection',
    'entity.user.field_ui_fields',
    'entity.entity_form_display.user.default',
    'entity.entity_view_display.user.default',
  ],
];
$provider = \Drupal::service('router.route_provider');
$out = [];
foreach (['admin' => User::load(1), 'anon' => new AnonymousUserSession()] as $who => $account) {
  \Drupal::currentUser()->setAccount($account);
  foreach ($hooks as $module => $class) {
    $hook = \Drupal::classResolver($class);
    $names = array_merge(["help.page.$module"], $routes[$module] ?? []);
    foreach ($names as $name) {
      $route_name = str_starts_with($name, 'help.page.') ? 'help.page' : $name;
      $route_match = new RouteMatch($route_name, $provider->getRouteByName($route_name));
      $text = \Drupal::service('renderer')->executeInRenderContext(new RenderContext(), fn() => $hook->help($name, $route_match));
      $out[$who]["$module $name"] = $text === NULL ? NULL : (string) $text;
    }
  }
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
