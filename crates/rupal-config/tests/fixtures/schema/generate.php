<?php

/**
 * @file
 * Golden fixtures for the config schema of rupal-config (Drupal 12.0.0-rc1).
 *
 * Run with Drush in the DDEV project (see generate.sh):
 *   drush php:script generate.php -- definitions <out.json>
 *     All non-test core *.schema.yml files, read by a TypedConfigManager that
 *     sees all of them (no alter hooks): the type names in discovery order and
 *     serialize(getDefinition($type)) for each type.
 *   drush php:script generate.php -- site <out.json>
 *     The active config of this site: for each config object the data, the
 *     resolved type of each element (property path => data type), the
 *     violations of createFromNameAndData()->validate(), and seeded mutations
 *     of the data with their violations. Also the data for the fake services
 *     (plugin IDs, config names, extensions, bundles, choice callbacks) and
 *     serialize(getDefinition()) of each type of this site's manager.
 *
 * PHP values are written as base64 of serialize().
 */

declare(strict_types=1);

use Drupal\Core\Config\InstallStorage;
use Drupal\Core\Config\Schema\ArrayElement;
use Drupal\Core\Config\TypedConfigManager;
use Drupal\Component\Plugin\FallbackPluginManagerInterface;
use Drupal\Component\Plugin\Factory\DefaultFactory;
use Drupal\Core\Cache\NullBackend;

$mode = $extra[0] ?? '';
$out = $extra[1] ?? '';
$core = DRUPAL_ROOT . '/core';

function rupal_ser(mixed $v): string {
  return base64_encode(serialize($v));
}

/**
 * All non-test core schema files: name => folder.
 */
function rupal_schema_folders(string $core): array {
  $folders = [];
  $it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($core, FilesystemIterator::SKIP_DOTS));
  $files = [];
  foreach ($it as $file) {
    $path = $file->getPathname();
    if (str_ends_with($path, '.yml') && str_contains($path, '/config/schema/') && !str_contains($path, '/tests/') && !str_contains($path, '/node_modules/')) {
      $files[] = $path;
    }
  }
  sort($files);
  foreach ($files as $path) {
    $folders[basename($path, '.yml')] = dirname($path);
  }
  return $folders;
}

/**
 * Walks a typed config element: [property path relative to root, type].
 */
function rupal_walk($element, array $keys, array &$types, array &$leaves, array &$mappings): void {
  $types[] = [$keys, $element->getDataDefinition()->getDataType()];
  if ($element instanceof ArrayElement) {
    if ($element instanceof \Drupal\Core\Config\Schema\Mapping) {
      $mappings[] = $keys;
    }
    foreach ($element->getElements() as $key => $child) {
      rupal_walk($child, array_merge($keys, [$key]), $types, $leaves, $mappings);
    }
  }
  else {
    $leaves[] = [$keys, $element->getDataDefinition()->getDataType(), $element->getValue()];
  }
}

/**
 * Targeted mutations: for each constraint name of the elements of a config
 * object, the first element with it gets several bad values.
 */
function rupal_targeted(string $name, array $data, $typed): array {
  $seen = [];
  $targets = [];
  $collect = function ($element, array $keys) use (&$collect, &$seen, &$targets) {
    foreach (array_keys($element->getDataDefinition()->getConstraints()) as $constraint) {
      if ($keys && !isset($seen[$constraint])) {
        $seen[$constraint] = TRUE;
        $targets[] = [$keys, $constraint, $element instanceof ArrayElement];
      }
    }
    if ($element instanceof ArrayElement) {
      foreach ($element->getElements() as $key => $child) {
        $collect($child, array_merge($keys, [$key]));
      }
    }
  };
  $collect($typed, []);
  $result = [];
  foreach ($targets as [$keys, $constraint, $is_array]) {
    $values = $is_array
      ? ['empty_array' => [], 'list' => ['a', 'b'], 'scalar' => 'x', 'unknown_key' => NULL]
      : ['wrong_type' => 12345, 'string' => 'rupal_invalid_choice', 'control_char' => "a\nb\x01", 'empty_string' => '', 'negative' => -5, 'long_string' => str_repeat('a', 300), 'array' => ['x' => 'y'], 'true' => TRUE, 'braces' => 'a{b};', 'float' => 1.5];
    foreach ($values as $kind => $new) {
      $copy = $data;
      $path = $keys;
      if ($kind === 'unknown_key') {
        $path[] = 'rupal_unknown_key';
        $new = 'x';
      }
      $ref = &rupal_ref($copy, $path);
      $ref = $new;
      unset($ref);
      $result[] = ['kind' => "targeted:$constraint:$kind", 'path' => $path, 'value' => rupal_ser($new)] + rupal_violations($name, $copy);
    }
  }
  return $result;
}

