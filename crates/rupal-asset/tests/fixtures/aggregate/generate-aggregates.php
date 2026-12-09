<?php

/**
 * @file
 * Golden data for CSS/JS aggregation.
 *
 * For library sets (the ajaxPageState.libraries of the admin pages in
 * ../pages.json, and halves of them as AJAX requests with already loaded
 * libraries), theme default_admin, with the hash salt
 * "rupal-aggregate-fixture":
 * - getCssAssets($assets, TRUE) and getJsAssets($assets, TRUE): the URLs of
 *   the tags (aggregate URLs with file name hash and query);
 * - for each aggregate URL, CssAssetController / JsAssetController
 *   deliver() with a dumper that writes nothing: status and the sha256 and
 *   length of the body.
 *
 * Nothing is written to the site: the resolver has a NullBackend cache and
 * the dumper does not write files.
 *
 * Run: drush php:script <this file> -- <out.json> <pages.json>
 */

use Drupal\Component\Utility\UrlHelper;
use Drupal\Core\Asset\AssetDumperUriInterface;
use Drupal\Core\Asset\AssetResolver;
use Drupal\Core\Asset\AttachedAssets;
use Drupal\Core\Cache\NullBackend;
use Drupal\Core\Site\Settings;
use Drupal\system\Controller\CssAssetController;
use Drupal\system\Controller\JsAssetController;
use Symfony\Component\HttpFoundation\Request;

$out_file = $extra[0];
$pages = json_decode(file_get_contents($extra[1]), TRUE, 512, JSON_THROW_ON_ERROR);

const RUPAL_AGG_SALT = 'rupal-aggregate-fixture';
new Settings(['hash_salt' => RUPAL_AGG_SALT] + Settings::getAll());

$theme = \Drupal::theme()->getActiveTheme()->getName();
$c = \Drupal::getContainer();
$resolver = new AssetResolver(
  $c->get('library.discovery'),
  $c->get('library.dependency_resolver'),
  \Drupal::moduleHandler(),
  \Drupal::theme(),
  \Drupal::languageManager(),
  new NullBackend('rupal_agg'),
  $c->get('theme_handler'),
);
$dumper = new class implements AssetDumperUriInterface {

  public function dump($data, $file_extension) {
    return 'assets://' . $file_extension . '/none';
  }

  public function dumpToUri(string $data, string $file_extension, string $uri): string {
    return $uri;
  }

};
$controllers = [];
foreach (['css' => CssAssetController::class, 'js' => JsAssetController::class] as $type => $class) {
  $controllers[$type] = new $class(
    $c->get('stream_wrapper_manager'),
    $c->get('library.dependency_resolver'),
    $resolver,
    $c->get('theme.initialization'),
    $c->get('theme.manager'),
    $c->get("asset.$type.collection_grouper"),
    $c->get("asset.$type.collection_optimizer"),
    $dumper,
  );
}

$sets = [];
foreach ($pages as $k => $page) {
  if (empty($page['libraries'])) {
    continue;
  }
  $libs = explode(',', UrlHelper::uncompressQueryParameter($page['libraries']));
  $sets[] = ['source' => 'page ' . $page['path'], 'libraries' => $libs, 'already_loaded' => []];
  if ($k % 3 === 0) {
    $half = intdiv(count($libs), 2);
    $sets[] = ['source' => 'page-ajax ' . $page['path'], 'libraries' => array_slice($libs, $half), 'already_loaded' => array_slice($libs, 0, $half)];
  }
}

$request = \Drupal::requestStack()->getCurrentRequest();
$bodies = [];
$results = [];
foreach ($sets as $set) {
  $assets = (new AttachedAssets())->setLibraries($set['libraries'])->setAlreadyLoadedLibraries($set['already_loaded']);
  if ($set['already_loaded']) {
    $request->attributes->set('ajax_page_state', ['libraries' => implode(',', $set['already_loaded'])]);
  }
  else {
    $request->attributes->remove('ajax_page_state');
  }
  $row = $set;
  $row['css'] = array_values(array_map(fn($a) => $a['data'], $resolver->getCssAssets($assets, TRUE)));
  [$header, $footer] = $resolver->getJsAssets($assets, TRUE);
  foreach (['header' => $header, 'footer' => $footer] as $scope => $list) {
    $row[$scope] = [];
    foreach ($list as $item) {
      if ($item['type'] !== 'setting') {
        $row[$scope][] = $item['data'];
      }
    }
  }
  foreach (array_merge($row['css'], $row['header'], $row['footer']) as $url) {
    if (!preg_match('@/files/(css|js)/((?:css|js)_[^/?]+)\?(.*)$@', $url, $m) || isset($bodies[$url])) {
      continue;
    }
    parse_str($m[3], $query);
    $sub = Request::create($url, 'GET', $query);
    try {
      $response = $controllers[$m[1]]->deliver($sub, $m[2]);
      $body = $response->getContent();
      $bodies[$url] = ['status' => $response->getStatusCode(), 'sha256' => hash('sha256', $body), 'length' => strlen($body)];
    }
    catch (\Exception $e) {
      $bodies[$url] = ['status' => 'exception ' . get_class($e), 'sha256' => '', 'length' => 0];
    }
  }
  $results[] = $row;
}
$request->attributes->remove('ajax_page_state');
file_put_contents($out_file, json_encode(['theme' => $theme, 'salt' => RUPAL_AGG_SALT, 'sets' => $results, 'bodies' => $bodies], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
