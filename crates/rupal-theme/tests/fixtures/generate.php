<?php

/**
 * @file
 * Golden fixtures for rupal-theme (Drupal 12.0.0-rc1 theme registry, render).
 *
 * Run in the DDEV reference site with Drush (see generate.sh):
 *   ddev drush php:script rupal-spikes/theme/generate.php -- registry <out.json>
 *   ddev drush php:script rupal-spikes/theme/generate.php -- render <out.json>
 *
 * "registry": the inputs of Registry::build() (hook_theme() of each module,
 * the theme's own hook_theme(), the module and theme preprocess
 * implementations, the template files of the theme folder in scan order)
 * and the result (`theme.registry` get()) for the themes default_admin
 * (installed, default) and stark (not installed: its ActiveTheme is made from
 * the theme extension list). The registry is built in a new Registry object
 * with memory caches: the site's caches are not read or written.
 *
 * "render": #theme render arrays rendered with renderInIsolation() under
 * each theme, the output and the bubbled cache metadata and attachments.
 */

use Drupal\Core\Cache\MemoryBackend;
use Drupal\Core\Lock\NullLockBackend;
use Drupal\Core\Render\Markup;
use Drupal\Core\Theme\Registry;
use Drupal\Core\Url;

$mode = $extra[0] ?? '';
$out = $extra[1] ?? '';
if ($mode === '' || $out === '') {
  fwrite(STDERR, "usage: generate.php -- <registry|render> <out.json>\n");
  exit(1);
}

function rupal_theme_plain($value) {
  if ($value instanceof \Drupal\Component\Render\MarkupInterface) {
    return ['__markup' => (string) $value];
  }
  if (is_object($value)) {
    return ['__object' => get_class($value)];
  }
  if (is_array($value)) {
    if ($value === []) {
      return new \stdClass();
    }
    $out = [];
    foreach ($value as $k => $v) {
      $out[$k] = rupal_theme_plain($v);
    }
    return $out;
  }
  return $value;
}

/**
 * Makes the active theme object for a theme name (installed or not).
 */
function rupal_theme_active(string $name) {
  $list = \Drupal::service('extension.list.theme');
  $extension = $list->get($name);
  $base_themes = [];
  foreach (array_keys($extension->base_themes ?? []) as $base) {
    $base_themes[$base] = $list->get($base);
  }
  return \Drupal::service('theme.initialization')->getActiveTheme($extension, $base_themes);
}

/**
 * A new registry object for the active theme, with memory caches.
 */
function rupal_theme_registry(): Registry {
  $time = \Drupal::time();
  $registry = new Registry(
    new MemoryBackend($time),
    new NullLockBackend(),
    \Drupal::moduleHandler(),
    \Drupal::service('theme_handler'),
    new MemoryBackend($time),
    \Drupal::service('extension.list.module'),
    \Drupal::service('kernel'),
    \Drupal::service('keyvalue'),
  );
  $registry->setThemeManager(\Drupal::theme());
  return $registry;
}

function rupal_theme_switch(string $name) {
  $active = rupal_theme_active($name);
  \Drupal::theme()->setActiveTheme($active);
  $registry = rupal_theme_registry();
  // ThemeManager and the Twig loader read the registry service.
  \Drupal::getContainer()->set('theme.registry', $registry);
  \Drupal::theme()->setThemeRegistry($registry);
  $loader = \Drupal::service('twig.loader.theme_registry');
  (new \ReflectionProperty($loader, 'themeRegistry'))->setValue($loader, $registry);
  (new \ReflectionProperty(\Twig\Loader\FilesystemLoader::class, 'cache'))->setValue($loader, []);
  return [$active, $registry];
}

$theme_names = ['default_admin', 'stark'];
$module_handler = \Drupal::moduleHandler();

