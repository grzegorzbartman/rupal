<?php

/**
 * @file
 * Prints the Schema API arrays that an install creates (JSON).
 *
 * Read-only. Run on a PHP scratch site of generate.sh:
 *   drush --uri=http://inst-php php:script schemas.php
 *
 * - hook_schema: <module>_schema() of the installed modules that have one
 *   (minimal: node, user, dblog; standard adds file, layout_builder).
 * - runtime: tables that PHP services create on first use
 *   (MenuTreeStorage::schemaDefinition(), MatcherDumper::schemaDefinition()).
 * - entity: SqlContentEntityStorageSchema::getEntitySchema() of the installed
 *   SQL content entity types, and the dedicated table schemas of their base
 *   fields.
 */

use Drupal\Core\Entity\Sql\SqlContentEntityStorage;

$out = [
  'hook_schema' => [],
  'runtime' => [],
  'entity' => [],
];
foreach (['node', 'user', 'dblog', 'file', 'layout_builder'] as $module) {
  if (\Drupal::moduleHandler()->moduleExists($module)) {
    \Drupal::moduleHandler()->loadInclude($module, 'install');
    $out['hook_schema'][$module] = ($module . '_schema')();
  }
}

// Both services are private: call the schema methods on bare instances.
$menu = (new \ReflectionClass(\Drupal\Core\Menu\MenuTreeStorage::class))->newInstanceWithoutConstructor();
$out['runtime']['menu_tree'] = (fn() => $this->schemaDefinition())->call($menu);
$dumper = (new \ReflectionClass(\Drupal\Core\Routing\MatcherDumper::class))->newInstanceWithoutConstructor();
$out['runtime']['router'] = (fn() => $this->schemaDefinition())->call($dumper);

$etm = \Drupal::entityTypeManager();
$efm = \Drupal::service('entity_field.manager');
$types = array_keys(array_filter(
  $etm->getDefinitions(),
  fn($t) => $t->entityClassImplements(\Drupal\Core\Entity\ContentEntityInterface::class),
));
sort($types);
foreach ($types as $type) {
  $storage = $etm->getStorage($type);
  if (!$storage instanceof SqlContentEntityStorage) {
    continue;
  }
  $schema_handler = (fn() => $this->getStorageSchema())->call($storage);
  $entity_type = $etm->getDefinition($type);
  $tables = (fn() => $this->getEntitySchema($entity_type, TRUE))->call($schema_handler);
  $mapping = $storage->getTableMapping();
  foreach ($efm->getFieldStorageDefinitions($type) as $name => $definition) {
    if ($mapping->requiresDedicatedTableStorage($definition)) {
      $dedicated = (fn() => $this->getDedicatedTableSchema($definition, $entity_type))->call($schema_handler);
      $tables += $dedicated;
    }
  }
  $out['entity'][$type] = $tables;
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
