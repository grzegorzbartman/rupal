<?php

/**
 * @file
 * Golden fixtures for rupal-render (Phase 4.4).
 *
 * Run (see generate.sh):
 *   ddev drush php:script rupal-spikes/render/generate.php <out_dir>
 *
 * Writes:
 * - render_cases.json: render arrays (encoded, see enc()) and the result of
 *   renderer->renderInIsolation(): output string, bubbled #cache and
 *   #attached of the root.
 * - render_partial.json: renderer->render() inside a render context (no
 *   placeholder replacement): output and the root #attached (placeholders
 *   with their markup and render arrays).
 * - render_cache.json: render cache: cache IDs (initial and final), the
 *   context values, cache hit on the second render.
 * - element_info.json: ElementInfoManager::getInfo() for the ported types.
 * - children_order.json: Element::children($elements, TRUE) for weight sets.
 *
 * Encoding: Markup objects are {"__markup": "..."}, AccessResult objects are
 * {"__access": "allowed|neutral|forbidden", "contexts", "tags", "max-age"},
 * PHP callables [class, method] are "class::method". JSON uses
 * JSON_PRESERVE_ZERO_FRACTION (1.0 stays a float).
 */

use Drupal\Core\Access\AccessResult;
use Drupal\Core\Access\AccessResultInterface;
use Drupal\Core\Render\Element;
use Drupal\Core\Render\Markup;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\Security\TrustedCallbackInterface;

/**
 * Test callbacks. Rust registers callbacks with the same names.
 */
class RupalRenderTest implements TrustedCallbackInterface {

  public static function trustedCallbacks() {
    return [
      'preRenderUpper', 'preRenderAddChild', 'preRenderAttach', 'preRenderPrinted',
      'preRenderSetMarkup', 'postRenderWrap', 'postRenderUpper', 'lazyText',
      'lazyMeta', 'lazyNested', 'lazyMaxAge0', 'lazyUser', 'lazyEmpty', 'lazySession',
      'lazySettings',
    ];
  }

  public static function preRenderUpper($el) {
    if (isset($el['#markup'])) {
      $el['#markup'] = strtoupper((string) $el['#markup']);
    }
    return $el;
  }

  public static function preRenderAddChild($el) {
    $el['added'] = ['#markup' => '[added]', '#weight' => -100];
    return $el;
  }

  public static function preRenderAttach($el) {
    $el['#attached']['library'][] = 'core/drupal';
    $el['#cache']['tags'][] = 'pre_render_tag';
    return $el;
  }

  public static function preRenderPrinted($el) {
    $el['#printed'] = TRUE;
    return $el;
  }

  public static function preRenderSetMarkup($el) {
    $el['#markup'] = Markup::create('<em>pre</em><script>x</script>');
    return $el;
  }

  public static function postRenderWrap($children, $el) {
    return '<div class="post">' . $children . '</div>';
  }

  public static function postRenderUpper($children, $el) {
    return strtoupper((string) $children);
  }

  public static function lazyText($text, $n) {
    return ['#markup' => $text . ' x ' . var_export($n, TRUE)];
  }

  public static function lazyMeta($tag) {
    return [
      '#markup' => '<b>meta ' . $tag . '</b>',
      '#cache' => ['tags' => [$tag, 'lazy'], 'contexts' => ['url.query_args']],
      '#attached' => ['library' => ['core/once'], 'drupalSettings' => ['lazy' => [$tag => TRUE]]],
    ];
  }

  public static function lazyNested($depth) {
    if ($depth <= 0) {
      return ['#markup' => 'leaf', '#cache' => ['tags' => ['leaf']]];
    }
    return [
      'a' => ['#markup' => "d$depth:"],
      'b' => ['#lazy_builder' => [static::class . '::lazyNested', [$depth - 1]]],
      'c' => ['#lazy_builder' => [static::class . '::lazyMaxAge0', ["n$depth"]]],
    ];
  }

  public static function lazyMaxAge0($x) {
    return ['#markup' => "now:$x", '#cache' => ['max-age' => 0, 'tags' => ["t:$x"]], '#attached' => ['library' => ["core/lib$x"]]];
  }

  public static function lazyUser() {
    return ['#markup' => 'user-specific', '#cache' => ['contexts' => ['user']]];
  }

  public static function lazySession() {
    return ['#plain_text' => '<session>', '#cache' => ['contexts' => ['session']]];
  }

  public static function lazySettings($key) {
    return ['#markup' => "s:$key", '#attached' => ['drupalSettings' => ['ph' => [$key => 1], 'list' => [$key]]]];
  }

  public static function lazyEmpty() {
    return [];
  }

}

$out_dir = $extra[0] ?? NULL;
if (!$out_dir) {
  fwrite(STDERR, "usage: generate.php <out_dir>\n");
  exit(1);
}
$out_dir = rtrim($out_dir, '/');