if ($mode === 'registry') {
  $module_list = \Drupal::service('extension.list.module');
  $modules = [];
  $module_handler->invokeAllWith('theme', function (callable $callback, string $module) use (&$modules, $module_handler, $module_list) {
    $path = $module_list->getPath($module);
    $result = $module_handler->invoke($module, 'theme', [[], 'module', $module, $path]);
    $modules[] = ['module' => $module, 'path' => $path, 'hooks' => rupal_theme_plain($result)];
  });
  $hook_data = \Drupal::keyValue('hook_data');
  $themes = [];
  $all_hooks = [];
  foreach ($theme_names as $name) {
    [$active, $registry] = rupal_theme_switch($name);
    $data = $registry->get();
    $all_hooks += $data;
    $scan = \Drupal::service('file_system')->scanDirectory($active->getPath(), '/\.html\.twig$/', ['key' => 'filename']);
    $templates = [];
    foreach ($scan as $filename => $file) {
      $templates[] = ['filename' => $filename, 'uri' => $file->uri];
    }
    $theme_hooks = \Drupal::theme()->invoke($name, 'theme', [[], 'theme', $name, $active->getPath()]);
    // Suggestion preprocess candidates (postProcessExtension()), grouped by
    // the first word, only names with "_preprocess_" and "__".
    $prefixes = array_keys($module_handler->getModuleList());
    foreach (array_reverse($active->getBaseThemeExtensions()) as $base) {
      $prefixes[] = $base->getName();
    }
    $prefixes[] = $name;
    $grouped = [];
    foreach ($registry->getPrefixGroupedUserFunctions($prefixes) as $first => $functions) {
      $functions = array_values(array_filter($functions, fn($f) => preg_match('/_preprocess_.*__/', $f)));
      if ($functions) {
        $grouped[$first] = $functions;
      }
    }
    $themes[$name] = [
      'name' => $name,
      'path' => $active->getPath(),
      'engine' => $active->getEngine(),
      'base_themes' => array_keys($active->getBaseThemeExtensions()),
      'theme_hooks' => rupal_theme_plain($theme_hooks ?? []),
      'templates' => $templates,
      'suggestion_candidates' => rupal_theme_plain($grouped),
      'registry' =>rupal_theme_plain($data),
      'registry_keys' => array_keys($data),
    ];
  }
  $module_preprocess = ['preprocess' => []];
  $module_handler->invokeAllWith('preprocess', function (callable $c, string $module) use (&$module_preprocess) {
    $module_preprocess['preprocess'][] = $module;
  });
  foreach (array_keys($all_hooks) as $hook) {
    $list = [];
    $module_handler->invokeAllWith('preprocess_' . $hook, function (callable $c, string $module) use (&$list) {
      $list[] = $module;
    });
    if ($list) {
      $module_preprocess['preprocess_' . $hook] = $list;
    }
  }
  $data = [
    'drupal' => \Drupal::VERSION,
    'module_list' => array_keys($module_handler->getModuleList()),
    'modules' => $modules,
    'module_preprocess' => $module_preprocess,
    'theme_hook_list' => rupal_theme_plain($hook_data->get('theme_hook_list') ?? []),
    'preprocess_for_suggestions' => rupal_theme_plain($hook_data->get('preprocess_for_suggestions') ?: []),
    'registry_alter' => [
      'modules' => array_values(array_filter(array_keys($module_handler->getModuleList()), fn($m) => $module_handler->hasImplementations('theme_registry_alter', $m))),
    ],
    'themes' => $themes,
  ];
  file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
  foreach ($themes as $name => $t) {
    echo "$name: " . count($t['registry_keys']) . " registry entries, " . count($t['templates']) . " templates\n";
  }
  return;
}

if ($mode !== 'render') {
  fwrite(STDERR, "unknown mode $mode\n");
  exit(1);
}

/**
 * Builds a render array from a JSON-safe spec.
 *
 * Markers: {"__markup": s} is Markup::create(s); {"__url": {"route", "params",
 * "options"}} or {"__url": {"uri", "options"}} is a Url object;
 * {"__account": "anonymous"} is an AnonymousUserSession.
 */
function rupal_theme_build($spec) {
  if (!is_array($spec)) {
    return $spec;
  }
  if (isset($spec['__markup'])) {
    return Markup::create($spec['__markup']);
  }
  if (isset($spec['__url'])) {
    $u = $spec['__url'];
    return isset($u['uri']) ? Url::fromUri($u['uri'], $u['options'] ?? []) : Url::fromRoute($u['route'], $u['params'] ?? [], $u['options'] ?? []);
  }
  if (isset($spec['__account'])) {
    return new \Drupal\Core\Session\AnonymousUserSession();
  }
  $out = [];
  foreach ($spec as $k => $v) {
    $out[$k] = rupal_theme_build($v);
  }
  return $out;
}

