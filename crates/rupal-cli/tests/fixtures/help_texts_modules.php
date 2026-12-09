<?php

/**
 * @file
 * PHP's `hook_help()` texts of the 21 module crates of run by `drush php:script` on a scratch site with the modules
 * enabled (`help_texts_modules.sh`); the output is
 * `help_texts_modules.json` (test `help_texts_golden` of rupal-cli).
 *
 * Each module's `#[Hook('help')]` method is called on its hook class (the
 * module handler would skip layout_builder's, which navigation removes),
 * with the route match of `help.page`, as user 1 (`admin`) and, for the
 * texts that depend on a permission, as the anonymous user (`anon`).
 */

use Drupal\Core\Render\RenderContext;
use Drupal\Core\Routing\RouteMatch;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\user\Entity\User;

$hooks = [
  'ckeditor5' => \Drupal\ckeditor5\Hook\Ckeditor5Hooks::class,
  'comment' => \Drupal\comment\Hook\CommentHooks::class,
  'content_moderation' => \Drupal\content_moderation\Hook\ContentModerationHooks::class,
  'content_translation' => \Drupal\content_translation\Hook\ContentTranslationHooks::class,
  'contextual' => \Drupal\contextual\Hook\ContextualHooks::class,
  'editor' => \Drupal\editor\Hook\EditorHooks::class,
  'file' => \Drupal\file\Hook\FileHooks::class,
  'jsonapi' => \Drupal\jsonapi\Hook\JsonapiHooks::class,
  'layout_builder' => \Drupal\layout_builder\Hook\LayoutBuilderHooks::class,
  'layout_discovery' => \Drupal\layout_discovery\Hook\LayoutDiscoveryHooks::class,
  'media' => \Drupal\media\Hook\MediaHooks::class,
  'media_library' => \Drupal\media_library\Hook\MediaLibraryHooks::class,
  'menu_link_content' => \Drupal\menu_link_content\Hook\MenuLinkContentHooks::class,
  'migrate' => \Drupal\migrate\Hook\MigrateHooks::class,
  'responsive_image' => \Drupal\responsive_image\Hook\ResponsiveImageHooks::class,
  'rest' => \Drupal\rest\Hook\RestHooks::class,
  'views' => \Drupal\views\Hook\ViewsHooks::class,
  'views_ui' => \Drupal\views_ui\Hook\ViewsUiHooks::class,
  'workflows' => \Drupal\workflows\Hook\WorkflowsHooks::class,
  'workspaces' => \Drupal\workspaces\Hook\WorkspacesHooks::class,
  'workspaces_ui' => \Drupal\workspaces_ui\Hook\WorkspacesUiHooks::class,
];
// The route-specific texts.
$routes = [
  'comment' => ['entity.comment_type.collection'],
  'content_translation' => ['language.content_settings_page'],
  'responsive_image' => ['entity.responsive_image_style.collection'],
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
      // contextual renders its sample picture.
      $text = \Drupal::service('renderer')->executeInRenderContext(new RenderContext(), fn() => $hook->help($name, $route_match));
      $out[$who]["$module $name"] = $text === NULL ? NULL : (string) $text;
    }
  }
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
