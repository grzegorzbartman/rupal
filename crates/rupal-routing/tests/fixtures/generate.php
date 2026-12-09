<?php

/**
 * @file
 * Golden fixtures for rupal-routing (Drupal 12.0.0-rc1 router).
 *
 * Run in the DDEV reference site with Drush (see generate.sh):
 *   ddev drush php:script rupal-spikes/routing/generate.php -- routes <out.json>
 *   ddev drush php:script rupal-spikes/routing/generate.php -- match <out.json>
 *
 * "routes": every route of the router table (getAllRoutes()), the aliases,
 * the menu masks (state routing.menu_masks.router) and the compiled data
 * (fit, pattern outline, number of parts, regex).
 *
 * "match": a list of requests (path, method, format, content type), built
 * from the route table, and the result of the router: the attributes
 * (`_route`, defaults, raw parameters) or the exception class. The router is
 * `router.no_access_checks` without route enhancers (no parameter
 * conversion), with the same route filters. The full `router.no_access_checks`
 * result is recorded too (`full`).
 */

use Drupal\Component\Serialization\Yaml;
use Drupal\Core\Routing\RequestContext;
use Drupal\Core\Routing\RouteBuildEvent;
use Drupal\Core\Routing\Router;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\Routing\RouteCollection;

$mode = $extra[0] ?? '';
$out = $extra[1] ?? '';
if ($mode === '' || $out === '') {
  fwrite(STDERR, "usage: generate.php -- <routes|match> <out.json>\n");
  exit(1);
}

/**
 * Makes a value JSON-safe: objects become {"__object": class}.
 */
function rupal_routing_plain($value) {
  if (is_object($value)) {
    return ['__object' => get_class($value)];
  }
  if (is_array($value)) {
    $out = [];
    foreach ($value as $k => $v) {
      $out[$k] = rupal_routing_plain($v);
    }
    return $out;
  }
  return $value;
}

/**
 * Encodes an array so that JSON keeps the PHP map/list difference.
 */
function rupal_routing_map(array $a) {
  return $a === [] ? new \stdClass() : rupal_routing_plain($a);
}

/** @var \Drupal\Core\Routing\RouteProviderInterface $provider */
$provider = \Drupal::service('router.route_provider');
$routes = iterator_to_array($provider->getAllRoutes());
ksort($routes, SORT_STRING);