$m = fn(string $s) => ['__markup' => $s];
$cases = [];
$add = function (string $name, array $spec) use (&$cases) {
  $cases[] = ['name' => $name, 'input' => $spec];
};

// container
$add('container_simple', ['#type' => 'container', 'a' => ['#markup' => 'Hello']]);
$add('container_attributes', ['#type' => 'container', '#attributes' => ['class' => ['one', 'two'], 'id' => 'box'], 'a' => ['#markup' => 'A'], 'b' => ['#markup' => 'B', '#weight' => -1]]);
$add('container_form_parents', ['#type' => 'container', '#array_parents' => ['x'], '#id' => 'edit-x', 'a' => ['#plain_text' => '<b>']]);
$add('container_wrapper', ['#theme_wrappers' => ['container'], '#markup' => 'wrapped']);
$add('container_nested', ['#type' => 'container', '#attributes' => ['class' => ['outer']], 'in' => ['#type' => 'container', '#attributes' => ['class' => ['inner']], 'x' => ['#markup' => 'X', '#cache' => ['tags' => ['inner_tag']]]]]);
$add('container_empty', ['#type' => 'container']);
$add('container_html_tag', ['#type' => 'container', 't' => ['#type' => 'html_tag', '#tag' => 'span', '#value' => 'tag', '#attributes' => ['class' => ['t']]]]);
// item_list
$add('item_list_strings', ['#theme' => 'item_list', '#items' => ['one', 'two', '<b>three</b>']]);
$add('item_list_render_arrays', ['#theme' => 'item_list', '#title' => 'My list', '#list_type' => 'ol', '#attributes' => ['class' => ['my-list']], '#wrapper_attributes' => ['class' => ['wrap']], '#items' => [['#markup' => '<em>x</em>'], ['#plain_text' => 'y <z>', '#wrapper_attributes' => ['class' => ['li-class']]], $m('<strong>safe</strong>')]]);
$add('item_list_empty', ['#theme' => 'item_list', '#items' => [], '#empty' => 'Nothing here']);
$add('item_list_empty_no_text', ['#theme' => 'item_list', '#items' => []]);
$add('item_list_nested', ['#theme' => 'item_list', '#items' => ['a', ['#markup' => 'Parent', 'sub' => ['c1', 'c2']]]]);
$add('item_list_suggestion', ['#theme' => 'item_list__unknown_suggestion', '#items' => ['s'], '#context' => ['list_style' => 'comma-list']]);
$add('item_list_metadata', ['#theme' => 'item_list', '#items' => [['#markup' => 'm', '#cache' => ['tags' => ['item_tag'], 'contexts' => ['url.path']], '#attached' => ['library' => ['core/once']]]], '#cache' => ['tags' => ['list_tag']]]);
$add('item_list_html_tag_items', ['#theme' => 'item_list', '#items' => [['#type' => 'html_tag', '#tag' => 'code', '#value' => 'c'], 'plain & text']]);
$add('item_list_title_markup', ['#theme' => 'item_list', '#title' => $m('<span>T</span>'), '#items' => ['x']]);
// links
$add('links_text_only', ['#theme' => 'links', '#links' => ['a' => ['title' => 'Alpha'], 'b' => ['title' => 'Beta', 'attributes' => ['class' => ['x']]]]]);
$add('links_heading_string', ['#theme' => 'links', '#heading' => 'Heading', '#attributes' => ['class' => ['menu']], '#links' => ['one' => ['title' => 'One']]]);
$add('links_heading_array', ['#theme' => 'links', '#heading' => ['text' => 'H3', 'level' => 'h3', 'attributes' => ['class' => ['visually-hidden']]], '#links' => [['title' => 'Numeric key']]]);
$add('links_empty', ['#theme' => 'links', '#links' => [], '#heading' => 'Never']);
$add('links_urls', ['#theme' => 'links', '#links' => ['front' => ['title' => 'Home', 'url' => ['__url' => ['route' => '<front>']]], 'login' => ['title' => 'Log in', 'url' => ['__url' => ['route' => 'user.login', 'options' => ['query' => ['destination' => '/node']]]]], 'ext' => ['title' => 'Drupal', 'url' => ['__url' => ['uri' => 'https://www.drupal.org']], 'attributes' => ['rel' => 'external']]]]);
$add('links_nolink', ['#theme' => 'links', '#links' => ['n' => ['title' => 'No link', 'url' => ['__url' => ['route' => '<nolink>']]]]]);
$add('links_markup_title', ['#theme' => 'links', '#links' => ['m' => ['title' => $m('<em>Em</em>')], 'p' => ['title' => '<em>escaped</em>']]]);
$add('links_active_class', ['#theme' => 'links', '#set_active_class' => TRUE, '#links' => ['front' => ['title' => 'Home', 'url' => ['__url' => ['route' => '<front>']]], 'node' => ['title' => 'Node 7', 'url' => ['__url' => ['route' => 'entity.node.canonical', 'params' => ['node' => 7]]], 'query' => ['b' => '2', 'a' => '<1>']], 'admin' => ['title' => 'Content', 'url' => ['__url' => ['route' => 'system.admin_content']]], 'ext' => ['title' => 'Ext', 'url' => ['__url' => ['uri' => 'https://example.com/x']]]]]);
$add('links_node_suggestion', ['#theme' => 'links__node', '#links' => ['node-readmore' => ['title' => 'Read more', 'url' => ['__url' => ['route' => 'entity.node.canonical', 'params' => ['node' => 1]]]]], '#attributes' => ['class' => ['links', 'inline']]]);
$add('links_dropbutton_suggestion', ['#theme' => 'links__dropbutton', '#links' => ['edit' => ['title' => 'Edit', 'url' => ['__url' => ['route' => 'entity.node.edit_form', 'params' => ['node' => 1]]]], 'delete' => ['title' => 'Delete', 'url' => ['__url' => ['route' => 'entity.node.delete_form', 'params' => ['node' => 1]]]]]]);
$add('container_suggestion_wrapper', ['#theme_wrappers' => ['container__media_library_content'], '#attributes' => ['id' => 'media-library-content'], 'x' => ['#markup' => 'Media']]);
$add('item_list_suggestion_registered', ['#theme' => 'item_list__media_library_add_form_media_list', '#items' => ['m1']]);
$add('links_button',['#theme' => 'links', '#links' => ['b' => ['title' => 'Button', 'url' => ['__url' => ['route' => '<button>']], 'attributes' => ['class' => ['btn']]]]]);
$add('link_element', ['#type' => 'link', '#title' => 'Edit', '#url' => ['__url' => ['route' => 'entity.node.edit_form', 'params' => ['node' => 3], 'options' => ['query' => ['destination' => '/admin/content']]]], '#attributes' => ['class' => ['button']], '#options' => ['attributes' => ['class' => ['opt']]]]);
$add('link_element_absolute', ['#type' => 'link', '#title' => $m('<span>Login</span>'), '#url' => ['__url' => ['route' => 'user.login', 'options' => ['absolute' => TRUE, 'fragment' => 'top']]], '#id' => 'login-link']);
$add('link_element_external', ['#type' => 'link', '#title' => 'Drupal & co', '#url' => ['__url' => ['uri' => 'https://www.drupal.org/a b', 'options' => ['query' => ['x' => 'y']]]]]);
// table
$add('table_responsive_priority', ['#theme' => 'table', '#header' => [['data' => 'Low', 'class' => ['priority-low']], ['data' => 'Medium', 'class' => ['priority-medium']], 'Normal'], '#rows' => [['a', 'b', 'c']]]);
$add('table_row_no_striping', ['#theme' => 'table', '#rows' => [['data' => ['x'], 'no_striping' => TRUE]]]);
$add('table_field_multiple', ['#theme' => 'table', '#attributes' => ['class' => ['field-multiple-table']], '#header' => ['H'], '#rows' => [['v']]]);
$add('table_simple', ['#theme' => 'table', '#header' => ['Name', 'Value'], '#rows' => [['a', '1'], ['b', '2']]]);
$add('table_cells', ['#theme' => 'table', '#caption' => 'Caption', '#attributes' => ['class' => ['t']], '#header' => [['data' => 'H1', 'class' => ['h1']], 'H2'], '#rows' => [['data' => [['data' => 'c1', 'class' => ['c']], ['data' => ['#markup' => '<em>c2</em>']]], 'class' => ['row-class']], [['data' => 'Head cell', 'header' => TRUE], 'x']]]);
$add('table_empty', ['#theme' => 'table', '#header' => ['A', 'B'], '#rows' => [], '#empty' => 'No rows.']);
$add('table_footer_sticky', ['#theme' => 'table', '#header' => ['A'], '#rows' => [['1']], '#footer' => [['f']], '#sticky' => TRUE, '#responsive' => FALSE]);
$add('table_no_header', ['#theme' => 'table', '#rows' => [['only']]]);
$add('table_colspan', ['#theme' => 'table', '#header' => ['A', 'B', 'C'], '#rows' => [[['data' => 'wide', 'colspan' => 2], 'c']]]);
// details, form element
$add('details_open', ['#theme_wrappers' => ['details'], '#title' => 'Summary', '#attributes' => ['open' => 'open', 'id' => 'det'], 'a' => ['#markup' => 'Body']]);
$add('details_closed_description', ['#theme_wrappers' => ['details'], '#title' => 'Closed', '#description' => 'Describe', 'a' => ['#markup' => 'Inside']]);
$add('details_no_title', ['#theme_wrappers' => ['details'], 'a' => ['#markup' => 'x']]);
$add('form_element_basic', ['#theme_wrappers' => ['form_element'], '#title' => 'Name', '#markup' => '<input name="n">', '#id' => 'edit-name']);
$add('form_element_description', ['#theme_wrappers' => ['form_element'], '#title' => 'Mail', '#markup' => 'x', '#id' => 'edit-mail', '#description' => 'Help text', '#description_display' => 'after', '#required' => TRUE]);
$add('form_element_no_title', ['#theme_wrappers' => ['form_element'], '#markup' => 'bare']);
$add('form_element_title_after', ['#theme_wrappers' => ['form_element'], '#title' => 'After', '#title_display' => 'after', '#markup' => 'v', '#field_prefix' => 'pre', '#field_suffix' => 'suf']);
// field
$field = fn(array $extra) => $extra + ['#theme' => 'field', '#title' => 'Body', '#label_display' => 'above', '#view_mode' => 'full', '#language' => 'en', '#field_name' => 'body', '#field_type' => 'text_with_summary', '#field_translatable' => FALSE, '#entity_type' => 'node', '#bundle' => 'article', '#is_multiple' => FALSE, '#items' => [], '#formatter' => 'text_default'];
$add('field_single_above', $field([0 => ['#markup' => '<p>Text</p>']]));
$add('field_hidden_label', $field(['#label_display' => 'hidden', 0 => ['#markup' => 'Hidden label']]));
$add('field_inline_multiple', $field(['#label_display' => 'inline', '#is_multiple' => TRUE, '#field_name' => 'field_tags', '#field_type' => 'entity_reference', 0 => ['#markup' => 'one'], 1 => ['#markup' => 'two']]));
$add('field_multiple_above', $field(['#is_multiple' => TRUE, '#field_name' => 'field_tags', '#field_type' => 'entity_reference', 0 => ['#markup' => 'A'], 1 => ['#markup' => 'B']]));
$add('field_user_name', $field(['#title' => 'Name', '#entity_type' => 'user', '#bundle' => 'user', '#field_name' => 'name', '#field_type' => 'string', '#label_display' => 'visually_hidden', 0 => ['#plain_text' => 'admin']]));
$add('field_taxonomy', $field(['#title' => 'Description', '#entity_type' => 'taxonomy_term', '#bundle' => 'tags', '#field_name' => 'description', '#field_type' => 'text_long', 0 => ['#markup' => 'D', '#cache' => ['tags' => ['taxonomy_term:1']]]]));
// block, region, page
$block = fn(array $extra) => $extra + ['#theme' => 'block', '#configuration' => ['id' => 'system_powered_by_block', 'label' => 'Powered', 'label_display' => 'visible', 'provider' => 'system'], '#plugin_id' => 'system_powered_by_block', '#base_plugin_id' => 'system_powered_by_block', '#derivative_plugin_id' => NULL, 'content' => ['#markup' => 'Powered by Drupal']];
$add('block_label_visible', $block([]));
$add('block_label_hidden', $block(['#configuration' => ['id' => 'x', 'label' => 'Hidden', 'label_display' => '0', 'provider' => 'system'], '#id' => 'mytheme_powered']));
$add('block_with_id', $block(['#id' => 'stark_powered']));
$add('block_derivative', $block(['#plugin_id' => 'system_menu_block:main', '#base_plugin_id' => 'system_menu_block', '#derivative_plugin_id' => 'main', '#id' => 'main_menu', '#configuration' => ['id' => 'system_menu_block:main', 'label' => 'Main', 'label_display' => 'visible', 'provider' => 'system']]));
$add('block_user_login', $block(['#plugin_id' => 'user_login_block', '#base_plugin_id' => 'user_login_block', '#configuration' => ['id' => 'user_login_block', 'label' => 'Login', 'label_display' => 'visible', 'provider' => 'user'], '#id' => 'login']));
$add('block_menu_ui', $block(['#configuration' => ['id' => 'm', 'label' => 'Menu', 'label_display' => 'visible', 'provider' => 'menu_ui']]));
$add('block_help', $block(['#plugin_id' => 'help_block', '#base_plugin_id' => 'help_block', '#configuration' => ['id' => 'help_block', 'label' => 'Help', 'label_display' => '0', 'provider' => 'help']]));
$add('block_content_title', $block(['content' => ['#markup' => 'c', '#title' => 'Content title']]));
$region = fn(string $r, array $children) => ['#region' => $r, '#theme_wrappers' => ['region']] + $children;
$add('page_content_only', ['#theme' => 'page', 'content' => $region('content', ['main' => ['#markup' => 'Main content']])]);
$add('page_regions', ['#theme' => 'page', '#title' => 'Page', 'header' => $region('header', ['h' => ['#markup' => 'Head']]), 'sidebar_first' => $region('sidebar_first', ['s' => ['#markup' => 'Side']]), 'content' => $region('content', ['c' => ['#markup' => 'C', '#cache' => ['tags' => ['node:1']]]]), 'help' => $region('help', ['x' => ['#markup' => 'Help']])]);
$add('page_type', ['#type' => 'page', 'content' => $region('content', ['main' => ['#markup' => 'Typed page']])]);
$add('page_with_blocks', ['#theme' => 'page', 'content' => $region('content', ['b1' => $block(['#id' => 'b_one']), 'b2' => $block(['#id' => 'b_two', '#weight' => -5, 'content' => ['#markup' => 'Second', '#cache' => ['contexts' => ['url.path']]]])])]);
$add('form_element_errors_disabled', ['#theme_wrappers' => ['form_element'], '#title' => 'Bad', '#markup' => 'x', '#errors' => 'Wrong value', '#attributes' => ['disabled' => 'disabled'], '#id' => 'edit-bad']);
$add('form_element_type', ['#theme_wrappers' => ['form_element'], '#title' => 'Typed', '#markup' => 'x', '#type' => 'item', '#name' => 'typed', '#label_for' => 'edit-typed', '#id' => 'edit-typed']);
$add('item_list_comma_context', ['#theme' => 'item_list', '#items' => ['a', 'b'], '#context' => ['list_style' => 'comma-list']]);
$add('status_messages_empty', ['#theme' => 'status_messages', '#message_list' => [], '#status_headings' => []]);
$add('field_item_metadata', $field(['#is_multiple' => TRUE, '#field_name' => 'field_tags', '#field_type' => 'entity_reference', 0 => ['#markup' => 'T1', '#cache' => ['tags' => ['taxonomy_term:1']], '#attached' => ['library' => ['core/drupal']]], 1 => ['#markup' => 'T2', '#cache' => ['tags' => ['taxonomy_term:2'], 'max-age' => 300]]]));
$add('details_html_tag', ['#theme_wrappers' => ['details'], '#title' => $m('<em>Rich</em> title'), '#attributes' => ['id' => 'rich'], 'tag' => ['#type' => 'html_tag', '#tag' => 'p', '#value' => 'para']]);
$add('container_children_weights', ['#type' => 'container', 'z' => ['#markup' => 'Z', '#weight' => 10], 'a' => ['#markup' => 'A', '#weight' => -10], 'm' => ['#markup' => 'M']]);
$add('region_content', ['#theme_wrappers' => ['region'], '#region' => 'content', 'a' => ['#markup' => 'Region content']]);
$add('region_header', ['#theme_wrappers' => ['region'], '#region' => 'header', 'a' => ['#markup' => 'H'], 'b' => ['#markup' => 'I', '#cache' => ['contexts' => ['url.path']]]]);
$add('region_empty', ['#theme_wrappers' => ['region'], '#region' => 'sidebar_first']);
// username, status messages
$add('username_anonymous', ['#theme' => 'username', '#account' => ['__account' => 'anonymous']]);
$add('status_messages', ['#theme' => 'status_messages', '#message_list' => ['status' => ['Saved.', $m('<em>Safe</em> message')], 'error' => ['Bad']], '#status_headings' => ['status' => 'Status message', 'error' => 'Error message', 'warning' => 'Warning message']]);
$add('status_messages_single', ['#theme' => 'status_messages', '#message_list' => ['warning' => ['Careful']], '#status_headings' => ['warning' => 'Warning message']]);
// misc hooks
$add('mark_new', ['#theme' => 'mark', '#status' => 1]);
$add('progress_bar', ['#theme' => 'progress_bar', '#label' => 'Progress', '#percent' => 40, '#message' => 'Working']);
$add('feed_icon', ['#theme' => 'feed_icon', '#url' => '/rss.xml', '#title' => 'Feed']);
$add('indentation', ['#theme' => 'indentation', '#size' => 2]);
$add('unknown_hook', ['#theme' => 'no_such_hook_anywhere', '#markup' => 'fallback?']);
$add('theme_array_candidates', ['#theme' => ['no_such_hook', 'item_list'], '#items' => ['first found']]);

