<?php

/**
 * @file
 * Golden data of outbound URL generation with languages: 50 routes of the lang-scratch site's router table (every n-th route
 * by name, sample parameters) × the languages en, de, pl, each relative and
 * absolute: `Url::fromRoute($name, $params)->setOption('language', $l)
 * ->toString(TRUE)` (URL and cache contexts, or the exception class).
 *
 * Run on the scratch site only (never on rupal-ref):
 *   ddev drush --uri=http://lang-scratch php:script lang-url-generate.php > url_generation.json
 * (modules/language/tests/fixtures/generate.sh does this).
 */

use Drupal\Core\Url;

function lang_plain($value) {
  if (is_object($value)) {
    return ['__object' => get_class($value)];
  }
  if (is_array($value)) {
    $out = [];
    foreach ($value as $k => $v) {
      $out[$k] = lang_plain($v);
    }
    return $out;
  }
  return $value;
}

function lang_map(array $a) {
  return $a === [] ? new \stdClass() : lang_plain($a);
}

function lang_sample(?string $requirement): string {
  if ($requirement === NULL) {
    return 'abc';
  }
  foreach (['1', 'abc', 'article', 'html', 'en', 'ajax', 'nojs', 'public', '0', 'x-y'] as $c) {
    if (@preg_match('{^(?:' . $requirement . ')$}Du', $c)) {
      return $c;
    }
  }
  return 'x1';
}

$provider = \Drupal::service('router.route_provider');
$all = iterator_to_array($provider->getAllRoutes());
ksort($all, SORT_STRING);
$names = array_keys($all);
$step = max(1, intdiv(count($names), 50));
$picked = [];
for ($i = 0; $i < count($names) && count($picked) < 50; $i += $step) {
  $picked[] = $names[$i];
}

$routes = [];
$cases = [];
$lm = \Drupal::languageManager();
foreach ($picked as $name) {
  $route = $all[$name];
  $routes[] = [
    'name' => $name,
    'path' => $route->getPath(),
    'host' => $route->getHost(),
    'schemes' => $route->getSchemes(),
    'methods' => $route->getMethods(),
    'condition' => $route->getCondition(),
    'defaults' => lang_map($route->getDefaults()),
    'requirements' => lang_map($route->getRequirements()),
    'options' => lang_map($route->getOptions()),
  ];
  $params = [];
  foreach ($route->compile()->getPathVariables() as $var) {
    if ($route->hasDefault($var)) {
      continue;
    }
    $params[$var] = lang_sample($route->getRequirement($var));
  }
  foreach (['en', 'de', 'pl'] as $langcode) {
    foreach ([FALSE, TRUE] as $absolute) {
      $case = [
        'route' => $name,
        'parameters' => lang_map($params),
        'language' => $langcode,
        'absolute' => $absolute,
      ];
      try {
        $generated = Url::fromRoute($name, $params)
          ->setOption('language', $lm->getLanguage($langcode))
          ->setAbsolute($absolute)
          ->toString(TRUE);
        $case['url'] = $generated->getGeneratedUrl();
        $contexts = $generated->getCacheContexts();
        sort($contexts);
        $case['cache_contexts'] = $contexts;
      }
      catch (\Throwable $e) {
        $case['exception'] = get_class($e);
      }
      $cases[] = $case;
    }
  }
}

$config = \Drupal::config('language.negotiation')->getRawData();
unset($config['_core']);
echo json_encode([
  'host' => \Drupal::request()->getHost(),
  'url_language' => $lm->getCurrentLanguage('language_url')->getId(),
  'languages' => array_keys($lm->getLanguages()),
  'negotiation' => $config,
  'routes' => $routes,
  'cases' => $cases,
], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