if ($mode === 'routes') {
  $list = [];
  foreach ($routes as $name => $route) {
    $compiled = $route->compile();
    $list[] = [
      'name' => $name,
      'path' => $route->getPath(),
      'host' => $route->getHost(),
      'schemes' => $route->getSchemes(),
      'methods' => $route->getMethods(),
      'condition' => $route->getCondition(),
      'defaults' => rupal_routing_map($route->getDefaults()),
      'requirements' => rupal_routing_map($route->getRequirements()),
      'options' => rupal_routing_map($route->getOptions()),
      'compiled' => [
        'fit' => $compiled->getFit(),
        'pattern_outline' => $compiled->getPatternOutline(),
        'num_parts' => $compiled->getNumParts(),
        'regex' => $compiled->getRegex(),
        'path_variables' => $compiled->getPathVariables(),
        'variables' => $compiled->getVariables(),
      ],
    ];
  }
  $aliases = [];
  $rows = \Drupal::database()->query('SELECT [name], [alias] FROM {router} WHERE [alias] IS NOT NULL ORDER BY [name]')->fetchAllKeyed();
  foreach ($rows as $name => $target) {
    $aliases[$name] = $target;
  }
  $modules = array_keys(\Drupal::moduleHandler()->getModuleList());
  sort($modules);

  // The routes of the static discoveries before any alter subscriber:
  // YAML files (with route_callbacks) and PHP #[Route] attributes.
  $static = function (string $service): array {
    $collection = new RouteCollection();
    \Drupal::service($service)->onRouteBuild(new RouteBuildEvent($collection));
    $out = [];
    foreach ($collection->all() as $name => $route) {
      $out[] = [
        'name' => $name,
        'path' => $route->getPath(),
        'host' => $route->getHost(),
        'schemes' => $route->getSchemes(),
        'methods' => $route->getMethods(),
        'condition' => $route->getCondition(),
        'defaults' => rupal_routing_map($route->getDefaults()),
        'requirements' => rupal_routing_map($route->getRequirements()),
        'options' => rupal_routing_map($route->getOptions()),
      ];
    }
    $aliases = [];
    foreach ($collection->getAliases() as $name => $alias) {
      $aliases[$name] = $alias->getId();
    }
    return ['routes' => $out, 'aliases' => rupal_routing_map($aliases)];
  };
  // The routes that each route callback of a YAML file returns.
  $callbacks = [];
  foreach (\Drupal::moduleHandler()->getModuleDirectories() as $module => $dir) {
    $file = "$dir/$module.routing.yml";
    if (!is_file($file)) {
      continue;
    }
    $yaml = Yaml::decode(file_get_contents($file));
    foreach ($yaml['route_callbacks'] ?? [] as $callback) {
      $callable = \Drupal::service('controller_resolver')->getControllerFromDefinition($callback);
      $result = call_user_func($callable);
      $names = $result instanceof RouteCollection ? array_keys($result->all()) : array_keys($result ?? []);
      $callbacks[] = ['module' => $module, 'callback' => $callback, 'routes' => $names];
    }
  }

  $data = [
    'drupal' => \Drupal::VERSION,
    'modules' => $modules,
    'masks' => \Drupal::state()->get('routing.menu_masks.router', []),
    'routes' => $list,
    'aliases' => rupal_routing_map($aliases),
    'yaml_discovery' => $static('router.builder.yaml'),
    'attribute_discovery' => $static('router.builder.attributes'),
    'route_callbacks' => $callbacks,
  ];
  file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
  echo count($list) . " routes, " . count($aliases) . " aliases\n";
  return;
}

if ($mode !== 'match' && $mode !== 'random') {
  fwrite(STDERR, "unknown mode $mode\n");
  exit(1);
}

/**
 * A sample value for a path variable that meets its requirement.
 */
function rupal_routing_sample(string $var, ?string $requirement, int $variant = 0): string {
  $candidates = ['1', 'abc', 'article', 'html', 'en', 'ajax', 'nojs', 'public', '0', 'x-y', 'a.b', 'Some Thing'];
  if ($variant === 1) {
    $candidates = ['42', 'xyz', 'page', 'json', 'de', 'nojs', 'ajax', 'private', '7', 'z_z'];
  }
  if ($requirement === NULL) {
    return $variant ? 'xyz' : 'abc';
  }
  foreach ($candidates as $c) {
    if (@preg_match('{^(?:' . $requirement . ')$}Du', $c)) {
      return $c;
    }
  }
  return 'x1';
}

/**
 * A value that does not meet the requirement, or NULL.
 */
function rupal_routing_bad_sample(?string $requirement): ?string {
  if ($requirement === NULL) {
    return NULL;
  }
  foreach (['abc', '1', 'a-b', 'NOJS', 'module', '99x'] as $c) {
    if (!@preg_match('{^(?:' . $requirement . ')$}Du', $c)) {
      return $c;
    }
  }
  return NULL;
}

/**
 * Builds a path from a route path with sample values.
 *
 * @param string $path
 *   The route path.
 * @param array $requirements
 *   The route requirements.
 * @param int $variant
 *   0 or 1: which sample values.
 * @param array $override
 *   Values for some variables.
 * @param array $omit
 *   Variables to leave out (with the slash before them).
 */
