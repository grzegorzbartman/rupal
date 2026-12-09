<?php

/**
 * @file
 * Golden fixtures for config overrides, config entities and the config
 * dependency manager.
 *
 * Run with: drush php:script generate.php -- <mode> <out.json>
 * Modes:
 *   types      all 27 core config entity type definitions (attribute
 *              discovery over every core module, enabled or not)
 *   site       config entity types and entities of the site, toArray(),
 *              stored data, the dependency manager (sortAll,
 *              getDependentEntities)
 *   overrides  ConfigFactory get()/getEditable() with module, language and
 *              settings overrides on a MemoryStorage (the site is not
 *              changed), plus \Drupal::config('system.site') with a
 *              temporary $GLOBALS['config'] override
 *
 * Values that can hold any PHP data are base64(serialize()).
 * Nothing is written to the site: no save(), no state, no cache writes.
 */

use Drupal\Core\Config\ConfigFactory;
use Drupal\Core\Config\ConfigFactoryOverrideInterface;
use Drupal\Core\Config\Entity\ConfigEntityTypeInterface;
use Drupal\Core\Config\MemoryStorage;
use Drupal\Core\Config\StorageInterface;
use Drupal\Core\Cache\CacheableMetadata;
use Drupal\Core\Language\Language;
use Drupal\Core\Plugin\Discovery\AttributeDiscoveryWithAnnotations;

$args = $extra ?? [];
[$mode, $out] = [$args[0] ?? '', $args[1] ?? ''];
if ($out === '') {
  fwrite(STDERR, "usage: generate.php <types|site|overrides> <out.json>\n");
  exit(1);
}

function b64($value): string {
  return base64_encode(serialize($value));
}

function pairs(?array $a): ?array {
  if ($a === NULL) {
    return NULL;
  }
  $out = [];
  foreach ($a as $k => $v) {
    $out[] = [$k, $v];
  }
  return $out;
}

function type_record(ConfigEntityTypeInterface $t): array {
  $raw_prefix = (new \ReflectionProperty($t, 'config_prefix'))->getValue($t);
  return [
    'id' => $t->id(),
    'class' => $t->getClass(),
    'provider' => $t->getProvider(),
    'label' => (string) $t->getLabel(),
    'config_prefix_raw' => $raw_prefix,
    'config_prefix' => $t->getConfigPrefix(),
    'entity_keys' => pairs($t->getKeys()),
    'config_export' => pairs($t->get('config_export')),
    'properties_to_export' => pairs($t->getPropertiesToExport()),
    'lookup_keys' => $t->getLookupKeys(),
    'static_cache' => (bool) $t->isStaticallyCacheable(),
  ];
}

$result = [];