function rr_enc($v) {
  if ($v instanceof Markup) {
    return ['__markup' => (string) $v];
  }
  if ($v instanceof AccessResultInterface) {
    $kind = $v->isAllowed() ? 'allowed' : ($v->isForbidden() ? 'forbidden' : 'neutral');
    return ['__access' => $kind, 'contexts' => $v->getCacheContexts(), 'tags' => $v->getCacheTags(), 'max-age' => $v->getCacheMaxAge()];
  }
  if (is_object($v)) {
    return ['__object' => get_class($v)];
  }
  if (is_array($v)) {
    // [class, method] callables in callback lists.
    if (count($v) === 2 && array_is_list($v) && is_string($v[0]) && is_string($v[1]) && class_exists($v[0]) && method_exists($v[0], $v[1])) {
      return $v[0] . '::' . $v[1];
    }
    $out = [];
    foreach ($v as $k => $x) {
      $out[$k] = rr_enc($x);
    }
    return $out;
  }
  return $v;
}

function rr_json($data) {
  return json_encode($data, JSON_PRESERVE_ZERO_FRACTION | JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n";
}

/**
 * Deep copy of a render array (objects are immutable here).
 */
function rr_copy(array $a) {
  return $a;
}

$T = 'RupalRenderTest::';
$cases = [];
$add = function (string $name, array $build) use (&$cases) {
  $cases[] = [$name, $build];
};

// 1. #markup and XSS filtering.
$markups = [
  'plain' => 'Hello',
  'admin_tags' => '<p>Para <em>em</em> <strong>s</strong> <a href="/x">a</a></p>',
  'script' => '<script>alert(1)</script>ok',
  'onclick' => '<div onclick="x()">d</div>',
  'js_url' => '<a href="javascript:alert(1)">j</a>',
  'main_tag' => '<main>m</main>',
  'entities' => 'A &amp; B &lt; C',
  'ampersand' => 'A & B',
  'unicode' => 'Žluťoučký kůň ü €',
  'style_tag' => '<style>a{}</style><span>s</span>',
  'img' => '<img src="/a.png" alt="x" onerror="y">',
  'table' => '<table><tr><td>c</td></tr></table>',
  'comment' => '<!-- c --><p>x</p>',
  'empty' => '',
  'zero' => '0',
  'nested_bad' => '<<script>script>alert(1)<</script>/script>',
];
foreach ($markups as $k => $m) {
  $add("markup_$k", ['#markup' => $m]);
  $add("markup_safe_$k", ['#markup' => Markup::create($m)]);
}
$add('markup_allowed_tags', ['#markup' => '<main>m</main><p>p</p><b>b</b>', '#allowed_tags' => ['main', 'b']]);
$add('markup_allowed_tags_empty', ['#markup' => '<p>p</p>', '#allowed_tags' => []]);
$add('markup_int', ['#markup' => 42]);

// 2. #plain_text.
foreach (['<b>x</b>', 'a & "b" \'c\'', 'plain', '', 'Žluť <>'] as $i => $t) {
  $add("plain_text_$i", ['#plain_text' => $t]);
}
$add('plain_text_wins_over_markup', ['#plain_text' => '<i>p</i>', '#markup' => '<b>m</b>']);
$add('plain_text_markup_object', ['#plain_text' => Markup::create('<i>p</i>')]);

// 3. Prefix and suffix.
$add('prefix_suffix', ['#prefix' => '<div class="a">', '#markup' => 'x', '#suffix' => '</div>']);
$add('prefix_suffix_xss', ['#prefix' => '<script>p</script><div>', '#markup' => 'x', '#suffix' => '</div><script>s</script>']);
$add('prefix_suffix_safe', ['#prefix' => Markup::create('<script>p</script>'), '#markup' => 'x', '#suffix' => Markup::create('<main>')]);
$add('prefix_only_no_content', ['#prefix' => '<p>', '#suffix' => '</p>']);
$add('prefix_on_child', ['c' => ['#prefix' => '[', '#markup' => 'c', '#suffix' => ']'], '#prefix' => '{', '#suffix' => '}']);

// 4. Children and weights.
$add('children_no_weights', ['a' => ['#markup' => 'A'], 'b' => ['#markup' => 'B'], 'c' => ['#markup' => 'C']]);
$add('children_weights', ['a' => ['#markup' => 'A', '#weight' => 2], 'b' => ['#markup' => 'B', '#weight' => -1], 'c' => ['#markup' => 'C']]);
$add('children_equal_weights', ['a' => ['#markup' => 'A', '#weight' => 1], 'b' => ['#markup' => 'B', '#weight' => 1], 'c' => ['#markup' => 'C', '#weight' => 1], 'd' => ['#markup' => 'D']]);
$add('children_float_weights', ['a' => ['#markup' => 'A', '#weight' => 0.5], 'b' => ['#markup' => 'B', '#weight' => 0.25], 'c' => ['#markup' => 'C', '#weight' => 0.0005], 'd' => ['#markup' => 'D', '#weight' => 0.0001], 'e' => ['#markup' => 'E']]);
$add('children_negative_float', ['a' => ['#markup' => 'A', '#weight' => -0.0001], 'b' => ['#markup' => 'B'], 'c' => ['#markup' => 'C', '#weight' => -0.001]]);
$add('children_string_weights', ['a' => ['#markup' => 'A', '#weight' => '10'], 'b' => ['#markup' => 'B', '#weight' => '9'], 'c' => ['#markup' => 'C', '#weight' => '-2.5']]);
$add('children_int_keys', [3 => ['#markup' => '3'], 1 => ['#markup' => '1', '#weight' => 5], 2 => ['#markup' => '2']]);
$add('children_mixed_keys', ['#markup' => 'M', 'x' => ['#markup' => 'X'], 0 => ['#markup' => '0', '#weight' => -1], 'y' => ['#markup' => 'Y', '#weight' => -1]]);
$add('children_sorted_true', ['#sorted' => TRUE, 'a' => ['#markup' => 'A', '#weight' => 2], 'b' => ['#markup' => 'B', '#weight' => -1]]);
$add('children_sorted_false', ['#sorted' => FALSE, 'a' => ['#markup' => 'A', '#weight' => 2], 'b' => ['#markup' => 'B', '#weight' => -1]]);
$add('children_null_child', ['a' => ['#markup' => 'A'], 'b' => NULL, 'c' => ['#markup' => 'C']]);
$add('children_empty_child', ['a' => ['#markup' => 'A'], 'b' => [], 'c' => ['#markup' => 'C']]);
$add('children_with_markup', ['#markup' => '<p>own</p>', 'a' => ['#markup' => 'A']]);
$add('children_big_weights', ['a' => ['#markup' => 'A', '#weight' => 1000000], 'b' => ['#markup' => 'B', '#weight' => -1000000], 'c' => ['#markup' => 'C', '#weight' => 999999.9999]]);
$add('children_deep', ['l1' => ['l2' => ['l3' => ['#markup' => 'deep', '#weight' => 1], 'l3b' => ['#markup' => 'b']], '#markup' => 'l1:']]);
$add('children_many', (function () {
  $b = [];
  for ($i = 0; $i < 12; $i++) {
    $b["k$i"] = ['#markup' => "$i,", '#weight' => ($i * 7) % 5 - 2];
  }
  return $b;
})());
$add('children_weight_true', ['a' => ['#markup' => 'A', '#weight' => TRUE], 'b' => ['#markup' => 'B']]);

// 5. #access.
$add('access_false', ['#access' => FALSE, '#markup' => 'hidden']);
$add('access_true', ['#access' => TRUE, '#markup' => 'shown']);
$add('access_child_false', ['a' => ['#markup' => 'A'], 'b' => ['#markup' => 'B', '#access' => FALSE, '#cache' => ['tags' => ['hidden_tag']]]]);
$add('access_result_allowed', ['#access' => AccessResult::allowed()->addCacheContexts(['user.roles'])->addCacheTags(['acc']), '#markup' => 'ok']);
$add('access_result_forbidden', ['#access' => AccessResult::forbidden()->addCacheContexts(['user.roles'])->addCacheTags(['acc']), '#markup' => 'no']);
$add('access_result_neutral', ['#access' => AccessResult::neutral()->setCacheMaxAge(30), '#markup' => 'no']);
$add('access_result_child_forbidden', ['a' => ['#markup' => 'A', '#cache' => ['tags' => ['a']]], 'b' => ['#access' => AccessResult::forbidden()->addCacheTags(['b_acc'])->setCacheMaxAge(60), '#markup' => 'B', '#cache' => ['tags' => ['b_own']]]]);
$add('access_result_child_allowed', ['b' => ['#access' => AccessResult::allowed()->addCacheTags(['b_acc']), '#markup' => 'B', '#cache' => ['tags' => ['b_own']]]]);

// 6. #printed.
$add('printed_root', ['#printed' => TRUE, '#markup' => 'x']);
$add('printed_child', ['a' => ['#printed' => TRUE, '#markup' => 'A', '#cache' => ['tags' => ['printed']]], 'b' => ['#markup' => 'B']]);
$add('printed_by_pre_render', ['#pre_render' => [$T . 'preRenderPrinted'], '#markup' => 'x', '#cache' => ['tags' => ['pp']], '#attached' => ['library' => ['core/a']]]);
$add('printed_by_pre_render_child', ['a' => ['#pre_render' => [$T . 'preRenderPrinted'], '#markup' => 'x', '#cache' => ['tags' => ['pp']]], 'b' => ['#markup' => 'B']]);

// 7. Callbacks.
$add('pre_render_upper', ['#pre_render' => [$T . 'preRenderUpper'], '#markup' => 'abc<b>x</b>']);
$add('pre_render_upper_safe', ['#pre_render' => [$T . 'preRenderUpper'], '#markup' => Markup::create('abc<main>x</main>')]);
$add('pre_render_add_child', ['#pre_render' => [$T . 'preRenderAddChild'], 'a' => ['#markup' => 'A']]);
$add('pre_render_attach', ['#pre_render' => [$T . 'preRenderAttach'], '#markup' => 'x', '#cache' => ['tags' => ['own']]]);
$add('pre_render_chain', ['#pre_render' => [$T . 'preRenderSetMarkup', $T . 'preRenderUpper'], '#markup' => 'x']);
$add('pre_render_set_markup', ['#pre_render' => [$T . 'preRenderSetMarkup']]);
$add('post_render_wrap', ['#post_render' => [$T . 'postRenderWrap'], '#markup' => 'x', '#prefix' => 'P', '#suffix' => 'S']);
$add('post_render_chain', ['#post_render' => [$T . 'postRenderWrap', $T . 'postRenderUpper'], 'a' => ['#markup' => 'a']]);
$add('post_render_child', ['a' => ['#post_render' => [$T . 'postRenderWrap'], '#markup' => '<script>x</script>y']]);
$add('pre_and_post', ['#pre_render' => [$T . 'preRenderAddChild'], '#post_render' => [$T . 'postRenderUpper'], 'a' => ['#markup' => 'a']]);

// 8. html_tag.
$add('html_tag_div', ['#type' => 'html_tag', '#tag' => 'div', '#value' => 'x']);
$add('html_tag_attributes', ['#type' => 'html_tag', '#tag' => 'p', '#attributes' => ['class' => ['a', 'b', 'a'], 'id' => 'i"d', 'data-x' => 'y&z', 'hidden' => TRUE, 'off' => FALSE], '#value' => 'v']);
$add('html_tag_void', ['#type' => 'html_tag', '#tag' => 'meta', '#attributes' => ['name' => 'n', 'content' => 'c']]);
$add('html_tag_void_value', ['#type' => 'html_tag', '#tag' => 'br', '#value' => 'ignored']);
$add('html_tag_null_value', ['#type' => 'html_tag', '#tag' => 'span']);
$add('html_tag_xss_value', ['#type' => 'html_tag', '#tag' => 'span', '#value' => '<script>x</script><em>e</em>']);
$add('html_tag_safe_value', ['#type' => 'html_tag', '#tag' => 'script', '#value' => Markup::create('var a = 1 < 2;')]);
$add('html_tag_noscript', ['#type' => 'html_tag', '#tag' => 'img', '#noscript' => TRUE, '#attributes' => ['src' => '/x.png']]);
$add('html_tag_prefix_suffix', ['#type' => 'html_tag', '#tag' => 'b', '#value' => 'v', '#prefix' => '<i>', '#suffix' => '</i>']);
$add('html_tag_children', ['#type' => 'html_tag', '#tag' => 'ul', 'a' => ['#type' => 'html_tag', '#tag' => 'li', '#value' => 'one'], 'b' => ['#type' => 'html_tag', '#tag' => 'li', '#value' => 'two', '#weight' => -1]]);
$add('html_tag_escaped_tag', ['#type' => 'html_tag', '#tag' => 'x"y', '#value' => 'v']);
$add('html_tag_attached', ['#type' => 'html_tag', '#tag' => 'div', '#value' => 'x', '#attached' => ['library' => ['core/drupal']]]);
$add('html_tag_attr_int', ['#type' => 'html_tag', '#tag' => 'td', '#attributes' => ['colspan' => 2, 'class' => 'single'], '#value' => '0']);
$add('html_tag_empty_attrs', ['#type' => 'html_tag', '#tag' => 'div', '#attributes' => [], '#value' => '']);

// 9. Containers.
$add('container_empty', ['#type' => 'container']);
$add('container_children', ['#type' => 'container', 'a' => ['#markup' => 'A'], 'b' => ['#markup' => 'B', '#weight' => -1]]);
$add('container_attributes', ['#type' => 'container', '#attributes' => ['class' => ['wrap'], 'id' => 'w'], 'a' => ['#markup' => 'A']]);
$add('container_nested', ['#type' => 'container', 'inner' => ['#type' => 'container', '#attributes' => ['class' => ['in']], 'x' => ['#plain_text' => '<x>']]]);
$add('container_optional_empty', ['#type' => 'container', '#optional' => TRUE]);
$add('container_optional_hidden_child', ['#type' => 'container', '#optional' => TRUE, 'a' => ['#markup' => 'A', '#access' => FALSE]]);
$add('container_optional_child', ['#type' => 'container', '#optional' => TRUE, 'a' => ['#markup' => 'A']]);
$add('container_markup', ['#type' => 'container', '#markup' => 'own']);
$add('container_prefix', ['#type' => 'container', '#prefix' => '<section>', '#suffix' => '</section>', 'a' => ['#markup' => 'A']]);
$add('theme_wrappers_container_override', ['#theme_wrappers' => ['container' => ['#attributes' => ['class' => ['over']]]], '#attributes' => ['class' => ['orig']], 'a' => ['#markup' => 'A']]);
$add('theme_wrappers_double', ['#theme_wrappers' => ['container', 'container'], 'a' => ['#markup' => 'A']]);
$add('container_deep_cache', ['#type' => 'container', 'a' => ['#type' => 'container', 'b' => ['#markup' => 'B', '#cache' => ['tags' => ['deep'], 'contexts' => ['url.path'], 'max-age' => 300]]], '#cache' => ['tags' => ['top']]]);

// 10. Cache metadata bubbling.
$add('cache_tags_root', ['#markup' => 'x', '#cache' => ['tags' => ['b', 'a', 'b']]]);
$add('cache_tags_children', ['#cache' => ['tags' => ['root']], 'a' => ['#markup' => 'A', '#cache' => ['tags' => ['ta', 'shared']]], 'b' => ['#markup' => 'B', '#cache' => ['tags' => ['shared', 'tb']]]]);
$add('cache_contexts_children', ['a' => ['#markup' => 'A', '#cache' => ['contexts' => ['url.path', 'user.roles']]], 'b' => ['#markup' => 'B', '#cache' => ['contexts' => ['theme', 'url.query_args']]]]);
$add('cache_max_age_min', ['a' => ['#markup' => 'A', '#cache' => ['max-age' => 600]], 'b' => ['#markup' => 'B', '#cache' => ['max-age' => 60]], 'c' => ['#markup' => 'C']]);
$add('cache_max_age_0_child', ['a' => ['#markup' => 'A', '#cache' => ['max-age' => 0]], 'b' => ['#markup' => 'B', '#cache' => ['max-age' => 60]]]);
$add('cache_max_age_root_0', ['#cache' => ['max-age' => 0], 'a' => ['#markup' => 'A', '#cache' => ['max-age' => 60]]]);
$add('cache_permanent_explicit', ['#markup' => 'x', '#cache' => ['max-age' => -1, 'tags' => []]]);
$add('cache_hidden_child_no_bubble', ['a' => ['#markup' => 'A', '#access' => FALSE, '#cache' => ['tags' => ['nob'], 'max-age' => 0]]]);
$add('cache_deep_mixed', ['#cache' => ['contexts' => ['url.path']], 'a' => ['b' => ['c' => ['#markup' => 'c', '#cache' => ['tags' => ['c'], 'contexts' => ['user'], 'max-age' => 5]], '#cache' => ['tags' => ['b']]], '#cache' => ['contexts' => ['user.roles'], 'max-age' => 50]]]);
$add('cache_contexts_dupes', ['#cache' => ['contexts' => ['theme', 'theme']], 'a' => ['#markup' => 'A', '#cache' => ['contexts' => ['theme', 'url.path']]]]);

// 11. #attached.
$add('attached_library', ['#markup' => 'x', '#attached' => ['library' => ['core/drupal', 'core/once']]]);
$add('attached_library_children', ['#attached' => ['library' => ['core/a']], 'a' => ['#markup' => 'A', '#attached' => ['library' => ['core/b', 'core/a']]], 'b' => ['#markup' => 'B', '#attached' => ['library' => ['core/c']]]]);
$add('attached_settings', ['#attached' => ['drupalSettings' => ['x' => ['a' => 1, 'list' => [1, 2]]]], 'a' => ['#markup' => 'A', '#attached' => ['drupalSettings' => ['x' => ['b' => 2, 'list' => [3]], 'y' => 'z']]]]);
$add('attached_settings_overwrite', ['#attached' => ['drupalSettings' => ['k' => 'root']], 'a' => ['#markup' => 'A', '#attached' => ['drupalSettings' => ['k' => 'child']]]]);
$add('attached_settings_int_keys', ['#attached' => ['drupalSettings' => ['l' => [5 => 'a', 7 => 'b']]], 'a' => ['#markup' => 'A', '#attached' => ['drupalSettings' => ['l' => [5 => 'c', 9 => 'd']]]]]);
$add('attached_other_keys', ['#attached' => ['html_head' => [[['#tag' => 'meta'], 'm1']], 'http_header' => [['X-A', 'a']]], 'a' => ['#markup' => 'A', '#attached' => ['html_head' => [[['#tag' => 'link'], 'm2']], 'http_header' => [['X-B', 'b']], 'feed' => [['/rss', 'RSS']]]]]);
$add('attached_merge_recursive_strings', ['#attached' => ['custom' => ['k' => 'v1']], 'a' => ['#markup' => 'A', '#attached' => ['custom' => ['k' => 'v2']]]]);
$add('attached_page_regions', ['#attached' => ['page_top' => ['a' => ['#markup' => 'top']]], 'a' => ['#markup' => 'A', '#attached' => ['page_bottom' => ['b' => ['#markup' => 'bot']], 'page_top' => ['c' => ['#markup' => 'top2']]]]]);
$add('attached_child_only', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/x'], 'drupalSettings' => ['s' => 1]]]]);
$add('attached_empty_child_attached', ['#attached' => ['library' => ['core/r']], 'a' => ['#markup' => 'A', '#attached' => []]]);

// 12. Lazy builders and placeholders.
$add('lazy_simple', ['#lazy_builder' => [$T . 'lazyText', ['hello', 3]]]);
$add('lazy_args_types', ['#lazy_builder' => [$T . 'lazyText', ['a&b', TRUE]]]);
$add('lazy_null_arg', ['#lazy_builder' => [$T . 'lazyText', ['n', NULL]]]);
$add('lazy_float_arg', ['#lazy_builder' => [$T . 'lazyText', ['f', 1.5]]]);
$add('lazy_meta', ['#lazy_builder' => [$T . 'lazyMeta', ['t1']], '#cache' => ['tags' => ['outer']]]);
$add('lazy_in_children', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/a']]], 'b' => ['#lazy_builder' => [$T . 'lazyMeta', ['t2']]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_max_age_0_auto', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/a']]], 'b' => ['#lazy_builder' => [$T . 'lazyText', ['m', 0]], '#cache' => ['max-age' => 0]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_returns_max_age_0', ['a' => ['#markup' => 'A'], 'b' => ['#lazy_builder' => [$T . 'lazyMaxAge0', ['x']]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_user_context_auto', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/a']]], 'b' => ['#lazy_builder' => [$T . 'lazyMeta', ['u']], '#cache' => ['contexts' => ['user']]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_session_context_auto', ['b' => ['#lazy_builder' => [$T . 'lazySession', []], '#cache' => ['contexts' => ['session']]], 'c' => ['#markup' => 'C', '#cache' => ['tags' => ['c']]]]);
$add('lazy_user_roles_no_auto', ['b' => ['#lazy_builder' => [$T . 'lazyMeta', ['r']], '#cache' => ['contexts' => ['user.roles']]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_user_and_permissions', ['b' => ['#lazy_builder' => [$T . 'lazyMeta', ['p']], '#cache' => ['contexts' => ['user.permissions', 'user']]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_create_placeholder_true', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/a']]], 'b' => ['#lazy_builder' => [$T . 'lazyMeta', ['cp']], '#create_placeholder' => TRUE], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_create_placeholder_false', ['a' => ['#markup' => 'A', '#attached' => ['library' => ['core/a']]], 'b' => ['#lazy_builder' => [$T . 'lazyMeta', ['nf']], '#create_placeholder' => FALSE, '#cache' => ['max-age' => 0]], 'c' => ['#markup' => 'C', '#attached' => ['library' => ['core/c']]]]);
$add('lazy_nested', ['#lazy_builder' => [$T . 'lazyNested', [2]]]);
$add('lazy_nested_placeholder', ['x' => ['#markup' => 'X'], 'n' => ['#lazy_builder' => [$T . 'lazyNested', [1]], '#create_placeholder' => TRUE]]);
$add('lazy_user_returned', ['a' => ['#markup' => 'A'], 'b' => ['#lazy_builder' => [$T . 'lazyUser', []]]]);
$add('lazy_empty_result', ['a' => ['#markup' => 'A'], 'b' => ['#lazy_builder' => [$T . 'lazyEmpty', []], '#create_placeholder' => TRUE]]);
$add('lazy_two_placeholders_settings', ['a' => ['#lazy_builder' => [$T . 'lazySettings', ['one']], '#create_placeholder' => TRUE], 'b' => ['#lazy_builder' => [$T . 'lazySettings', ['two']], '#create_placeholder' => TRUE], '#attached' => ['drupalSettings' => ['root' => TRUE, 'list' => ['r']]]]);
$add('lazy_same_placeholder_twice', ['a' => ['#lazy_builder' => [$T . 'lazyText', ['same', 1]], '#create_placeholder' => TRUE], 'b' => ['#lazy_builder' => [$T . 'lazyText', ['same', 1]], '#create_placeholder' => TRUE]]);
$add('lazy_weight', ['a' => ['#markup' => 'A'], 'b' => ['#lazy_builder' => [$T . 'lazyText', ['w', 2]], '#weight' => -5]]);
$add('lazy_root_max_age_0', ['#lazy_builder' => [$T . 'lazyText', ['root', 0]], '#cache' => ['max-age' => 0]]);
$add('lazy_in_container', ['#type' => 'container', 'b' => ['#lazy_builder' => [$T . 'lazyMeta', ['ct']], '#create_placeholder' => TRUE]]);
$add('lazy_with_prefix_parent', ['#prefix' => '<div>', '#suffix' => '</div>', 'b' => ['#lazy_builder' => [$T . 'lazyMaxAge0', ['pp']]]]);
$add('status_messages_empty', ['#type' => 'status_messages']);

// 13. Mixed.
$add('mixed_page_like', [
  '#cache' => ['tags' => ['page']],
  'header' => ['#type' => 'html_tag', '#tag' => 'header', '#value' => 'H', '#weight' => -10, '#attached' => ['library' => ['core/h']]],
  'content' => [
    '#type' => 'container',
    '#attributes' => ['class' => ['content']],
    'body' => ['#markup' => '<p>Body <script>x</script></p>', '#cache' => ['tags' => ['node:1'], 'contexts' => ['url.path']]],
    'lazy' => ['#lazy_builder' => [$T . 'lazyMeta', ['side']], '#create_placeholder' => TRUE],
    'secret' => ['#markup' => 'S', '#access' => FALSE],
  ],
  'footer' => ['#plain_text' => '© <2026>', '#weight' => 10, '#cache' => ['max-age' => 3600]],
]);
$add('mixed_weights_and_access', ['a' => ['#markup' => 'A', '#weight' => 3], 'b' => ['#markup' => 'B', '#weight' => 1, '#access' => FALSE], 'c' => ['#markup' => 'C', '#weight' => 2, '#prefix' => '(', '#suffix' => ')']]);

$results = [];
$renderer = \Drupal::service('renderer');
foreach ($cases as [$name, $build]) {
  $input = rr_enc($build);
  $b = $build;
  try {
    $output = (string) $renderer->renderInIsolation($b);
    $results[] = [
      'name' => $name,
      'input' => $input,
      'output' => $output,
      'cache' => $b['#cache'] ?? NULL,
      'attached' => rr_enc($b['#attached'] ?? NULL),
    ];
  }
  catch (\Throwable $e) {
    $results[] = ['name' => $name, 'input' => $input, 'exception' => get_class($e) . ': ' . $e->getMessage()];
  }
}
file_put_contents("$out_dir/render_cases.json", rr_json($results));

// render() in a render context: placeholders stay in #attached.
$partial = [];
$partial_cases = [
  'auto_max_age_0' => ['a' => ['#markup' => 'A'], 'b' => ['#lazy_builder' => [$T . 'lazyText', ['m', 0]], '#cache' => ['max-age' => 0]]],
  'create_placeholder' => ['b' => ['#lazy_builder' => [$T . 'lazyMeta', ['cp']], '#create_placeholder' => TRUE]],
  'cache_order' => ['b' => ['#cache' => ['tags' => ['z', 'a'], 'contexts' => ['user', 'url.path'], 'max-age' => 0], '#lazy_builder' => [$T . 'lazyText', ['o', 1]]]],
  'denylist' => ['b' => ['#lazy_builder' => [$T . 'lazyText', ['d', 1]], '#create_placeholder' => TRUE, '#placeholder_strategy_denylist' => ['X' => TRUE]]],
  'preview' => ['b' => ['#lazy_builder' => [$T . 'lazyText', ['pv', 2]], '#create_placeholder' => TRUE, '#lazy_builder_preview' => ['#markup' => 'loading']]],
  'args' => ['b' => ['#lazy_builder' => [$T . 'lazyText', ['a b&c=d', -7]], '#create_placeholder' => TRUE]],
  'status_messages' => ['m' => ['#type' => 'status_messages']],
];
foreach ($partial_cases as $name => $build) {
  $input = rr_enc($build);
  $b = $build;
  $ctx = new RenderContext();
  $output = $renderer->executeInRenderContext($ctx, function () use (&$b, $renderer) {
    return (string) $renderer->render($b);
  });
  // BigPipeStrategy::generateBigPipePlaceholderId() for each placeholder.
  $ids = [];
  $method = new \ReflectionMethod(\Drupal\big_pipe\Render\Placeholder\BigPipeStrategy::class, 'generateBigPipePlaceholderId');
  foreach ($b['#attached']['placeholders'] ?? [] as $placeholder => $render_array) {
    $ids[$placeholder] = $method->invoke(NULL, $placeholder, $render_array);
  }
  $partial[] = ['name' => $name, 'input' => $input, 'output' => $output, 'cache' => $b['#cache'], 'attached' => rr_enc($b['#attached']), 'big_pipe_ids' => $ids];
}
file_put_contents("$out_dir/render_partial.json", rr_json($partial));

// Render cache.
$cm = \Drupal::service('cache_contexts_manager');
$required = \Drupal::getContainer()->getParameter('renderer.config')['required_cache_contexts'];
$bin = \Drupal::cache('render');
$cache_cases = [
  'keys_only' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'keys_only']]],
  'with_contexts' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'ctx'], 'contexts' => ['url.query_args', 'user.roles'], 'tags' => ['t1']]],
  'bubbled_context' => ['#cache' => ['keys' => ['rupal_render_fixture', 'bubbled']], 'a' => ['#markup' => 'first', '#cache' => ['contexts' => ['url.path'], 'tags' => ['child']]]],
  'max_age' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'max_age'], 'max-age' => 300]],
  'max_age_0' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'max_age_0'], 'max-age' => 0]],
  'attached' => ['#markup' => 'first', '#attached' => ['library' => ['core/drupal']], '#cache' => ['keys' => ['rupal_render_fixture', 'attached']]],
  'child_keys' => ['outer' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'child_keys']]], 'other' => ['#markup' => '-x']],
  'optimized' => ['#markup' => 'first', '#cache' => ['keys' => ['rupal_render_fixture', 'optimized'], 'contexts' => ['user.roles', 'user']]],
  // Lazy builder with keys whose result has the 'user' context:
  // PlaceholderingRenderCache::set() turns it into a placeholder.
  'lazy_keyed_user' => ['outer' => ['#lazy_builder' => [$T . 'lazyUser', []], '#cache' => ['keys' => ['rupal_render_fixture', 'lazy_keyed_user']]], 'other' => ['#markup' => '-x']],
  'lazy_keyed_meta' => ['outer' => ['#lazy_builder' => [$T . 'lazyMeta', ['k']], '#cache' => ['keys' => ['rupal_render_fixture', 'lazy_keyed_meta']]], 'other' => ['#markup' => '-x']],
  'lazy_keyed_max_age_0' => ['outer' => ['#lazy_builder' => [$T . 'lazyMaxAge0', ['k0']], '#cache' => ['keys' => ['rupal_render_fixture', 'lazy_keyed_max_age_0']]], 'other' => ['#markup' => '-x']],
];
$all_contexts = ['url.query_args', 'user.roles', 'url.path', 'user', 'languages:language_interface', 'theme', 'user.permissions'];
$context_values = [];
foreach ($all_contexts as $c) {
  $context_values[$c] = substr($cm->convertTokensToKeys([$c])->getKeys()[0], strlen("[$c]="));
}
$cache_results = [];
foreach ($cache_cases as $name => $build) {
  // Find the element with keys.
  $el = isset($build['#cache']['keys']) ? $build : $build['outer'];
  $initial_contexts = array_values(array_unique(array_merge($el['#cache']['contexts'] ?? [], $required)));
  $initial_cid = implode(':', array_merge($el['#cache']['keys'], $cm->convertTokensToKeys($initial_contexts)->getKeys()));
  $bin->delete($initial_cid);
  $first = $build;
  $out1 = (string) $renderer->renderInIsolation($first);
  $el1 = isset($first['#cache']['keys']) ? $first : $first['outer'];
  $final_cid = implode(':', array_merge($el['#cache']['keys'], $cm->convertTokensToKeys($el1['#cache']['contexts'])->getKeys()));
  $initial_item = $bin->get($initial_cid);
  $final_item = $bin->get($final_cid);
  // Second render: other markup, same keys.
  $second = $build;
  if (isset($second['#cache']['keys'])) {
    if (isset($second['#markup'])) {
      $second['#markup'] = 'second';
    }
    if (isset($second['a'])) {
      $second['a']['#markup'] = 'second';
    }
  }
  else {
    if (isset($second['outer']['#markup'])) {
      $second['outer']['#markup'] = 'second';
    }
  }
  $out2 = (string) $renderer->renderInIsolation($second);
  $cache_results[] = [
    'name' => $name,
    'input' => rr_enc($build),
    'output_first' => $out1,
    'output_second' => $out2,
    'initial_cid' => $initial_cid,
    'final_cid' => $final_cid,
    'initial_item' => $initial_item ? (is_object($initial_item->data) ? ['redirect' => $initial_item->data->getCacheContexts()] : ['data' => rr_enc($initial_item->data), 'tags' => $initial_item->tags, 'expire' => $initial_item->expire]) : NULL,
    'final_item' => $final_item ? (is_object($final_item->data) ? ['redirect' => $final_item->data->getCacheContexts()] : ['data' => rr_enc($final_item->data), 'tags' => $final_item->tags, 'expire' => $final_item->expire]) : NULL,
    'cache_first' => $first['#cache'],
    'cache_second' => $second['#cache'],
  ];
  $bin->delete($initial_cid);
  $bin->delete($final_cid);
}
file_put_contents("$out_dir/render_cache.json", rr_json([
  'required_cache_contexts' => $required,
  'context_values' => $context_values,
  'request_time' => \Drupal::time()->getRequestTime(),
  'cases' => $cache_results,
]));

