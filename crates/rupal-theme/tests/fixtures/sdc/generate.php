<?php

/**
 * @file
 * Golden renders of single-directory components and icons.
 *
 * Run with `drush php:script generate.php -- <out.json>` (generate.sh).
 * Renders under default_admin with renderInIsolation():
 * - `#type component` elements of the navigation components (props, slots,
 *   children as slots, #attributes merge, variant);
 * - inline templates that `include()`/`embed` a component;
 * - `#type icon` of every icon of the `navigation` pack and `icon()` calls;
 * - the icon packs of the test module icon_test (not enabled: the packs are
 *   processed here like IconPackManager::processDefinition() and rendered
 *   like Icon::preRenderIcon()).
 */

use Drupal\Core\Serialization\Yaml;
use Drupal\Core\Template\Attribute;

$out = $extra[0] ?? '/tmp/sdc.json';

$theme_name = 'default_admin';
$active = \Drupal::service('theme.initialization')->initTheme($theme_name);
\Drupal::theme()->setActiveTheme($active);

function sdc_plain($v) {
  if ($v instanceof Attribute) {
    return ['__attribute' => sdc_plain($v->toArray())];
  }
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return ['__markup' => (string) $v];
  }
  if (is_array($v)) {
    $o = [];
    foreach ($v as $k => $x) {
      $o[$k] = sdc_plain($x);
    }
    return $o;
  }
  return $v;
}

$cases = [];
$add = function (string $name, array $build) use (&$cases) {
  $cases[] = ['name' => $name, 'input' => $build];
};
$c = fn(string $id, array $props = [], array $slots = [], array $extra = []) => ['#type' => 'component', '#component' => $id, '#props' => $props, '#slots' => $slots] + $extra;
$it = fn(string $template, array $context = []) => ['#type' => 'inline_template', '#template' => $template, '#context' => $context];

// #type component.
$add('button_link', $c('navigation:toolbar-button', ['text' => 'Content', 'icon' => ['icon_id' => 'file'], 'modifiers' => ['collapsible'], 'html_tag' => 'a', 'attributes' => ['href' => '/admin/content']]));
$add('button_expand', $c('navigation:toolbar-button', ['action' => 'Extend', 'text' => 'Structure', 'icon' => ['icon_id' => 'blocks'], 'modifiers' => ['expand--side', 'collapsible'], 'extra_classes' => ['toolbar-popover__control'], 'attributes' => ['aria-expanded' => 'false', 'data-toolbar-popover-control' => TRUE]]));
$add('button_no_icon', $c('navigation:toolbar-button', ['text' => 'Log out', 'modifiers' => ['expand--down']]));
$add('button_single_char', $c('navigation:toolbar-button', ['text' => 'X']));
$add('button_icon_settings', $c('navigation:toolbar-button', ['text' => 'Help', 'icon' => ['icon_id' => 'help', 'settings' => ['class' => 'custom', 'size' => 24]]]));
$add('button_slot', $c('navigation:toolbar-button', ['text' => 'Ignored'], ['content' => ['#markup' => '<b>Slot</b> content']]));
$add('button_slot_scalar', $c('navigation:toolbar-button', [], ['content' => 'Plain <slot>']));
$add('button_attributes_merge', $c('navigation:toolbar-button', ['text' => 'Merged', 'attributes' => ['class' => ['from-props'], 'id' => 'props-id']], [], ['#attributes' => ['class' => ['from-element'], 'id' => 'element-id', 'title' => 'T']]));
$add('button_element_attributes_only', $c('navigation:toolbar-button', ['text' => 'Only element'], [], ['#attributes' => ['data-x' => 'y']]));
$add('button_variant', $c('navigation:toolbar-button', ['text' => 'Variant'], [], ['#variant' => 'primary']));
$add('title_icon', $c('navigation:title', ['icon' => 'file', 'content' => 'Content', 'modifiers' => ['ellipsis']]));
$add('title_tag_slot', $c('navigation:title', ['html_tag' => 'span', 'extra_classes' => ['x']], ['content' => ['#markup' => 'Slot <em>title</em>']]));
$add('badge_slot', $c('navigation:badge', ['status' => 'success'], ['label' => ['#plain_text' => 'Published']]));
$add('badge_prop', $c('navigation:badge', ['label' => 'Draft']));
$add('badge_children', ['#type' => 'component', '#component' => 'navigation:badge', '#props' => ['status' => 'success'], 'label' => ['#markup' => 'Child slot', '#attached' => ['library' => ['core/drupal']], '#cache' => ['tags' => ['node:1']]]]);
$add('message_url', $c('navigation:message', ['type' => 'warning', 'url' => '/admin/reports/status', 'content' => 'Check the status']));
$add('message_plain', $c('navigation:message', ['type' => 'error', 'content' => 'Broken']));
// Components from templates.
$add('include_badge', $it("{{ include('navigation:badge', {status: 'info', label: 'Hi'}, with_context: false) }}"));
$add('include_button_attributes', $it("{{ include('navigation:toolbar-button', {attributes: create_attribute({'class': ['a'], 'href': '/x'}).setAttribute('data-y', 'z'), text: 'Attr', html_tag: 'a', modifiers: ['collapsible', null]|filter(v => v is not null)}, with_context: false) }}"));
$add('include_with_context', $it("{% include 'navigation:title' with {content: name} %}", ['name' => 'Context name']));
$add('embed_title', $it("{% embed 'navigation:title' with {icon: 'file'} %}{% block content %}Embedded <b>{{ who }}</b>{% endblock %}{% endembed %}", ['who' => 'me']));
$add('embed_badge_twice', $it("{% embed 'navigation:badge' %}{% block label %}One{% endblock %}{% endembed %}|{% embed 'navigation:badge' with {status: 'success'} %}{% block label %}Two{% endblock %}{% endembed %}"));
$add('include_shared_attributes', $it("{% set a = create_attribute({'class': ['shared']}) %}{{ include('navigation:badge', {attributes: a, label: 'L'}) }}[{{ a }}]"));
// Icons.
$add('icon_twig', $it("{{ icon('navigation', 'chevron', {class: 'toolbar-button__chevron', size: 16}) }}"));
$add('icon_twig_default_settings', $it("{{ icon('navigation', 'burger') }}"));
$add('icon_twig_null', $it("[{{ icon('navigation', null) }}][{{ icon(null, 'x') }}]"));
$add('icon_missing', ['#type' => 'icon', '#pack_id' => 'navigation', '#icon_id' => 'no-such-icon', '#settings' => []]);
$add('icon_missing_pack', ['#type' => 'icon', '#pack_id' => 'no_pack', '#icon_id' => 'x']);
$add('icon_settings_not_array', ['#type' => 'icon', '#pack_id' => 'navigation', '#icon_id' => 'cross', '#settings' => 'bad']);
$add('icon_settings_override', ['#type' => 'icon', '#pack_id' => 'navigation', '#icon_id' => 'cross', '#settings' => ['size' => 12, 'class' => 'a b', 'icon_id' => 'not-used']]);
$nav_icons = array_keys(\Drupal::service('plugin.manager.icon_pack')->getIcons(['navigation']));
sort($nav_icons);
foreach ($nav_icons as $full) {
  [, $icon_id] = explode(':', $full, 2);
  $add('nav_icon_' . $icon_id, ['#type' => 'icon', '#pack_id' => 'navigation', '#icon_id' => $icon_id, '#settings' => ['class' => 'i', 'size' => 20]]);
}

