<?php

/**
 * @file
 * The field purge state of a MySQL database as JSON (stdout), without a
 * Drupal bootstrap:
 *   docker exec -i ddev-rupal-ref-web php -- <db> <field> <entity type> < snapshot.php
 *
 * - tables: the field's live and `field_deleted_*` tables: normalized
 *   `SHOW CREATE TABLE` (the table name replaced by `<t>`) and all rows.
 * - state: `field.field.deleted` and `field.storage.deleted` decoded from
 *   PHP's objects or Rupal's JSON into
 *   uuid => {uuid, entity_type, field_name, bundle, field_type/type, deleted}.
 * - config: the field's config rows (raw `serialize()` data, uuid masked).
 * - storage_schema: whether `entity.storage_schema.sql`
 *   `<type>.field_schema_data.<field>` exists.
 * - bundle_field_map: the field's bundles in `entity.definitions.bundle_field_map`.
 * - installed: whether `entity.definitions.installed`
 *   `<type>.field_storage_definitions` names the field (PHP objects; Rupal
 *   does not write the collection).
 * - file_usage: the `file_usage` rows.
 */

$db = $argv[1];
$field = $argv[2];
$et = $argv[3];
$pdo = new PDO("mysql:host=db;dbname=$db;charset=utf8mb4", 'root', 'root');
$pdo->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_EXCEPTION);
$out = ['tables' => [], 'state' => [], 'config' => [], 'storage_schema' => FALSE, 'bundle_field_map' => [], 'installed' => FALSE, 'file_usage' => []];

$tables = $pdo->query('SHOW TABLES')->fetchAll(PDO::FETCH_COLUMN);
sort($tables);
foreach ($tables as $t) {
  if ($t !== "{$et}__$field" && $t !== "{$et}_revision__$field" && !str_starts_with($t, 'field_deleted_')) {
    continue;
  }
  $row = $pdo->query("SHOW CREATE TABLE `$t`")->fetch(PDO::FETCH_NUM);
  $ddl = str_replace("`$t`", '`<t>`', preg_replace('/ AUTO_INCREMENT=\d+/', '', $row[1]));
  $rows = $pdo->query("SELECT * FROM `$t` ORDER BY entity_id, revision_id, delta")->fetchAll(PDO::FETCH_ASSOC);
  $out['tables'][$t] = ['ddl' => $ddl, 'rows' => $rows];
}

function props($v) {
  // An incomplete object (allowed_classes FALSE) or an array: the
  // properties without the visibility mangling.
  $out = [];
  foreach ((array) $v as $k => $item) {
    $k = preg_replace('/^\0[^\0]*\0/', '', (string) $k);
    $out[$k] = $item;
  }
  return $out;
}

foreach (['field.field.deleted', 'field.storage.deleted'] as $key) {
  $st = $pdo->prepare("SELECT value FROM key_value WHERE collection = 'state' AND name = ?");
  $st->execute([$key]);
  $raw = $st->fetchColumn();
  if ($raw === FALSE) {
    $out['state'][$key] = NULL;
    continue;
  }
  $v = @unserialize($raw, ['allowed_classes' => FALSE]);
  if ($v === FALSE && $raw !== 'b:0;') {
    $v = json_decode($raw, TRUE);
  }
  $entries = [];
  foreach ((array) $v as $uuid => $entry) {
    $p = props($entry);
    $entries[$uuid] = [
      'uuid' => $p['uuid'] ?? NULL,
      'entity_type' => $p['entity_type'] ?? NULL,
      'field_name' => $p['field_name'] ?? NULL,
      'bundle' => $p['bundle'] ?? NULL,
      'type' => $p['field_type'] ?? $p['type'] ?? NULL,
      'deleted' => (bool) ($p['deleted'] ?? FALSE),
    ];
  }
  ksort($entries);
  $out['state'][$key] = $entries;
}

$st = $pdo->prepare("SELECT name, data FROM config WHERE collection = '' AND name LIKE ? ORDER BY name");
$st->execute(["field.%.$field"]);
foreach ($st as $r) {
  $out['config'][$r['name']] = preg_replace('/^(a:\d+:\{)s:4:"uuid";s:36:"[0-9a-f-]{36}";/', '$1<uuid>', $r['data']);
}

$st = $pdo->prepare("SELECT COUNT(*) FROM key_value WHERE collection = 'entity.storage_schema.sql' AND name = ?");
$st->execute(["$et.field_schema_data.$field"]);
$out['storage_schema'] = (bool) $st->fetchColumn();

$st = $pdo->prepare("SELECT value FROM key_value WHERE collection = 'entity.definitions.bundle_field_map' AND name = ?");
$st->execute([$et]);
$map = @unserialize((string) $st->fetchColumn(), ['allowed_classes' => FALSE]);
$out['bundle_field_map'] = is_array($map) && isset($map[$field]) ? array_keys($map[$field]['bundles']) : [];

$st = $pdo->prepare("SELECT value FROM key_value WHERE collection = 'entity.definitions.installed' AND name = ?");
$st->execute(["$et.field_storage_definitions"]);
$out['installed'] = str_contains((string) $st->fetchColumn(), "\"$field\"");

if (in_array('file_usage', $tables, TRUE)) {
  $out['file_usage'] = $pdo->query('SELECT * FROM file_usage ORDER BY fid, module, type, id')->fetchAll(PDO::FETCH_ASSOC);
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
