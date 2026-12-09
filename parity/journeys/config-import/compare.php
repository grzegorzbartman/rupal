<?php
// Compares two scratch databases after the config import journey (README):
// every config object that differs from the base snapshot on either side,
// decoded, without `uuid`; `core.extension` without the Rupal themes; the
// `config_snapshot` rows; the module's rows of `key_value` (`system.schema`,
// `post_update`). Left out: the Rupal theme switch of the Rupal copy
// (block.block.*, system.theme, rupal_* config) and caches.
// Usage: php compare.php <base db> <php db> <rupal db>
[$_, $base, $a, $b] = $argv;
$pdo = new PDO('mysql:host=127.0.0.1;port=26203', 'root', 'root');
function decode(string $name, $data) {
  $v = unserialize($data, ['allowed_classes' => FALSE]);
  if (is_array($v)) {
    unset($v['uuid']);
    if ($name === 'core.extension') {
      $v['theme'] = array_filter($v['theme'], fn($k) => !str_starts_with($k, 'rupal_'), ARRAY_FILTER_USE_KEY);
    }
  }
  return $v;
}
function rows(PDO $pdo, string $db, string $table = 'config'): array {
  $out = [];
  try {
    $q = $pdo->query("SELECT collection, name, data FROM `$db`.$table");
  }
  catch (PDOException $e) {
    return [];
  }
  foreach ($q as $r) {
    $out[$r['collection'] . ':' . $r['name']] = decode($r['name'], $r['data']);
  }
  ksort($out);
  return $out;
}
function skip(string $key): bool {
  [, $name] = explode(':', $key, 2);
  return str_starts_with($name, 'block.block.') || $name === 'system.theme' || str_starts_with($name, 'rupal_');
}
$changed = $equal = $diff = 0;
foreach (['config', 'config_snapshot'] as $table) {
  $rb = rows($pdo, $base, $table);
  $ra = rows($pdo, $a, $table);
  $rr = rows($pdo, $b, $table);
  $names = array_unique(array_merge(array_keys($ra), array_keys($rr)));
  sort($names);
  foreach ($names as $n) {
    if (skip($n)) {
      continue;
    }
    $va = $ra[$n] ?? NULL;
    $vr = $rr[$n] ?? NULL;
    $vb = $rb[$n] ?? NULL;
    if ($va === $vb && $vr === $vb) {
      continue;
    }
    $changed++;
    if ($va === $vr) {
      $equal++;
      echo "EQUAL   $table $n" . ($va === NULL ? ' (deleted on both)' : '') . "\n";
    }
    else {
      $diff++;
      echo "DIFFER  $table $n\n";
      echo "  php:   " . json_encode($va) . "\n";
      echo "  rupal: " . json_encode($vr) . "\n";
    }
  }
}
$tables = [
  'key_value system.schema' => "SELECT name, value FROM `%s`.key_value WHERE collection = 'system.schema' ORDER BY name",
  'key_value post_update' => "SELECT name, value FROM `%s`.key_value WHERE collection = 'post_update' ORDER BY name",
  'semaphore config_importer' => "SELECT name, value FROM `%s`.semaphore WHERE name = 'config_importer'",
  'file_managed' => "SELECT fid, uid, filename, uri, filemime, filesize, status FROM `%s`.file_managed ORDER BY fid",
];
foreach ($tables as $t => $sql) {
  $q = fn($db) => $pdo->query(sprintf($sql, $db))->fetchAll(PDO::FETCH_NUM);
  $same = $q($a) === $q($b);
  echo ($same ? "EQUAL   " : "DIFFER  ") . "$t (" . count($q($a)) . " rows)\n";
  if (!$same) {
    echo "  php:   " . json_encode($q($a)) . "\n  rupal: " . json_encode($q($b)) . "\n";
  }
  $changed++;
  $same ? $equal++ : $diff++;
}
// The public files the journey wrote (logo and favicon uploads).
$files = function (string $site): array {
  $out = [];
  foreach (glob("/home/dev/rupal-ref/web/sites/$site/files/cfgimp*") as $f) {
    if (is_file($f)) {
      $out[basename($f)] = md5_file($f);
    }
  }
  ksort($out);
  return $out;
};
$fa = $files('cfg-php');
$fr = $files('cfg-rust');
$same = $fa === $fr;
echo ($same ? "EQUAL   " : "DIFFER  ") . "public files (" . count($fa) . ")\n";
if (!$same) {
  echo "  php:   " . json_encode($fa) . "\n  rupal: " . json_encode($fr) . "\n";
}
$changed++;
$same ? $equal++ : $diff++;
echo "compared: $changed, equal: $equal, differ: $diff\n";