function rupal_routing_fill(string $path, array $requirements, int $variant = 0, array $override = [], array $omit = []): string {
  foreach ($omit as $var) {
    $path = str_replace('/{' . $var . '}', '', $path);
  }
  return preg_replace_callback('#\{(\w+)\}#', function ($m) use ($requirements, $variant, $override) {
    if (isset($override[$m[1]])) {
      return $override[$m[1]];
    }
    return rawurlencode(rupal_routing_sample($m[1], $requirements[$m[1]] ?? NULL, $variant));
  }, $path);
}

$requests = [];
$add = function (string $path, string $method = 'GET', ?string $format = NULL, ?string $content_type = NULL, string $why = '') use (&$requests) {
  $key = "$method $path $format $content_type";
  if (!isset($requests[$key])) {
    $requests[$key] = ['path' => $path, 'method' => $method, 'format' => $format, 'content_type' => $content_type, 'why' => $why];
  }
};

if ($mode === 'match') {
foreach ($routes as $name => $route) {
  $path = $route->getPath();
  $req = $route->getRequirements();
  $methods = $route->getMethods();
  $method = $methods ? $methods[0] : 'GET';
  $format = NULL;
  if (isset($req['_format'])) {
    $formats = array_filter(explode('|', $req['_format']));
    $format = reset($formats) ?: NULL;
  }
  $ct = NULL;
  if (isset($req['_content_type_format'])) {
    $ct = 'application/json';
  }
  $add(rupal_routing_fill($path, $req), $method, $format, $ct, "route $name");
  if (str_contains($path, '{')) {
    $add(rupal_routing_fill($path, $req, 1), $method, $format, $ct, "route $name, other values");
    // Each variable with a requirement: a value that does not meet it.
    foreach ($req as $var => $regex) {
      if ($var[0] === '_' || !str_contains($path, '{' . $var . '}')) {
        continue;
      }
      $bad = rupal_routing_bad_sample($regex);
      if ($bad !== NULL) {
        $add(rupal_routing_fill($path, $req, 0, [$var => rawurlencode($bad)]), $method, $format, $ct, "route $name, $var fails requirement");
      }
    }
    // Trailing variables with a default value: leave them out.
    $defaults = $route->getDefaults();
    $omit = [];
    $vars = $route->compile()->getPathVariables();
    for ($i = count($vars) - 1; $i >= 0; $i--) {
      if (!array_key_exists($vars[$i], $defaults)) {
        break;
      }
      $omit[] = $vars[$i];
      $add(rupal_routing_fill($path, $req, 0, [], $omit), $method, $format, $ct, "route $name, without " . implode(', ', $omit));
    }
  }
  // Method variants for routes with a method requirement.
  if ($methods) {
    $other = in_array('POST', $methods, TRUE) ? 'GET' : 'POST';
    $add(rupal_routing_fill($path, $req), $other, $format, $other === 'POST' ? 'application/json' : NULL, "route $name, other method");
    if (in_array('GET', $methods, TRUE)) {
      $add(rupal_routing_fill($path, $req), 'HEAD', $format, NULL, "route $name, HEAD");
    }
  }
  if ($format !== NULL) {
    $add(rupal_routing_fill($path, $req), $method, 'html', $ct, "route $name, html format");
  }
}

// Near misses on a selection of static and dynamic paths.
$near = [
  '/node/1', '/node/1/edit', '/node/add', '/node/add/article', '/user/login', '/user/1', '/admin/content',
  '/admin/structure/types/manage/article', '/admin/config', '/taxonomy/term/1', '/admin/structure/block',
  '/admin/structure/views/view/frontpage', '/system/files/a/b.txt', '/filter/tips', '/batch',
  '/admin/structure/block/add/system_powered_by_block/olivero', '/contextual/render', '/admin/reports/dblog',
];
foreach ($near as $p) {
  $add($p, 'GET', NULL, NULL, 'near miss base');
  $add($p . '/', 'GET', NULL, NULL, 'trailing slash');
  $add($p . '//', 'GET', NULL, NULL, 'two trailing slashes');
  $add(strtoupper($p), 'GET', NULL, NULL, 'upper case');
  $add($p . '/extra', 'GET', NULL, NULL, 'extra part');
  $add('/' . str_replace('/', '//', ltrim($p, '/')), 'GET', NULL, NULL, 'double slashes');
  $add($p . '?q=1', 'GET', NULL, NULL, 'query string');
  $add($p, 'POST', NULL, 'application/x-www-form-urlencoded', 'POST form');
  $add($p, 'DELETE', NULL, NULL, 'DELETE');
  $add($p, 'GET', 'json', NULL, 'json format');
}
foreach ([
  '/', '/nope', '/admin/nope', '/node/', '/node/abc', '/node/-1', '/node/1.5', '/node/%31', '/node/1%2F2',
  '/user/abc/edit', '/admin/content/', '/node/1/revisions/2/view', '/node/1/revisions/abc/view',
  '/taxonomy/term/abc', '/admin/structure/types/manage/Article', '/ADMIN', '/Node/1', '/node/1/EDIT',
  '/admin/structure/block/demo/olivero', '/admin/config/regional/date-time/formats/manage/medium',
  '/system/temporary', '/system/files', '/system/files/', '/admin/flush/css', '/node/add/x%20y',
  '/node/add/caf%C3%A9', '/node/add/café', '/node/add/a+b', '/node/add/a%2Bb', '/user/1/cancel/confirm/1/2',
  '/user/reset/1/2/3', '/user/reset/1/2/3/login', '/admin/structure/block/list/olivero',
  '/admin/structure/types/manage/article/fields/node.article.body', '/views/ajax', '/history/1/read',
  '/editor/dialog/link/basic_html', '/editor/filter_xss/basic_html', '/ckeditor5/upload-image/basic_html',
  '/admin/config/content/formats/manage/basic_html', '/node/1/revisions/2/revert/en',
  '/media/oembed', '/rss.xml', '/node/1/layout', '/admin/appearance/settings/olivero',
] as $p) {
  $add($p, 'GET', NULL, NULL, 'edge case');
}
$add('/contextual/render', 'POST', NULL, 'application/json', 'POST json');
$add('/contextual/render', 'PATCH', NULL, NULL, 'PATCH');
$add('/node/1', 'PUT', NULL, 'application/json', 'PUT json');
$add('/node/1', 'OPTIONS', NULL, NULL, 'OPTIONS');
}
else {
  // Seeded random requests: route paths with random values and edits.
  $count = (int) ($extra[2] ?? 2000);
  mt_srand((int) ($extra[3] ?? 1));
  $pick = fn(array $a) => $a[mt_rand(0, count($a) - 1)];
  $values = ['1', '42', '-1', '0', 'abc', 'ABC', 'Abc', 'article', 'page', 'html', 'json', 'nojs', 'ajax',
    'olivero', 'claro', 'basic_html', 'node', 'admin', 'x.y', 'a-b', 'a_b', 'caf%C3%A9', 'café', '%20', 'a+b',
    'a%2Fb', '%41', '%2541', 'ÄÖÜ', 'İ', 'ß', 'a%FFb', 'module', 'theme', 'private', 'temporary', 'en', '99999999999999999999'];
  $paths = [];
  foreach ($routes as $route) {
    $paths[] = $route->getPath();
  }
  sort($paths);
  for ($n = 0; $n < $count; $n++) {
    $path = $pick($paths);
    $path = preg_replace_callback('#\{(\w+)\}#', fn() => $pick($values), $path);
    $parts = explode('/', ltrim($path, '/'));
    $edits = mt_rand(0, 3);
    for ($e = 0; $e < $edits; $e++) {
      $i = mt_rand(0, max(0, count($parts) - 1));
      switch (mt_rand(0, 8)) {
        case 0: array_splice($parts, $i, 1); break;
        case 1: array_splice($parts, $i, 0, [$pick($values)]); break;
        case 2: $parts[$i] = strtoupper($parts[$i] ?? ''); break;
        case 3: $parts[] = ''; break;
        case 4: array_splice($parts, $i, 0, ['']); break;
        case 5: $parts[$i] = $pick($values); break;
        case 6: $parts[$i] = ucfirst($parts[$i] ?? ''); break;
        case 7: $parts[$i] = str_replace('_', '-', $parts[$i] ?? ''); break;
        case 8: $parts[] = $pick($values); break;
      }
    }
    $path = '/' . implode('/', $parts);
    $method = $pick(['GET', 'GET', 'GET', 'GET', 'POST', 'POST', 'HEAD', 'DELETE', 'PATCH', 'PUT']);
    $format = $pick([NULL, NULL, NULL, NULL, 'html', 'json', 'xml']);
    $ct = in_array($method, ['POST', 'PATCH', 'PUT'], TRUE) ? $pick([NULL, 'application/json', 'application/x-www-form-urlencoded', 'text/html; charset=UTF-8', 'application/xml']) : NULL;
    $add($path, $method, $format, $ct, "random $n");
  }
}

