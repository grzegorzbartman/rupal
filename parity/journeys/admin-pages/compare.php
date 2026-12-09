<?php
// Compares the config rows (and user__roles) of two scratch databases after
// the same journey: every config object that differs from the base snapshot
// on either side, decoded, without `uuid`. Excluded: the theme switch of the
// Rupal copy (block.block.*, core.extension, system.theme) and caches.
// Usage: php compare.php <base db> <php db> <rupal db>
[$_, $base, $a, $b] = $argv;
$pdo = new PDO('mysql:host=127.0.0.1;port=26203', 'root', 'root');
function rows(PDO $pdo, string $db): array {
  $out = [];
  foreach ($pdo->query("SELECT name, data FROM `$db`.config WHERE collection = ''") as $r) {
    $v = unserialize($r['data'], ['allowed_classes' => FALSE]);
    if (is_array($v)) {
      unset($v['uuid']);
      // Image effects are keyed by their (random) UUIDs: key them by order.
      if (str_starts_with($r['name'], 'image.style.') && is_array($v['effects'] ?? NULL)) {
        $v['effects'] = array_values(array_map(function ($e) { unset($e['uuid']); return $e; }, $v['effects']));
      }
    }
    $out[$r['name']] = $v;
  }
  ksort($out);
  return $out;
}
function skip(string $name): bool {
  return str_starts_with($name, 'block.block.') || in_array($name, ['core.extension', 'system.theme'], TRUE)
    || str_starts_with($name, 'rupal_');
}
$rb = rows($pdo, $base);
$ra = rows($pdo, $a);
$rr = rows($pdo, $b);
$names = array_unique(array_merge(array_keys($ra), array_keys($rr)));
sort($names);
$changed = 0;
$equal = 0;
$diff = 0;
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
    echo "EQUAL   $n" . ($va === NULL ? ' (deleted on both)' : '') . "\n";
  }
  else {
    $diff++;
    echo "DIFFER  $n\n";
    echo "  php:   " . json_encode($va) . "\n";
    echo "  rupal: " . json_encode($vr) . "\n";
  }
}
$tables = [
  'user__roles' => 'SELECT entity_id, delta, roles_target_id FROM `%s`.user__roles ORDER BY entity_id, delta',
  'path_alias' => 'SELECT id, revision_id, langcode, path, alias, status FROM `%s`.path_alias ORDER BY id',
  'path_alias_revision' => 'SELECT id, revision_id, langcode, path, alias, status, revision_default FROM `%s`.path_alias_revision ORDER BY revision_id',
];
foreach ($tables as $t => $sql) {
  $q = fn($db) => $pdo->query(sprintf($sql, $db))->fetchAll(PDO::FETCH_NUM);
  $same = $q($a) === $q($b);
  echo ($same ? "EQUAL   " : "DIFFER  ") . "table $t (" . count($q($a)) . " rows)\n";
  if (!$same) {
    echo "  php:   " . json_encode($q($a)) . "\n  rupal: " . json_encode($q($b)) . "\n";
  }
  $changed++;
  $same ? $equal++ : $diff++;
}
echo "changed objects: $changed, equal: $equal, differ: $diff\n";