function rupal_violations(string $name, array $data): array {
  try {
    $typed = \Drupal::service('config.typed')->createFromNameAndData($name, $data);
    $list = [];
    foreach ($typed->validate() as $v) {
      $list[] = [$v->getPropertyPath(), (string) $v->getMessage()];
    }
    return ['violations' => $list];
  }
  catch (\Throwable $e) {
    return ['exception' => get_class($e) . ': ' . $e->getMessage()];
  }
}

function &rupal_ref(array &$data, array $keys) {
  $ref = &$data;
  foreach ($keys as $k) {
    $ref = &$ref[$k];
  }
  return $ref;
}

/**
 * Seeded mutations of one config object.
 */
function rupal_mutations(string $name, array $data, array $leaves, array $mappings, int $max): array {
  $kinds = ['wrong_type', 'null', 'array', 'remove', 'unknown_key', 'long_string', 'machine_name', 'choice', 'control_char', 'negative', 'empty_string', 'float'];
  $result = [];
  $seed = crc32($name);
  $n = count($leaves);
  if ($n === 0) {
    return [];
  }
  for ($i = 0; $i < $max; $i++) {
    $leaf = $leaves[($seed + $i * 7919) % $n];
    $kind = $kinds[($seed + $i) % count($kinds)];
    [$keys, $type, $value] = $leaf;
    $op = ['kind' => $kind, 'path' => $keys];
    switch ($kind) {
      case 'wrong_type':
        $new = is_string($value) ? 12345 : 'not a number';
        break;
      case 'null':
        $new = NULL;
        break;
      case 'array':
        $new = ['x' => 'y'];
        break;
      case 'remove':
        $new = '__remove__';
        break;
      case 'unknown_key':
        $mkeys = $mappings[($seed + $i) % count($mappings)];
        $op['path'] = array_merge($mkeys, ['rupal_unknown_key']);
        $new = 'x';
        break;
      case 'long_string':
        $new = str_repeat('a', 300);
        break;
      case 'machine_name':
        $new = 'Invalid Name!';
        break;
      case 'choice':
        $new = 'rupal_invalid_choice';
        break;
      case 'control_char':
        $new = "line1\nline2\x01";
        break;
      case 'negative':
        $new = -5;
        break;
      case 'empty_string':
        $new = '';
        break;
      default:
        $new = 1.5;
    }
    $copy = $data;
    if ($new === '__remove__') {
      if (count($keys) === 0) {
        continue;
      }
      $parent_keys = $keys;
      $last = array_pop($parent_keys);
      $parent = &rupal_ref($copy, $parent_keys);
      unset($parent[$last]);
      unset($parent);
      $op['value'] = NULL;
    }
    else {
      $ref = &rupal_ref($copy, $op['path']);
      $ref = $new;
      unset($ref);
      $op['value'] = rupal_ser($new);
    }
    $result[] = $op + rupal_violations($name, $copy);
  }
  return $result;
}

