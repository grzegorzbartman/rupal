<?php

/**
 * @file
 * Golden fixtures for the Rupal URL generator (Drupal 12.0.0-rc1).
 *
 * Run in the DDEV reference site with Drush (see generate.sh):
 *   ddev drush php:script rupal-spikes/url/generate.php -- <out.json>
 *
 * For each case: Url::fromRoute(...) or Url::fromUri(...), then
 * toString(TRUE). Records the generated string and cache contexts, or the
 * exception class and message, and the Url object (routed, route name,
 * route parameters, options) for fromUri. Two request contexts: a site at the
 * root of http://example.com and a site in a subfolder with the script name
 * in the URL (https://example.org:8443/sub/index.php).
 *
 * Read-only for the site: the request is pushed on the request stack and the
 * router request context is changed only in this process.
 */

use Drupal\Core\Url;
use Symfony\Component\HttpFoundation\Request;

$out = $extra[0] ?? '';
if ($out === '') {
  fwrite(STDERR, "usage: generate.php -- <out.json>\n");
  exit(1);
}

function rupal_url_plain($value) {
  if (is_object($value)) {
    return ['__object' => get_class($value)];
  }
  if (is_array($value)) {
    if ($value === []) {
      return new \stdClass();
    }
    $out = [];
    foreach ($value as $k => $v) {
      $out[$k] = rupal_url_plain($v);
    }
    return $out;
  }
  return $value;
}

function rupal_url_context(string $name): array {
  if ($name === 'root') {
    $request = Request::create('http://example.com/node');
  }
  else {
    $request = Request::create('https://example.org:8443/sub/index.php/node', 'GET', [], [], [], [
      'SCRIPT_NAME' => '/sub/index.php',
      'SCRIPT_FILENAME' => '/var/www/html/web/sub/index.php',
      'PHP_SELF' => '/sub/index.php/node',
    ]);
  }
  \Drupal::requestStack()->push($request);
  $context = \Drupal::service('router.request_context');
  $context->fromRequest($request);
  return [
    'name' => $name,
    'base_url' => $context->getBaseUrl(),
    'base_path' => $request->getBasePath(),
    'script_name' => $request->getScriptName(),
    'scheme' => $context->getScheme(),
    'host' => $context->getHost(),
    'http_port' => $context->getHttpPort(),
    'https_port' => $context->getHttpsPort(),
  ];
}

function rupal_url_run(callable $make): array {
  try {
    $url = $make();
    $result = [];
    $result['routed'] = $url->isRouted();
    if ($url->isRouted()) {
      $result['route_name'] = $url->getRouteName();
      $result['route_parameters'] = rupal_url_plain($url->getRouteParameters());
    }
    else {
      $result['uri'] = $url->getUri();
      $result['external'] = $url->isExternal();
    }
    $result['options'] = rupal_url_plain($url->getOptions());
    $generated = $url->toString(TRUE);
    $result['url'] = $generated->getGeneratedUrl();
    $result['cache_contexts'] = $generated->getCacheContexts();
    return $result;
  }
  catch (\Throwable $e) {
    return ['exception' => get_class($e), 'message' => $e->getMessage()];
  }
}

$provider = \Drupal::service('router.route_provider');
$routes = iterator_to_array($provider->getAllRoutes());
ksort($routes, SORT_STRING);

$option_sets = [
  [],
  ['query' => ['a' => 'b', 'c' => ['d' => 'e f', 'g' => NULL]]],
  ['fragment' => ' frag '],
  ['absolute' => TRUE],
  ['absolute' => TRUE, 'https' => FALSE, 'query' => ['x' => '1/2']],
  ['base_url' => 'http://base.example', 'https' => TRUE, 'prefix' => 'en/'],
];

$sample = function (string $var, ?string $req): string {
  foreach (['1', 'abc', 'article', 'html', 'en', 'nojs', 'public', '0', 'x-y'] as $c) {
    if ($req === NULL || @preg_match('#^' . $req . '$#', $c)) {
      return $c;
    }
  }
  return 'x1';
};