// A current route (default_admin's page preprocess reads the route name):
// the admin overview page, as for a request to /admin.
$request = \Symfony\Component\HttpFoundation\Request::create('/admin');
$request->attributes->set('_route', 'system.admin');
$request->attributes->set('_route_object', \Drupal::service('router.route_provider')->getRouteByName('system.admin'));
\Drupal::requestStack()->push($request);
\Drupal::service('current_route_match')->resetRouteMatch();

$renderer = \Drupal::service('renderer');
$results = [];
$templates = [];
$targets = [];
foreach ($theme_names as $name) {
  [$active, $registry] = rupal_theme_switch($name);
  $data = $registry->get();
  foreach ($cases as $case) {
    \Drupal\Component\Utility\Html::resetSeenIds();
    $build = rupal_theme_build($case['input']);
    try {
      $html = (string) $renderer->renderInIsolation($build);
      $results[$name][] = [
        'name' => $case['name'],
        'output' => $html,
        'cache' => rupal_theme_plain($build['#cache'] ?? NULL),
        'attached' => rupal_theme_plain($build['#attached'] ?? NULL),
      ];
    }
    catch (\Throwable $e) {
      $results[$name][] = ['name' => $case['name'], 'exception' => get_class($e) . ': ' . $e->getMessage()];
    }
  }
  // Templates of the hooks the cases use (and their suggestions).
  $bases = ['container', 'item_list', 'links', 'table', 'details', 'form_element', 'form_element_label', 'field', 'block', 'region', 'username', 'status_messages', 'mark', 'progress_bar', 'feed_icon', 'indentation', 'page_title', 'page', 'off_canvas_page_wrapper'];
  foreach ($data as $hook => $info) {
    $base = explode('__', (string) $hook)[0];
    if (in_array($base, $bases, TRUE) && isset($info['template'])) {
      $file = (isset($info['path']) ? $info['path'] . '/' : '') . $info['template'] . '.html.twig';
      if (is_file(DRUPAL_ROOT . '/' . $file)) {
        $templates[$file] = TRUE;
      }
    }
  }
  $targets[$name] = ['path' => $active->getPath(), 'regions' => array_values($active->getRegions())];
}
$data = [
  'drupal' => \Drupal::VERSION,
  'cases' => array_map(fn($c) => ['name' => $c['name'], 'input' => rupal_theme_plain($c['input'])], $cases),
  'themes' => $targets,
  'results' => $results,
  'templates' => array_keys($templates),
];
file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
foreach ($results as $name => $r) {
  $ex = count(array_filter($r, fn($x) => isset($x['exception'])));
  echo "$name: " . count($r) . " cases, $ex exceptions\n";
}
echo count($templates) . " templates\n";