if ($mode === 'definitions') {
  $folders = rupal_schema_folders($core);
  $storage = new class('config/schema') extends InstallStorage {
    public array $rupalFolders = [];

    protected function getAllFolders() {
      return $this->rupalFolders;
    }

  };
  $storage->rupalFolders = $folders;
  $manager = new class(\Drupal::service('config.storage'), $storage, new NullBackend('rupal'), \Drupal::moduleHandler(), \Drupal::service('class_resolver')) extends TypedConfigManager {

    protected function alterDefinitions(&$definitions) {
    }

  };
  $manager->setValidationConstraintManager(\Drupal::service('validation.constraint'));
  $types = array_keys($manager->getDefinitions());
  $defs = [];
  foreach ($types as $type) {
    try {
      $defs[$type] = rupal_ser($manager->getDefinition($type));
    }
    catch (\Throwable $e) {
      $defs[$type] = ['exception' => $e->getMessage()];
    }
  }
  $files = [];
  foreach ($folders as $file => $folder) {
    $files[] = substr($folder, strlen($core) + 1) . "/$file.yml";
  }
  // The resolved types of all default config of core (config/install and
  // config/optional, non-test), with the all-core manager.
  $config = [];
  $it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($core, FilesystemIterator::SKIP_DOTS));
  $paths = [];
  foreach ($it as $file) {
    $path = $file->getPathname();
    if (str_ends_with($path, '.yml') && preg_match('@/config/(install|optional)/@', $path) && !str_contains($path, '/tests/') && !str_contains($path, '/node_modules/')) {
      $paths[] = $path;
    }
  }
  sort($paths);
  foreach ($paths as $path) {
    $name = basename($path, '.yml');
    $entry = ['path' => substr($path, strlen($core) + 1), 'name' => $name];
    try {
      $data = \Drupal\Component\Serialization\Yaml::decode(file_get_contents($path));
      $walk_types = $leaves = $mappings = [];
      rupal_walk($manager->createFromNameAndData($name, $data), [], $walk_types, $leaves, $mappings);
      $entry['types'] = $walk_types;
    }
    catch (\Throwable $e) {
      $entry['exception'] = get_class($e) . ': ' . $e->getMessage();
    }
    $config[] = $entry;
  }
  file_put_contents($out, json_encode(['files' => $files, 'types' => $types, 'definitions' => $defs, 'default_config' => $config], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
  echo count($types), " types from ", count($files), " files\n";
  return;
}

if ($mode === 'site') {
  $typed_manager = \Drupal::service('config.typed');
  $storage = \Drupal::service('config.storage');
  $names = $storage->listAll();
  sort($names);
  $objects = [];
  foreach ($names as $name) {
    $data = $storage->read($name);
    $entry = ['name' => $name, 'data' => rupal_ser($data), 'has_schema' => $typed_manager->hasConfigSchema($name)];
    $types = $leaves = $mappings = [];
    try {
      $typed = $typed_manager->createFromNameAndData($name, $data);
      rupal_walk($typed, [], $types, $leaves, $mappings);
      $entry['types'] = $types;
    }
    catch (\Throwable $e) {
      $entry['types_exception'] = $e->getMessage();
    }
    $entry += rupal_violations($name, $data);
    $entry['mutations'] = $mappings ? rupal_mutations($name, $data, $leaves, $mappings, 12) : [];
    if (isset($typed) && $mappings) {
      try {
        $entry['mutations'] = array_merge($entry['mutations'], rupal_targeted($name, $data, $typed));
      }
      catch (\Throwable $e) {
        $entry['targeted_exception'] = $e->getMessage();
      }
    }
    unset($typed);
    $objects[] = $entry;
  }

  // Data for the fake services.
  $plugin_constraints = [];
  $choice_callbacks = [];
  $walk = function ($node) use (&$walk, &$plugin_constraints, &$choice_callbacks) {
    if (!is_array($node)) {
      return;
    }
    foreach ($node as $key => $value) {
      if ($key === 'PluginExists' && is_array($value) && isset($value['manager'])) {
        $plugin_constraints[$value['manager']][] = $value['interface'] ?? NULL;
      }
      if ($key === 'Choice' && is_array($value) && isset($value['callback'])) {
        $choice_callbacks[] = $value['callback'];
      }
      $walk($value);
    }
  };
  foreach (rupal_schema_folders($core) as $file => $folder) {
    $walk(\Drupal\Component\Serialization\Yaml::decode(file_get_contents("$folder/$file.yml")));
  }
  $plugins = [];
  foreach ($plugin_constraints as $manager_id => $interfaces) {
    if (!\Drupal::hasService($manager_id)) {
      continue;
    }
    $manager = \Drupal::service($manager_id);
    $interfaces = array_values(array_unique(array_filter($interfaces)));
    $ids = [];
    foreach ($manager->getDefinitions() as $id => $definition) {
      $class = DefaultFactory::getPluginClass($id, $definition);
      $ids[$id] = array_values(array_filter($interfaces, fn ($i) => is_a($class, $i, TRUE)));
    }
    $plugins[$manager_id] = [
      'ids' => $ids,
      'fallback' => $manager instanceof FallbackPluginManagerInterface ? $manager->getFallbackPluginId('rupal_missing_plugin') : NULL,
    ];
  }
  $choices = [];
  foreach ($choice_callbacks as $callback) {
    $key = is_array($callback) ? implode('::', $callback) : $callback;
    try {
      $choices[$key] = rupal_ser(array_values(call_user_func(is_string($callback) ? ltrim($callback, '\\') : $callback)));
    }
    catch (\Throwable $e) {
      $choices[$key] = NULL;
    }
  }
  $bundles = [];
  foreach (\Drupal::service('entity_type.bundle.info')->getAllBundleInfo() as $entity_type_id => $info) {
    $bundles[$entity_type_id] = array_map('strval', array_keys($info));
  }
  $config_entity_prefixes = [];
  foreach (\Drupal::entityTypeManager()->getDefinitions() as $id => $type) {
    if ($type instanceof \Drupal\Core\Config\Entity\ConfigEntityTypeInterface) {
      $config_entity_prefixes[$id] = $type->getConfigPrefix();
    }
  }
  // NoFieldItemsExistWithHigherCardinality: MAX(delta) + 1 of each field.
  $field_counts = [];
  foreach (\Drupal::entityTypeManager()->getStorage('field_storage_config')->loadMultiple() as $id => $storage_config) {
    if ($storage_config->hasCustomStorage()) {
      continue;
    }
    $max_alias = 'max_delta';
    $result = \Drupal::entityTypeManager()->getStorage($storage_config->getTargetEntityTypeId())
      ->getAggregateQuery()
      ->aggregate($storage_config->getName() . '.%delta', 'MAX', NULL, $max_alias)
      ->accessCheck(FALSE)
      ->execute();
    $field_counts[$id] = (is_array($result) && $result && $result[0]['max_delta'] !== NULL) ? (int) $result[0]['max_delta'] + 1 : 0;
  }
  $services = [
    'field_counts' => $field_counts,
    'stream_wrappers' => array_keys(\Drupal::service('stream_wrapper_manager')->getWrappers()),
    'plugins' => $plugins,
    'config_names' => $names,
    'modules' => array_keys(\Drupal::moduleHandler()->getModuleList()),
    'themes' => array_keys(\Drupal::service('theme_handler')->listInfo()),
    'available' => [
      'module' => array_keys(\Drupal::service('extension.list.module')->getList()),
      'theme' => array_keys(\Drupal::service('extension.list.theme')->getList()),
      'profile' => array_keys(\Drupal::service('extension.list.profile')->getList()),
    ],
    'install_profile' => \Drupal::installProfile(),
    'regions' => array_map(fn ($theme) => array_map('strval', array_keys($theme->listAllRegions())), \Drupal::service('theme_handler')->listInfo()),
    'bundles' => $bundles,
    'choices' => $choices,
    'config_entity_prefixes' => $config_entity_prefixes,
  ];

  $site_types = array_keys($typed_manager->getDefinitions());
  $site_defs = [];
  foreach ($site_types as $type) {
    if (str_contains($type, '||')) {
      continue;
    }
    $site_defs[$type] = rupal_ser($typed_manager->getDefinition($type));
  }
  file_put_contents($out, json_encode([
    'objects' => $objects,
    'services' => $services,
    'definitions' => $site_defs,
  ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
  echo count($objects), " config objects\n";
  return;
}

/**
 * All scalar leaves as strings ((string) cast), like Form API values.
 */
function rupal_stringify(array $data): array {
  foreach ($data as $k => $v) {
    $data[$k] = is_array($v) ? rupal_stringify($v) : ($v === NULL ? NULL : (string) $v);
  }
  return $data;
}

/**
 * The same data with the key order of every array reversed.
 */
function rupal_reverse(array $data): array {
  $out = [];
  foreach (array_reverse($data, TRUE) as $k => $v) {
    $out[$k] = is_array($v) ? rupal_reverse($v) : $v;
  }
  return $out;
}

if ($mode === 'cast') {
  // StorableConfigBase::castValue(NULL, $data), as Config::save() does it.
  $typed_manager = \Drupal::service('config.typed');
  $storage = \Drupal::service('config.storage');
  $names = $storage->listAll();
  sort($names);
  $result = [];
  foreach ($names as $name) {
    if (!$typed_manager->hasConfigSchema($name)) {
      continue;
    }
    $data = $storage->read($name);
    foreach (['original' => $data, 'strings' => rupal_stringify($data), 'reversed' => rupal_reverse($data)] as $variant => $input) {
      $entry = ['name' => $name, 'variant' => $variant, 'input' => rupal_ser($input)];
      try {
        $config = new \Drupal\Core\Config\Config($name, $storage, \Drupal::service('event_dispatcher'), $typed_manager);
        $config->setData($input);
        $method = new \ReflectionMethod($config, 'castValue');
        $entry['output'] = rupal_ser($method->invoke($config, NULL, $input));
      }
      catch (\Throwable $e) {
        $entry['exception'] = get_class($e) . ': ' . $e->getMessage();
      }
      $result[] = $entry;
    }
  }
  file_put_contents($out, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));
  echo count($result), " cast cases\n";
  return;
}

throw new \InvalidArgumentException("Unknown mode '$mode'");
