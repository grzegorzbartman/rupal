<?php

/**
 * @file
 * Golden fixtures for rupal-asset (Drupal 12.0.0-rc1 library discovery and
 * asset resolver).
 *
 * Run in the DDEV reference site with Drush (see generate.sh):
 *   ddev drush php:script rupal-spikes/asset/generate.php -- libraries <out.json>
 *   ddev drush php:script rupal-spikes/asset/generate.php -- resolve <out.json> <pages.json> <seed>
 *
 * "libraries": for each active theme (default_admin, stark), every library of
 * every extension (core, enabled modules, installed themes, stark) as
 * library.discovery->getLibraryByName() returns it.
 *
 * "resolve": for each active theme, library sets (the ajaxPageState.libraries
 * of real pages, every single library, seeded random sets, some with already
 * loaded libraries) and the CSS and JS assets that asset.resolver returns
 * with aggregation off. The resolver uses a NullBackend cache (nothing is
 * written to the site's cache tables).
 *
 * Nothing is installed: stark is made active with
 * theme.initialization->getActiveTheme() on its (uninstalled) extension.
 */

use Drupal\Component\Utility\UrlHelper;
use Drupal\Core\Asset\AssetResolver;
use Drupal\Core\Asset\AttachedAssets;
use Drupal\Core\Cache\NullBackend;

$mode = $extra[0] ?? '';
$out = $extra[1] ?? '';
if ($mode === '' || $out === '') {
  fwrite(STDERR, "usage: generate.php -- <libraries|resolve> <out.json> [pages.json seed]\n");
  exit(1);
}
$out = realpath(dirname($out)) . '/' . basename($out);
define('RUPAL_ASSET_DIR', dirname($out));

/**
 * Makes a PHP value JSON-safe and keeps the list/map difference.
 *
 * A non-empty list is a JSON array, a map is a JSON object (with string
 * keys), an empty array is []. Objects become {"__object": class}.
 */
function rupal_asset_plain($value) {
  if (is_object($value)) {
    return ['__object' => get_class($value)];
  }
  if (is_array($value)) {
    if ($value === []) {
      return [];
    }
    $out = [];
    foreach ($value as $k => $v) {
      $out[$k] = rupal_asset_plain($v);
    }
    return array_is_list($value) ? $out : (object) $out;
  }
  return $value;
}

/**
 * Makes a theme active; returns a new library discovery and resolver.
 *
 * The collector has its own memory cache: the site's library.discovery
 * reads and writes the cache item "library_info:<theme name>", which can
 * be stale for a theme that is not installed, and a fake theme with the
 * name of a real one would read the real one's data.
 */
function rupal_asset_activate(string $theme): array {
  $init = \Drupal::service('theme.initialization');
  if ($theme === 'synthetic') {
    // A theme "synthetic" in core/themes/stark with the info of
    // synthetic-theme.info.yml and default_admin as base theme.
    $ext = new class(\Drupal::root(), 'theme', 'core/themes/stark/stark.info.yml') extends \Drupal\Core\Extension\Extension {

      public function getName() {
        return 'synthetic';
      }

    };
    $ext->info = \Drupal\Component\Serialization\Yaml::decode(file_get_contents(RUPAL_ASSET_DIR . '/synthetic-theme.info.yml'));
    $base = \Drupal::service('extension.list.theme')->get('default_admin');
    $active = $init->getActiveTheme($ext, [$base]);
  }
  elseif ($theme === 'stark') {
    $ext = \Drupal::service('extension.list.theme')->get('stark');
    $active = $init->getActiveTheme($ext, []);
  }
  else {
    $active = $init->getActiveThemeByName($theme);
  }
  \Drupal::theme()->setActiveTheme($active);
  // Hooks (system_js_settings_alter()) use the site's services: reset them
  // for the new theme too.
  \Drupal::service('library.discovery')->reset();
  $collector = new \Drupal\Core\Asset\LibraryDiscoveryCollector(
    new \Drupal\Core\Cache\MemoryBackend(\Drupal::service('datetime.time')),
    new \Drupal\Core\Lock\NullLockBackend(),
    \Drupal::service('library.discovery.parser'),
    \Drupal::theme(),
  );
  return [$collector, new \Drupal\Core\Asset\LibraryDependencyResolver($collector)];
}

