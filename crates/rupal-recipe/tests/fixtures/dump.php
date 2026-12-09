<?php

/**
 * @file
 * Dumps the recipe-relevant state of a MySQL database as JSON (stdout).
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
 * - rows: every content table (not config, key_value, caches, logs, router)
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
      if ($class === 'Drupal\\Core\\Config\\Checkpoint\\Checkpoint') {
        unset($props['__PHP_Incomplete_Class_Name']);
        return ['__class' => $class] + array_map('to_json_value', $props);
      }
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

// All rows of the content tables (not config, key_value, caches, logs,
// router), each table ordered by its primary key.
$skip = '/^(cache_.*|cachetags|config|key_value|key_value_expire|router|watchdog|sessions|semaphore|flood|queue|batch)$/';
foreach ($tables as $t) {
  if (preg_match($skip, $t)) {
    continue;
  }
  $pk = $pdo->query("SHOW KEYS FROM `$t` WHERE Key_name = 'PRIMARY'")->fetchAll(PDO::FETCH_ASSOC);
  usort($pk, fn($a, $b) => $a['Seq_in_index'] <=> $b['Seq_in_index']);
  $order = $pk ? implode(', ', array_map(fn($k) => '`' . $k['Column_name'] . '`', $pk)) : '1';
  $out['rows'][$t] = $pdo->query("SELECT * FROM `$t` ORDER BY $order")->fetchAll(PDO::FETCH_ASSOC);
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