$renderer = \Drupal::service('renderer');
$results = [];
foreach ($cases as $case) {
  \Drupal\Component\Utility\Html::resetSeenIds();
  $build = $case['input'];
  try {
    $html = (string) $renderer->renderInIsolation($build);
    $results[] = [
      'name' => $case['name'],
      'input' => sdc_plain($case['input']),
      'output' => $html,
      'cache' => sdc_plain($build['#cache'] ?? NULL),
      'attached' => sdc_plain($build['#attached'] ?? NULL),
    ];
  }
  catch (\Throwable $e) {
    $results[] = ['name' => $case['name'], 'input' => sdc_plain($case['input']), 'exception' => get_class($e) . ': ' . $e->getMessage()];
  }
}

// The icon packs of icon_test, processed like IconPackManager and rendered
// like Icon::preRenderIcon() (the module is not enabled on the site).
$extractors = \Drupal::service('plugin.manager.icon_extractor');
$rel = 'core/modules/system/tests/modules/icon_test';
$packs = Yaml::decode(file_get_contents(DRUPAL_ROOT . '/' . $rel . '/icon_test.icons.yml'));
$icon_packs = [];
foreach ($packs as $pack_id => $definition) {
  $definition += ['id' => $pack_id, 'provider' => 'icon_test'];
  if (!($definition['enabled'] ?? TRUE) || !in_array($definition['extractor'] ?? '', ['path', 'svg', 'svg_sprite'], TRUE)) {
    continue;
  }
  $definition['relative_path'] = $rel;
  $definition['absolute_path'] = DRUPAL_ROOT . '/' . $rel;
  try {
    $icons = $extractors->createInstance($definition['extractor'], $definition)->discoverIcons();
  }
  catch (\Throwable $e) {
    $icon_packs[$pack_id] = ['exception' => get_class($e) . ': ' . $e->getMessage()];
    continue;
  }
  $list = [];
  foreach ($icons as $full_id => $icon_data) {
    [, $icon_id] = explode(':', $full_id, 2);
    $d = $definition;
    unset($d['icons']);
    $icon_data['icon_id'] = $icon_id;
    $icon = $extractors->createInstance($definition['extractor'], $d)->loadIcon($icon_data);
    $entry = ['id' => $full_id, 'source' => $icon_data['source'], 'group' => $icon_data['group'] ?? NULL];
    if ($icon) {
      $context = ['icon_id' => $icon->getIconId()];
      if ($source = $icon->getSource()) {
        $context['source'] = $source;
      }
      $data = $icon->getAllData();
      if (!isset($data['attributes'])) {
        $data['attributes'] = new Attribute();
      }
      $build = ['#type' => 'inline_template', '#template' => $icon->getTemplate(), '#context' => array_merge($data, [], $context)];
      $entry['output'] = (string) $renderer->renderInIsolation($build);
      $entry['data_keys'] = array_keys($data);
    }
    $list[] = $entry;
  }
  $icon_packs[$pack_id] = ['icons' => $list];
}

$libraries = [];
foreach (['navigation--toolbar-button', 'navigation--title', 'navigation--badge', 'navigation--message'] as $l) {
  $libraries['components.' . $l] = sdc_plain(\Drupal::service('library.discovery')->getLibraryByName('core', 'components.' . $l));
}

$data = [
  'drupal' => \Drupal::VERSION,
  'theme' => $theme_name,
  'results' => $results,
  'icon_test' => $icon_packs,
  'libraries' => $libraries,
];
file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
$fails = count(array_filter($results, fn($r) => isset($r['exception'])));
echo count($results) . " cases, $fails exceptions, " . count($icon_packs) . " icon_test packs\n";