// Element info.
$info = [];
$eim = \Drupal::service('plugin.manager.element_info');
foreach (['html_tag', 'container', 'link', 'status_messages', 'page', 'html', 'inline_template', 'no_such_type'] as $type) {
  // 'core': the plugin's getInfo() + #type + #defaults_loaded, before
  // hook_element_info_alter() (modules, the active theme). 'site': getInfo()
  // of the manager on the reference site (with the alters).
  $core = NULL;
  if ($eim->hasDefinition($type)) {
    $core = $eim->createInstance($type)->getInfo();
    $core['#type'] = $type;
  }
  $core = ($core ?? []) + ['#defaults_loaded' => TRUE];
  $info[$type] = ['core' => rr_enc($core), 'site' => rr_enc($eim->getInfo($type))];
}
file_put_contents("$out_dir/element_info.json", rr_json($info));

// Element::children() order.
$orders = [];
$weight_sets = [
  [0, 0, 0],
  [1, -1, 0],
  [0.5, 0.25, 0.0005, 0.0001, NULL],
  [-0.0001, NULL, -0.001],
  ['10', '9', '-2.5'],
  [0.0004, 0.0001, 0.0009],
  [1.0005, 1.0001, 1],
  [PHP_INT_MAX, -5, 0],
  [3, 3, 2, 2, 1, 1],
  [NULL, NULL, -1, NULL],
  [TRUE, FALSE, NULL],
  [1e10, 1e-10, -1e10],
];
foreach ($weight_sets as $set) {
  foreach ([TRUE, FALSE] as $sort) {
    $el = ['#markup' => 'x'];
    foreach ($set as $i => $w) {
      $el["k$i"] = $w === NULL ? [] : ['#weight' => $w];
    }
    $orders[] = ['weights' => $set, 'sort' => $sort, 'children' => Element::children($el, $sort), 'sorted' => $el['#sorted'] ?? NULL];
  }
}
file_put_contents("$out_dir/children_order.json", rr_json($orders));
echo count($results), " render cases, ", count($partial), " partial, ", count($cache_results), " cache, ", count($orders), " orders\n";