$cases = [];
// 1. Each route of the router table with sample parameters.
$i = 0;
foreach ($routes as $name => $route) {
  $compiled = $route->compile();
  $params = [];
  foreach ($compiled->getVariables() as $var) {
    $params[$var] = $sample($var, $route->getRequirement($var));
  }
  $options = $option_sets[$i % count($option_sets)];
  $cases[] = ['kind' => 'route', 'context' => 'root', 'name' => $name, 'params' => $params, 'options' => $options];
  $i++;
}

// 2. Edge cases of fromRoute.
$edge = [
  ['<front>', [], []],
  ['<front>', [], ['query' => ['q' => 'x'], 'fragment' => 'top']],
  ['<front>', [], ['absolute' => TRUE]],
  ['<front>', [], ['prefix' => 'en/']],
  ['<none>', [], []],
  ['<none>', [], ['fragment' => 'a']],
  ['<none>', [], ['query' => ['a' => 1], 'fragment' => '  ']],
  ['<nolink>', [], []],
  ['<button>', [], ['query' => ['a' => 'b']]],
  ['<current>', [], []],
  ['<current>', ['x' => 'y'], []],
  ['entity.node.canonical', ['node' => 5], []],
  ['entity.node.canonical', ['node' => '5', 'extra' => 'v'], []],
  ['entity.node.canonical', ['node' => 'abc'], []],
  ['entity.node.canonical', [], []],
  ['entity.node.edit_form', ['node' => 3], ['query' => ['destination' => '/admin/content']]],
  ['entity.user.canonical', ['user' => 1], ['absolute' => TRUE, 'https' => TRUE]],
  ['system.admin_content', [], []],
  ['system.admin_content', ['type' => 'all'], []],
  ['system.files', ['scheme' => 'private', 'filepath' => 'a/b c.txt'], []],
  ['system.files', ['scheme' => 'private'], []],
  ['system.private_file_download', ['filepath' => 'x/../y.txt'], []],
  ['system.private_file_download', ['filepath' => '..'], []],
  ['system.private_file_download', ['filepath' => 'a/./b'], []],
  ['system.private_file_download', ['filepath' => 'ä ö/€'], []],
  ['system.private_file_download', ['filepath' => '/leading'], []],
  ['user.login', [], ['query' => ['destination' => 'node/1?x=1&y=2']]],
  ['user.login', [], ['path_processing' => FALSE]],
  ['user.login', [], ['query' => 'not-an-array']],
  ['user.login', [], ['fragment' => '']],
  ['user.login', [], ['fragment' => '0']],
  ['user.login', [], ['query' => ['a' => TRUE, 'b' => FALSE, 'c' => 1.5, 'd' => 0]]],
  ['user.login', [], ['query' => ['list' => ['x', 'y'], 'sp ace' => 'v&w=z']]],
  ['user.login', [], ['prefix' => 'fr/', 'absolute' => TRUE]],
  ['user.login', [], ['base_url' => 'https://b.example/dir', 'https' => FALSE]],
  ['user.reset', ['uid' => 1, 'timestamp' => 123, 'hash' => 'a+b/c'], []],
  ['user.reset', ['uid' => 1, 'timestamp' => 123], []],
  ['no.such.route', [], []],
  ['entity.taxonomy_vocabulary.overview_form', ['taxonomy_vocabulary' => 'tags'], []],
  ['view.content.page_1', [], ['query' => ['type' => 'article']]],
  ['image.style_public', ['image_style' => 'thumbnail', 'scheme' => 'public'], []],
  ['image.style_public', ['image_style' => 'thumbnail', 'scheme' => 'public', 'file' => 'x.png'], []],
];
foreach (['root', 'sub'] as $ctx) {
  foreach ($edge as [$name, $params, $options]) {
    $cases[] = ['kind' => 'route', 'context' => $ctx, 'name' => $name, 'params' => $params, 'options' => $options];
  }
}

