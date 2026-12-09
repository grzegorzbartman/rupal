<?php

/**
 * @file
 * Golden fixture generator for spike S1 (rupal-twig).
 *
 * Renders each fixture case with the PHP Twig engine of Drupal 12.0.0-rc1.
 * A case is <name>.json: {"source": "<path from web/>", "vars": {...}}.
 * The script writes <name>.html next to it.
 *
 * Run in the DDEV web container (see generate.sh):
 *   php generate.php <fixtures-dir> [<extra-templates-dir>]
 *
 * JSON conventions for values that are PHP objects:
 * - {"__attribute": {...}} -> new Attribute([...])
 * - {"__markup": "..."}    -> Markup::create('...') (safe string)
 * - {"__url": "/path"}     -> Url::fromUserInput('/path')
 * - any other object       -> PHP array (render arrays use '#' keys)
 */

use Drupal\Core\DrupalKernel;
use Drupal\Core\Render\Markup;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\Template\Attribute;
use Drupal\Core\Url;
use Symfony\Component\HttpFoundation\Request;

$dir = realpath($argv[1] ?? __DIR__);
$extra_dir = empty($argv[2]) ? NULL : realpath($argv[2]);
chdir('/var/www/html/web');
$autoloader = require 'autoload.php';
$request = Request::create('/');
$kernel = DrupalKernel::createFromRequest($request, $autoloader, 'prod');
$kernel->boot();
$kernel->preHandle($request);
\Drupal::requestStack()->push($request);

// Use Stark: it has no template overrides, so 'block.html.twig' and
// 'field.html.twig' resolve to the module templates.
$theme = \Drupal::service('theme.initialization')->initTheme('stark');
\Drupal::theme()->setActiveTheme($theme);

/**
 * Converts decoded JSON to the PHP values that the template expects.
 */
function rupal_s1_convert($value) {
  if (!is_array($value)) {
    return $value;
  }
  if (array_key_exists('__attribute', $value)) {
    return new Attribute(rupal_s1_convert($value['__attribute']));
  }
  if (array_key_exists('__markup', $value)) {
    return Markup::create($value['__markup']);
  }
  if (array_key_exists('__url', $value)) {
    return Url::fromUserInput($value['__url']);
  }
  $out = [];
  foreach ($value as $k => $v) {
    $out[$k] = rupal_s1_convert($v);
  }
  return $out;
}

$twig = \Drupal::service('twig');
$renderer = \Drupal::service('renderer');
// Optional: a folder with extra (synthetic) templates, loaded by name.
if ($extra_dir) {
  $twig->getLoader()->addLoader(new \Twig\Loader\FilesystemLoader($extra_dir));
}
$files = glob($dir . '/*.json');
sort($files);
foreach ($files as $file) {
  $case = json_decode(file_get_contents($file), TRUE, 512, JSON_THROW_ON_ERROR);
  $vars = rupal_s1_convert($case['vars'] ?? []);
  try {
    $html = $renderer->executeInRenderContext(new RenderContext(), function () use ($twig, $case, $vars) {
      return $twig->load($case['source'])->render($vars);
    });
    file_put_contents(substr($file, 0, -5) . '.html', $html);
    echo 'ok   ', basename($file), "\n";
  }
  catch (\Throwable $e) {
    echo 'FAIL ', basename($file), ': ', $e->getMessage(), "\n";
  }
}
