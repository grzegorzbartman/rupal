<?php

/**
 * @file
 * Dumps the install-relevant state of a MySQL database as JSON (stdout).
 *
 * Runs with plain PHP + PDO (no Drupal bootstrap), so it can dump a database
 * that PHP Drupal installed and one that Rupal installed the same way:
 *   docker exec -i ddev-rupal-ref-web php -- <db> < dump.php
 *
 * Output keys:
 * - tables: table name => normalized `SHOW CREATE TABLE` (no AUTO_INCREMENT=N).
 * - counts: table name => row count.
 * - config: name => raw PHP-serialized `data` (decode in Rust: exact types).
 * - key_value: collection => name => decoded value as JSON ({"__class": C}
 *   for objects), or {"__raw": bytes} when the value is not PHP-serialized.
 * - rows: selected tables (users, users_field_data, user__roles, menu_tree)
 *   as lists of rows (column => string|null), ordered by primary key.
 */

$db = $argv[1] ?? 'inst_php';
$pdo = new PDO("mysql:host=db;dbname=$db;charset=utf8mb4", 'root', 'root');
$pdo->setAttribute(PDO::ATTR_ERRMODE, PDO::ERRMODE_EXCEPTION);

function to_json_value($v) {
  if (is_object($v)) {
    $class = get_class($v);
    if ($v instanceof __PHP_Incomplete_Class) {
      $props = (array) $v;
      $class = $props['__PHP_Incomplete_Class_Name'] ?? $class;
    }
    return ['__class' => $class];
  }
  if (is_array($v)) {
    $out = [];
    foreach ($v as $k => $item) {
      $out[$k] = to_json_value($item);
    }
    return $out;
  }
  return $v;
}

$out = ['database' => $db, 'tables' => [], 'counts' => [], 'config' => [], 'key_value' => [], 'rows' => []];
$tables = $pdo->query('SHOW TABLES')->fetchAll(PDO::FETCH_COLUMN);
sort($tables);
foreach ($tables as $t) {
  $row = $pdo->query("SHOW CREATE TABLE `$t`")->fetch(PDO::FETCH_NUM);
  $sql = preg_replace('/ AUTO_INCREMENT=\d+/', '', $row[1]);
  $out['tables'][$t] = $sql;
  $out['counts'][$t] = (int) $pdo->query("SELECT COUNT(*) FROM `$t`")->fetchColumn();
}

if (in_array('config', $tables, TRUE)) {
  foreach ($pdo->query("SELECT name, data FROM config WHERE collection = '' ORDER BY name") as $r) {
    $out['config'][$r['name']] = $r['data'];
  }
}

if (in_array('key_value', $tables, TRUE)) {
  foreach ($pdo->query('SELECT collection, name, value FROM key_value ORDER BY collection, name') as $r) {
    $raw = $r['value'];
    $v = @unserialize($raw, ['allowed_classes' => FALSE]);
    if ($v === FALSE && $raw !== 'b:0;') {
      $v = ['__raw' => $raw];
    }
    else {
      $v = to_json_value($v);
    }
    $out['key_value'][$r['collection']][$r['name']] = $v;
  }
}

$keyed = [
  'users' => 'uid',
  'users_field_data' => 'uid',
  'user__roles' => 'entity_id, delta',
  'menu_tree' => 'id',
];
foreach ($keyed as $t => $order) {
  if (in_array($t, $tables, TRUE)) {
    $out['rows'][$t] = $pdo->query("SELECT * FROM `$t` ORDER BY $order")->fetchAll(PDO::FETCH_ASSOC);
  }
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