/**
 * The extensions whose libraries are listed.
 */
function rupal_asset_extensions(): array {
  $modules = array_keys(\Drupal::moduleHandler()->getModuleList());
  $themes = array_keys(\Drupal::service('theme_handler')->listInfo());
  $themes[] = 'stark';
  return array_values(array_unique(array_merge(['core'], $modules, $themes)));
}

$themes = ['default_admin', 'stark'];
$data = [
  'drupal_version' => \Drupal::VERSION,
  'modules' => array_keys(\Drupal::moduleHandler()->getModuleList()),
  'installed_themes' => array_keys(\Drupal::service('theme_handler')->listInfo()),
  'default_theme' => \Drupal::service('theme_handler')->getDefault(),
  'extensions' => rupal_asset_extensions(),
  // getAllComponents() order: by module weight and provider, then the
  // directory order of the file system (not sorted).
  'component_libraries' => array_values(array_map(
    static fn($c) => $c->getLibraryName(),
    \Drupal::service('plugin.manager.sdc')->getAllComponents(),
  )),
  'themes' => [],
];

if ($mode === 'libraries') {
  foreach (array_merge($themes, ['synthetic']) as $theme) {
    [$discovery] = rupal_asset_activate($theme);
    $per_ext = [];
    foreach ($data['extensions'] as $ext) {
      try {
        $libs = $discovery->getLibrariesByExtension($ext);
        $names = array_map('strval', array_keys($libs));
        $defs = [];
        foreach ($names as $name) {
          $defs[$name] = rupal_asset_plain($discovery->getLibraryByName($ext, $name));
        }
        $per_ext[$ext] = ['names' => $names, 'libraries' => (object) $defs];
      }
      catch (\Throwable $e) {
        $per_ext[$ext] = ['error' => get_class($e), 'message' => $e->getMessage()];
      }
    }
    $data['themes'][$theme] = $per_ext;
  }
}
elseif ($mode === 'resolve') {
  $pages_file = $extra[2] ?? '';
  $seed = (int) ($extra[3] ?? 7);
  $pages = json_decode(file_get_contents($pages_file), TRUE, 512, JSON_THROW_ON_ERROR);
  $settings_method = new \ReflectionMethod(AssetResolver::class, 'getJsSettingsAssets');
  foreach ($themes as $theme) {
    [$discovery, $resolver_dep] = rupal_asset_activate($theme);
    $resolver = new AssetResolver(
      $discovery,
      $resolver_dep,
      \Drupal::moduleHandler(),
      \Drupal::theme(),
      \Drupal::languageManager(),
      new NullBackend('rupal_asset'),
      \Drupal::service('theme_handler'),
    );
    // All library names for this theme.
    $all = [];
    foreach ($data['extensions'] as $ext) {
      foreach (array_keys($discovery->getLibrariesByExtension($ext)) as $name) {
        $all[] = "$ext/$name";
      }
    }
    // The sets.
    $sets = [];
    foreach ($pages as $page) {
      if (!empty($page['libraries'])) {
        $libs = explode(',', UrlHelper::uncompressQueryParameter($page['libraries']));
        $sets[] = ['source' => 'page ' . $page['path'], 'libraries' => $libs, 'already_loaded' => []];
      }
    }
    foreach ($all as $lib) {
      $sets[] = ['source' => 'single', 'libraries' => [$lib], 'already_loaded' => []];
    }
    mt_srand($seed);
    for ($i = 0; $i < 200; $i++) {
      $n = mt_rand(1, 10);
      $libs = [];
      for ($j = 0; $j < $n; $j++) {
        $libs[] = $all[mt_rand(0, count($all) - 1)];
      }
      $libs = array_values(array_unique($libs));
      $loaded = [];
      if ($i % 4 === 3) {
        $m = mt_rand(1, 4);
        for ($j = 0; $j < $m; $j++) {
          $loaded[] = $all[mt_rand(0, count($all) - 1)];
        }
        $loaded = array_values(array_unique($loaded));
      }
      $sets[] = ['source' => "random $i", 'libraries' => $libs, 'already_loaded' => $loaded];
    }
    // Page sets with a part already loaded (as an AJAX request has).
    foreach ($pages as $k => $page) {
      if (!empty($page['libraries']) && $k % 3 === 0) {
        $libs = explode(',', UrlHelper::uncompressQueryParameter($page['libraries']));
        $half = intdiv(count($libs), 2);
        $sets[] = ['source' => 'page-ajax ' . $page['path'], 'libraries' => array_slice($libs, $half), 'already_loaded' => array_slice($libs, 0, $half)];
      }
    }

    $results = [];
    foreach ($sets as $set) {
      $row = $set;
      try {
        $assets = (new AttachedAssets())->setLibraries($set['libraries'])->setAlreadyLoadedLibraries($set['already_loaded']);
        $row['with_dependencies'] = $resolver_dep->getLibrariesWithDependencies($set['libraries']);
        $row['minimal'] = $resolver_dep->getMinimalRepresentativeSubset($set['libraries']);
        $css = $resolver->getCssAssets($assets, FALSE);
        $row['css'] = [];
        foreach ($css as $key => $item) {
          $row['css'][] = [
            'key' => $key,
            'data' => $item['data'],
            'type' => $item['type'],
            'group' => $item['group'],
            'weight' => $item['weight'],
            'media' => $item['media'],
            'preprocess' => $item['preprocess'],
            'library' => $item['library'],
          ];
        }
        $assets2 = (new AttachedAssets())->setLibraries($set['libraries'])->setAlreadyLoadedLibraries($set['already_loaded']);
        $row['library_settings'] = rupal_asset_plain($settings_method->invoke($resolver, $assets2));
        [$header, $footer] = $resolver->getJsAssets($assets2, FALSE);
        foreach (['js_header' => $header, 'js_footer' => $footer] as $scope => $list) {
          $row[$scope] = [];
          foreach ($list as $key => $item) {
            if ($item['type'] === 'setting') {
              $row[$scope][] = ['key' => $key, 'type' => 'setting', 'group' => $item['group']];
              $row['ajax_page_state_libraries_compressed'] = $item['data']['ajaxPageState']['libraries'] ?? NULL;
              continue;
            }
            $row[$scope][] = [
              'key' => $key,
              'data' => $item['data'],
              'type' => $item['type'],
              'group' => $item['group'],
              'weight' => $item['weight'],
              'preprocess' => $item['preprocess'],
              'minified' => $item['minified'] ?? NULL,
              'attributes' => rupal_asset_plain($item['attributes']),
              'version' => $item['version'],
              'library' => $item['library'],
            ];
          }
        }
        // The value of system_js_settings_alter() before compression.
        $minimal = $resolver_dep->getMinimalRepresentativeSubset(array_values(array_unique(array_merge($set['libraries'], $set['already_loaded']))));
        sort($minimal);
        $row['ajax_page_state_libraries'] = implode(',', $minimal);
        $row['ajax_page_state_libraries_compressed_direct'] = UrlHelper::compressQueryParameter(implode(',', $minimal));
      }
      catch (\Throwable $e) {
        $row['error'] = get_class($e);
        $row['message'] = $e->getMessage();
      }
      $results[] = $row;
    }
    $data['themes'][$theme] = $results;
  }
}
elseif ($mode === 'parse') {
  // buildByExtension() for every *.libraries.yml file of core (also of
  // disabled and test modules: those are "themes" for the parser, as
  // moduleExists() is false), with default_admin active. A path resolver
  // that knows every file's folder replaces extension.path.resolver.
  rupal_asset_activate('default_admin');
  $root = \Drupal::root();
  $map = [];
  $it = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($root . '/core', \FilesystemIterator::SKIP_DOTS));
  foreach ($it as $file) {
    $name = $file->getFilename();
    if (str_ends_with($name, '.libraries.yml') && $name !== 'core.libraries.yml') {
      $ext = substr($name, 0, -strlen('.libraries.yml'));
      $map[$ext][] = substr($file->getPath(), strlen($root) + 1);
    }
  }
  ksort($map);
  $paths = new class($map) extends \Drupal\Core\Extension\ExtensionPathResolver {

    public function __construct(private array $map) {}

    public function getPath(string $type, string $name): string {
      return $this->map[$name][0] ?? '';
    }

  };
  $parser = new \Drupal\Core\Asset\LibraryDiscoveryParser(
    $root,
    \Drupal::moduleHandler(),
    \Drupal::theme(),
    \Drupal::service('stream_wrapper_manager'),
    \Drupal::service('library.libraries_directory_file_finder'),
    $paths,
    \Drupal::service('plugin.manager.sdc'),
    \Drupal::service('library.parsing_cache'),
  );
  $data['zend_assertions'] = ini_get('zend.assertions');
  $data['files'] = [];
  $data['resolve'] = [];
  if (($extra[2] ?? '') === 'resolve') {
    // asset.resolver over a library discovery that sees every file (test
    // modules have attributes, external files, header JS, media, ...).
    $collector = new \Drupal\Core\Asset\LibraryDiscoveryCollector(
      new \Drupal\Core\Cache\MemoryBackend(\Drupal::service('datetime.time')),
      new \Drupal\Core\Lock\NullLockBackend(),
      $parser,
      \Drupal::theme(),
    );
    $dep = new \Drupal\Core\Asset\LibraryDependencyResolver($collector);
    $resolver = new AssetResolver($collector, $dep, \Drupal::moduleHandler(), \Drupal::theme(), \Drupal::languageManager(), new NullBackend('rupal_asset'), \Drupal::service('theme_handler'));
    $all = [];
    foreach (array_merge(['core'], array_keys($map)) as $ext) {
      if ($ext !== 'core' && count($map[$ext]) > 1) {
        continue;
      }
      try {
        foreach (array_keys($collector->getLibrariesByExtension($ext)) as $name) {
          $all[] = "$ext/$name";
        }
      }
      catch (\Throwable $e) {
      }
    }
    $sets = [];
    foreach ($all as $lib) {
      if (!str_starts_with($lib, 'core/')) {
        $sets[] = [$lib];
      }
    }
    mt_srand(11);
    for ($i = 0; $i < 150; $i++) {
      $libs = [];
      for ($j = mt_rand(1, 8); $j > 0; $j--) {
        $libs[] = $all[mt_rand(0, count($all) - 1)];
      }
      $sets[] = array_values(array_unique($libs));
    }
    foreach ($sets as $libs) {
      $row = ['libraries' => $libs];
      try {
        $assets = (new AttachedAssets())->setLibraries($libs);
        $row['css'] = [];
        foreach ($resolver->getCssAssets($assets, FALSE) as $item) {
          $row['css'][] = [
            'data' => $item['data'], 'type' => $item['type'], 'group' => $item['group'], 'weight' => $item['weight'],
            'media' => $item['media'], 'preprocess' => $item['preprocess'], 'library' => $item['library'],
          ];
        }
        [$header, $footer] = $resolver->getJsAssets((new AttachedAssets())->setLibraries($libs), FALSE);
        foreach (['js_header' => $header, 'js_footer' => $footer] as $scope => $list) {
          $row[$scope] = [];
          foreach ($list as $key => $item) {
            if ($item['type'] === 'setting') {
              $row[$scope][] = ['key' => $key, 'type' => 'setting', 'group' => $item['group']];
              continue;
            }
            $row[$scope][] = [
              'key' => $key, 'data' => $item['data'], 'type' => $item['type'], 'group' => $item['group'],
              'weight' => $item['weight'], 'preprocess' => $item['preprocess'], 'minified' => $item['minified'] ?? NULL,
              'attributes' => rupal_asset_plain($item['attributes']), 'version' => $item['version'], 'library' => $item['library'],
            ];
          }
        }
      }
      catch (\Throwable $e) {
        $row = ['libraries' => $libs, 'error' => get_class($e), 'message' => $e->getMessage()];
      }
      $data['resolve'][] = $row;
    }
  }
  foreach ($map as $ext => $dirs) {
    if (count($dirs) > 1) {
      // The same extension name twice (test fixtures): skip.
      continue;
    }
    $row = ['extension' => $ext, 'path' => $dirs[0]];
    try {
      $libs = $parser->buildByExtension($ext);
      $row['names'] = array_map('strval', array_keys($libs));
      $row['libraries'] = (object) array_map('rupal_asset_plain', $libs);
    }
    catch (\Throwable $e) {
      $row['error'] = get_class($e);
      $row['message'] = $e->getMessage();
    }
    $data['files'][] = $row;
  }
}
else {
  fwrite(STDERR, "unknown mode $mode\n");
  exit(1);
}

$json = json_encode($data, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR);
file_put_contents($out, $json . "\n");
fwrite(STDERR, "wrote $out (" . strlen($json) . " bytes)\n");
