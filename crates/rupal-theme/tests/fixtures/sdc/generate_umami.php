<?php

/**
 * @file
 * Golden renders of the umami theme's single-directory components:
 * theme components, `componentMetadata.path` with
 * `source()`, empty template blocks, a slot without a block.
 *
 * Run on a demo_umami scratch site (generate.sh umami <site>):
 * `drush --uri=http://<site> php:script generate_umami.php -- <out.json>`.
 */

use Drupal\Core\Template\Attribute;

$out = $extra[0] ?? '/tmp/sdc-umami.json';

$theme_name = 'umami';
$active = \Drupal::service('theme.initialization')->initTheme($theme_name);
\Drupal::theme()->setActiveTheme($active);

function sdc_umami_plain($v) {
  if ($v instanceof Attribute) {
    return ['__attribute' => sdc_umami_plain($v->toArray())];
  }
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return ['__markup' => (string) $v];
  }
  if (is_array($v)) {
    $o = [];
    foreach ($v as $k => $x) {
      $o[$k] = sdc_umami_plain($x);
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

$add('badge_icon', $c('umami:badge', ['icon' => 'timer'], ['label' => 'Prep time', 'text' => ['#markup' => '<strong>10</strong> minutes']]));
$add('badge_no_icon', $c('umami:badge', [], ['text' => 'Easy']));
$add('badge_embed_twig', $it("{% embed 'umami:badge' with {icon: 'serves'} %}{% block label %}Servings{% endblock %}{% block text %}4{% endblock %}{% endembed %}"));
$add('title', $c('umami:title', ['label' => 'Recipes', 'html_tag' => 'h1']));
$add('title_default_tag', $c('umami:title', ['label' => 'Articles', 'attributes' => ['class' => ['extra']]]));
$add('card', $c('umami:card', ['html_tag' => 'div'], ['content' => ['#markup' => '<p>Card body</p>']]));
$add('card_default_tag', $c('umami:card', [], ['content' => 'Plain card']));
$add('read_more', $c('umami:read-more', ['url' => '/en/recipes'], ['text' => 'View recipe', 'a11y' => 'about Deep mediterranean quiche']));
$add('branding', $c('umami:branding', ['site_logo' => '/core/profiles/demo_umami/themes/umami/logo.svg', 'url' => '/en'], ['site_name' => 'Umami Food Magazine']));
$add('branding_no_logo', $c('umami:branding', ['url' => '/'], ['site_name' => 'Umami', 'site_slogan' => 'Food']));
$add('disclaimer', $c('umami:disclaimer', [], ['disclaimer' => ['#markup' => '<strong>Umami</strong> is a fictional magazine.'], 'copyright' => '© 2026']));
$add('footer_block_slot', $c('umami:footer-block', [], ['content' => ['#markup' => '<h2>Get in touch</h2>']]));
$add('footer_block_image_prop', $c('umami:footer-block', ['image' => 'img'], ['content' => 'Text']));
$add('banner_unused_slot', $c('umami:banner', [], ['content' => 'Not printed', 'image' => ['#markup' => '<img src="/x.png" alt="">']]));
$add('header', $c('umami:header', [], ['logo' => ['#markup' => 'LOGO'], 'dropdown' => ['#markup' => '<nav>menu</nav>']]));

$renderer = \Drupal::service('renderer');
$results = [];
foreach ($cases as $case) {
  \Drupal\Component\Utility\Html::resetSeenIds();
  $build = $case['input'];
  try {
    $html = (string) $renderer->renderInIsolation($build);
    $results[] = [
      'name' => $case['name'],
      'input' => sdc_umami_plain($case['input']),
      'output' => $html,
      'cache' => sdc_umami_plain($build['#cache'] ?? NULL),
      'attached' => sdc_umami_plain($build['#attached'] ?? NULL),
    ];
  }
  catch (\Throwable $e) {
    $results[] = ['name' => $case['name'], 'input' => sdc_umami_plain($case['input']), 'exception' => get_class($e) . ': ' . $e->getMessage()];
  }
}

$data = [
  'drupal' => \Drupal::VERSION,
  'theme' => $theme_name,
  'results' => $results,
];
file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
$fails = count(array_filter($results, fn($r) => isset($r['exception'])));
echo count($results) . " cases, $fails exceptions\n";