// 3. Url::fromUri().
$uris = [
  ['internal:/node/1', []],
  ['internal:/node/999999', []],
  ['internal:/', []],
  ['internal:', []],
  ['internal:#top', []],
  ['internal:?a=b', []],
  ['internal:/admin/content?type=page#x', []],
  ['internal:/admin/content', ['query' => ['type' => 'article', 'status' => 1]]],
  ['internal:/user/login?destination=/node/1', ['query' => ['destination' => '/x']]],
  ['internal:/does/not/exist', []],
  ['internal:/does/not/exist', ['absolute' => TRUE]],
  ['internal:/sites/default/files/a b.png', []],
  ['internal:node/1', []],
  ['internal://example.com', []],
  ['internal:/<front>', []],
  ['internal:/user/1', []],
  ['internal:/node/add/article', []],
  ['internal:/core/misc/drupal.js', []],
  ['base:core/misc/drupal.js', []],
  ['base:/core/misc/drupal.js', []],
  ['base:robots.txt', ['absolute' => TRUE]],
  ['base:robots.txt', ['absolute' => TRUE, 'https' => TRUE]],
  ['base:', []],
  ['base:1x', []],
  ['base:a b/ä.txt', ['query' => ['x' => 'y'], 'fragment' => 'f']],
  ['base:index.php', ['prefix' => 'en/']],
  ['base:/', ['path_processing' => FALSE]],
  ['entity:node/1', []],
  ['entity:node/1', ['absolute' => TRUE]],
  ['entity:user/1', ['fragment' => 'main']],
  ['entity:node/', []],
  ['entity:node', []],
  ['entity:taxonomy_term/3?x=1#f', []],
  ['entity:unknown_type/1', []],
  ['route:system.admin', []],
  ['route:entity.node.canonical;node=7', []],
  ['route:entity.node.canonical;node=7&extra=1', ['query' => ['q' => 'r']]],
  ['route:entity.node.canonical', []],
  ['route:', []],
  ['route:<nolink>', []],
  ['route:<front>#x', []],
  ['https://www.drupal.org', []],
  ['https://www.drupal.org/a?b=c#d', []],
  ['https://www.drupal.org/a?b=c#d', ['query' => ['e' => 'f'], 'fragment' => 'g']],
  ['http://example.com/x', ['https' => TRUE]],
  ['https://example.com/x', ['https' => FALSE, 'absolute' => TRUE]],
  ['//example.com/x', []],
  ['mailto:someone@example.com', []],
  ['tel:+123', []],
  ['javascript:alert(1)', []],
  ['ftp://example.com/f', []],
  ['no-scheme', []],
  ['/relative', []],
  ['http:///bad', []],
];
foreach (['root', 'sub'] as $ctx) {
  foreach ($uris as [$uri, $options]) {
    $cases[] = ['kind' => 'uri', 'context' => $ctx, 'uri' => $uri, 'options' => $options];
  }
}

$contexts = [];
$results = [];
foreach (['root', 'sub'] as $ctx) {
  $contexts[$ctx] = rupal_url_context($ctx);
  foreach ($cases as $n => $case) {
    if ($case['context'] !== $ctx) {
      continue;
    }
    if ($case['kind'] === 'route') {
      $results[$n] = rupal_url_run(fn() => Url::fromRoute($case['name'], $case['params'], $case['options']));
    }
    else {
      $results[$n] = rupal_url_run(fn() => Url::fromUri($case['uri'], $case['options']));
    }
  }
  \Drupal::requestStack()->pop();
}
$list = [];
foreach ($cases as $n => $case) {
  $case['params'] = rupal_url_plain($case['params'] ?? []);
  $case['options'] = rupal_url_plain($case['options']);
  $list[] = $case + ['result' => $results[$n]];
}
$aliases = (int) \Drupal::database()->query('SELECT COUNT(*) FROM {path_alias}')->fetchField();
$data = [
  'drupal' => \Drupal::VERSION,
  'path_aliases' => $aliases,
  'contexts' => $contexts,
  'cases' => $list,
];
file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
echo count($list) . " cases, $aliases path aliases\n";