if ($mode === 'types') {
  $root = DRUPAL_ROOT;
  $loader = \Drupal::service('class_loader');
  $namespaces = \Drupal::getContainer()->getParameter('container.namespaces');
  foreach (glob("$root/core/modules/*", GLOB_ONLYDIR) as $dir) {
    $m = basename($dir);
    if (is_dir("$dir/src")) {
      $namespaces["Drupal\\$m"] = "$dir/src";
      $loader->addPsr4("Drupal\\$m\\", "$dir/src");
    }
  }
  // Core components with entity types but no Plugin folder.
  foreach (glob("$root/core/lib/Drupal/Core/*", GLOB_ONLYDIR) as $dir) {
    if (is_dir("$dir/Entity")) {
      $namespaces['Drupal\\Core\\' . basename($dir)] = $dir;
    }
  }
  $discovery = new AttributeDiscoveryWithAnnotations('Entity', new \ArrayObject($namespaces), \Drupal\Core\Entity\Attribute\EntityType::class, 'Drupal\Core\Entity\Annotation\EntityType', []);
  $types = [];
  foreach ($discovery->getDefinitions() as $id => $t) {
    if ($t instanceof ConfigEntityTypeInterface) {
      $types[$id] = type_record($t);
    }
  }
  ksort($types);
  $result['types'] = array_values($types);
}
elseif ($mode === 'site') {
  $etm = \Drupal::entityTypeManager();
  $storage = \Drupal::service('config.storage');
  $types = [];
  $entities = [];
  foreach ($etm->getDefinitions() as $id => $t) {
    if (!$t instanceof ConfigEntityTypeInterface) {
      continue;
    }
    $types[] = type_record($t);
    $es = $etm->getStorage($id);
    foreach ($es->loadMultipleOverrideFree() as $entity) {
      $name = $t->getConfigPrefix() . '.' . $entity->id();
      $entities[] = [
        'type' => $id,
        'id' => (string) $entity->id(),
        'name' => $name,
        'stored' => b64($storage->read($name)),
        'to_array' => b64($entity->toArray()),
        'dependency_name' => $entity->getConfigDependencyName(),
      ];
    }
  }
  $result['types'] = $types;
  $result['entities'] = $entities;
  $all = [];
  foreach ($storage->listAll() as $name) {
    $all[] = [$name, b64($storage->read($name))];
  }
  $result['all_config'] = $all;

  $dm = \Drupal::service('config.manager')->getConfigDependencyManager();
  $result['sort_all'] = $dm->sortAll();
  $dependents = [];
  $ext = \Drupal::config('core.extension');
  foreach (array_keys($ext->get('module')) as $m) {
    $dependents[] = ['module', $m, array_keys($dm->getDependentEntities('module', $m))];
  }
  foreach (array_keys($ext->get('theme')) as $th) {
    $dependents[] = ['theme', $th, array_keys($dm->getDependentEntities('theme', $th))];
  }
  foreach ($storage->listAll() as $name) {
    $dependents[] = ['config', $name, array_keys($dm->getDependentEntities('config', $name))];
  }
  $dependents[] = ['content', 'node:article:x', array_keys($dm->getDependentEntities('content', 'node:article:x'))];
  $result['dependents'] = $dependents;
}
elseif ($mode === 'overrides') {
  // 1. A ConfigFactory on a MemoryStorage: the site is not touched.
  $memory = new MemoryStorage();
  $site = \Drupal::service('config.storage');
  $base = [
    'system.site' => $site->read('system.site'),
    'system.performance' => $site->read('system.performance'),
    'node.settings' => $site->read('node.settings'),
    'rupal.test' => [
      'list' => ['x', 'y', 'z'],
      'map' => ['a' => 1, 'b' => ['c' => 2, 'd' => [3, 4]]],
      'flag' => TRUE,
      '7' => 'seven',
    ],
  ];
  foreach ($base as $name => $data) {
    $memory->write($name, $data);
  }
  $fr = [
    'system.site' => ['name' => 'Site FR', 'slogan' => 'Le slogan'],
    'rupal.test' => ['map' => ['a' => 'fr', 'b' => ['d' => ['fr']]], 'list' => [2 => 'zz']],
    'system.missing' => ['only' => 'fr'],
  ];
  $fr_storage = $memory->createCollection('language.fr');
  foreach ($fr as $name => $data) {
    $fr_storage->write($name, $data);
  }
  $module_high = [
    'system.site' => ['page' => ['front' => '/high-front'], 'mail' => 'high@example.com'],
    'rupal.test' => ['list' => [1 => 'm'], 'map' => ['b' => ['c' => 'high']]],
  ];
  $module_low = [
    'system.site' => ['page' => ['front' => '/low-front', '404' => '/low-404'], 'name' => 'Low name'],
    'system.performance' => ['css' => ['preprocess' => FALSE], 'new_key' => 'low'],
    'rupal.test' => ['map' => ['b' => 'low-scalar'], 'flag' => FALSE],
  ];
  $settings = [
    'system.site' => ['name' => 'Settings name', 'page' => ['403' => '/denied']],
    'system.missing' => ['x' => 1],
    'rupal.test' => ['map' => ['b' => ['c' => ['deep' => TRUE]]], 'list' => ['first']],
  ];

  $make_override = function (array $overrides) {
    return new class($overrides) implements ConfigFactoryOverrideInterface {

      public function __construct(private array $overrides) {}

      public function loadOverrides($names) {
        return array_intersect_key($this->overrides, array_flip($names));
      }

      public function getCacheSuffix() {
        return 'rupal';
      }

      public function createConfigObject($name, $collection = StorageInterface::DEFAULT_COLLECTION) {
        return NULL;
      }

      public function getCacheableMetadata($name) {
        return new CacheableMetadata();
      }

    };
  };
  // LanguageConfigFactoryOverride::loadOverrides(): the language collection
  // of the base storage (the class needs the language module).
  $language = new class($memory) implements ConfigFactoryOverrideInterface {

    public function __construct(private StorageInterface $storage) {}

    public function loadOverrides($names) {
      return $this->storage->createCollection('language.fr')->readMultiple($names);
    }

    public function getCacheSuffix() {
      return 'fr';
    }

    public function createConfigObject($name, $collection = StorageInterface::DEFAULT_COLLECTION) {
      return NULL;
    }

    public function getCacheableMetadata($name) {
      return new CacheableMetadata();
    }

  };

  $names = ['system.site', 'system.performance', 'node.settings', 'rupal.test', 'system.missing'];
  $keys = ['', 'name', 'page.front', 'page.404', 'page.403', 'map.b.c', 'map.b', 'list', 'list.1', 'css.preprocess', 'x', 'only', '0', '7', 'flag'];
  $variants = [
    'none' => [[], FALSE],
    'settings' => [[], TRUE],
    'modules' => [[$module_high, $module_low], FALSE],
    'language' => [['language'], FALSE],
    'all' => [[$module_high, $module_low, 'language'], TRUE],
  ];
  $cases = [];
  foreach ($variants as $variant => [$overrides, $with_settings]) {
    $factory = new ConfigFactory($memory, \Drupal::service('event_dispatcher'), \Drupal::service('config.typed'));
    foreach ($overrides as $o) {
      $factory->addOverride($o === 'language' ? $language : $make_override($o));
    }
    $saved = $GLOBALS['config'] ?? NULL;
    $GLOBALS['config'] = $with_settings ? $settings : [];
    foreach ($names as $name) {
      $c = $factory->get($name);
      $e = $factory->getEditable($name);
      $row = [
        'variant' => $variant,
        'config' => $name,
        'is_new' => $c->isNew(),
        'raw' => b64($c->getRawData()),
        'original_no_overrides' => b64($c->getOriginal('', FALSE)),
        'original' => b64($c->getOriginal()),
        'has_overrides' => $c->hasOverrides(),
        'editable_get' => b64($e->get()),
        'editable_is_new' => $e->isNew(),
        'get' => [],
        'has_overrides_key' => [],
      ];
      foreach ($keys as $key) {
        $row['get'][] = [$key, b64($c->get($key))];
        $row['has_overrides_key'][] = [$key, $c->hasOverrides($key)];
      }
      $cases[] = $row;
    }
    $loaded = $factory->loadMultiple(array_reverse($names));
    $cases[] = ['variant' => $variant, 'load_multiple' => array_keys($loaded)];
    $GLOBALS['config'] = $saved;
  }
  $result['input'] = [
    'base' => b64($base),
    'language_fr' => b64($fr),
    'module_high' => b64($module_high),
    'module_low' => b64($module_low),
    'settings' => b64($settings),
  ];
  $result['cases'] = $cases;

  // 2. The real site: \Drupal::config() with a temporary $config override
  // (as if settings.php had `$config['system.site']['name'] = ...`).
  $saved = $GLOBALS['config'] ?? NULL;
  $GLOBALS['config']['system.site']['name'] = 'Rupal override';
  $GLOBALS['config']['system.site']['page']['front'] = '/override-front';
  \Drupal::configFactory()->reset('system.site');
  $result['site'] = [
    'stored' => b64($site->read('system.site')),
    'get' => b64(\Drupal::config('system.site')->get()),
    'editable' => b64(\Drupal::configFactory()->getEditable('system.site')->get()),
  ];
  $GLOBALS['config'] = $saved;
  \Drupal::configFactory()->reset('system.site');
}
else {
  fwrite(STDERR, "unknown mode $mode\n");
  exit(1);
}

$json = json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR);
file_put_contents($out, $json . "\n");
echo "wrote $out (" . strlen($json) . " bytes)\n";