$requests = array_values($requests);

// The route filters of router.no_access_checks, in its order.
$main = \Drupal::service('router.no_access_checks');
$reflection = new \ReflectionProperty(Router::class, 'filters');
$filters = $reflection->getValue($main);
$filter_classes = array_map('get_class', $filters);

$results = [];
$skipped = 0;
foreach ($requests as $r) {
  $server = [];
  if ($r['content_type'] !== NULL) {
    $server['CONTENT_TYPE'] = $r['content_type'];
  }
  $make = function () use ($r, $server) {
    $request = Request::create($r['path'], $r['method'], [], [], [], $server);
    if ($r['format'] !== NULL) {
      $request->setRequestFormat($r['format']);
    }
    return $request;
  };
  $entry = $r;

  // Raw match: no enhancers.
  try {
    $request = $make();
  }
  catch (\Symfony\Component\HttpFoundation\Exception\BadRequestException) {
    // Not a valid request URI (for example "//x" has a host): an HTTP-layer error, not a router result.
    $skipped++;
    continue;
  }
  $router = new Router($provider, \Drupal::service('path.current'));
  foreach ($filters as $filter) {
    $router->addRouteFilter($filter);
  }
  $context = new RequestContext();
  $context->fromRequest($request);
  $router->setContext($context);
  try {
    $attributes = $router->matchRequest($request);
    unset($attributes['_route_object']);
    ksort($attributes, SORT_STRING);
    $entry['result'] = ['route' => $attributes['_route'], 'attributes' => rupal_routing_map($attributes)];
  }
  catch (\Throwable $e) {
    $entry['result'] = ['exception' => get_class($e)];
    if ($e instanceof \Symfony\Component\Routing\Exception\MethodNotAllowedException) {
      $entry['result']['allowed'] = array_values($e->getAllowedMethods());
    }
  }
  $processed = \Drupal::service('path.current')->getPath($request);
  // JSON needs UTF-8: a path that is not UTF-8 after urldecode() is hex.
  $entry['processed_path'] = mb_check_encoding($processed, 'UTF-8') ? $processed : NULL;
  $entry['processed_path_hex'] = bin2hex($processed);

  // Full router.no_access_checks (with parameter conversion).
  $request = $make();
  $context = new RequestContext();
  $context->fromRequest($request);
  $main->setContext($context);
  try {
    $attributes = $main->matchRequest($request);
    $entry['full'] = ['route' => $attributes['_route']];
  }
  catch (\Throwable $e) {
    $entry['full'] = ['exception' => get_class($e)];
  }
  $results[] = $entry;
}

$data = [
  'drupal' => \Drupal::VERSION,
  'filters' => $filter_classes,
  'requests' => $results,
];
file_put_contents($out, json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR) . "\n");
echo count($results) . " requests, $skipped invalid URIs skipped\n";
