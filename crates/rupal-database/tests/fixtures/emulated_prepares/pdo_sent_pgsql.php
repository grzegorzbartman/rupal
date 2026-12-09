<?php

/**
 * @file
 * Golden data for revision 1: the SQL text that PDO pgsql sends with
 * Drupal's options (`ATTR_EMULATE_PREPARES`, `client_encoding=UTF8`) for
 * `execute($args)` (all values PARAM_STR) and for blob fields bound as
 * `PDO::PARAM_LOB` streams (Drupal's pgsql Insert, Update, Merge, Upsert),
 * read with `debugDumpParams()` ("Sent SQL").
 *
 * Run in the DDEV web container of the PostgreSQL reference site
 * (PHP 8.5, PostgreSQL 18, scripts/ref-extra-db.sh postgres:18):
 *   docker cp pdo_sent_pgsql.php ddev-rupal-ref-postgres-web:/tmp/pdo_sent_pgsql.php
 *   docker exec ddev-rupal-ref-postgres-web php /tmp/pdo_sent_pgsql.php > pdo_sent_pgsql.json
 * It runs SELECTs only (database `db`, no table access).
 */

$pdo = new Pdo\Pgsql('pgsql:host=db dbname=db port=5432 client_encoding=UTF8', 'db', 'db', [
  \PDO::ATTR_ERRMODE => \PDO::ERRMODE_EXCEPTION,
  \PDO::ATTR_EMULATE_PREPARES => TRUE,
  \PDO::ATTR_STRINGIFY_FETCHES => TRUE,
]);

// [name, sql, args]; arg values are typed for the Rust side:
// ['int', n], ['float', x], ['null'], ['str', hex bytes], ['lob', hex bytes].
$cases = [
  ['ints', 'SELECT :a, :b, :c, :d', [':a' => ['int', 1], ':b' => ['int', -7], ':c' => ['int', 0], ':d' => ['int', PHP_INT_MAX]]],
  ['int_column', 'SELECT 1 WHERE 5 = :a', [':a' => ['int', 5]]],
  ['null', 'SELECT :a IS NULL', [':a' => ['null']]],
  ['floats', 'SELECT :a, :b, :c, :d, :e, :f, :g, :h, :i, :j', [
    ':a' => ['float', 0.1 + 0.2], ':b' => ['float', 1e15], ':c' => ['float', 1e14],
    ':d' => ['float', 123456789012345.0], ':e' => ['float', 1767225600.123],
    ':f' => ['float', 1767225600.1234567], ':g' => ['float', 0.00001],
    ':h' => ['float', -0.0], ':i' => ['float', 1.0], ':j' => ['float', 3.0e300],
  ]],
  ['specials', 'SELECT :a', [':a' => ['str', bin2hex("x'y\\z\"\x1a\n\r\t%_?:\$1")]]],
  ['utf8', 'SELECT :a', [':a' => ['str', bin2hex("Grüße — 日本語 🦀")]]],
  ['empty', 'SELECT :a', [':a' => ['str', '']]],
  ['in_literal_and_comment', "/* :a */ SELECT ':a' AS \":b\", :a", [':a' => ['str', bin2hex('v')]]],
  ['repeated', 'SELECT :a, :b, :a', [':a' => ['str', bin2hex('1')], ':b' => ['int', 2]]],
  ['cast', 'SELECT :a::text, CAST(:b AS integer)', [':a' => ['str', bin2hex('7')], ':b' => ['str', bin2hex('8')]]],
  ['like_escape', "SELECT 'a' ILIKE :a ESCAPE '\\'", [':a' => ['str', bin2hex('50\\%')]]],
  ['lob', 'SELECT encode(:a, \'hex\'), :b', [':a' => ['lob', bin2hex("\x00\x01'\\\xff\xfeabc")], ':b' => ['str', bin2hex('t')]]],
  ['lob_utf8', 'SELECT encode(:a, \'hex\')', [':a' => ['lob', bin2hex('a:1:{s:1:"x";s:2:"ü";}')]]],
  ['lob_empty', 'SELECT encode(:a, \'hex\')', [':a' => ['lob', '']]],
];

$out = [];
foreach ($cases as [$name, $sql, $typed]) {
  $s = $pdo->prepare($sql);
  $lobs = [];
  foreach ($typed as $k => $t) {
    if ($t[0] === 'lob') {
      // Drupal's pgsql Insert: a php://memory stream bound as PARAM_LOB.
      $lobs[$k] = fopen('php://memory', 'a');
      fwrite($lobs[$k], hex2bin($t[1]));
      rewind($lobs[$k]);
      $s->bindParam($k, $lobs[$k], \PDO::PARAM_LOB);
      continue;
    }
    $v = match ($t[0]) {
      'int' => $t[1],
      'float' => $t[1],
      'null' => NULL,
      'str' => hex2bin($t[1]),
    };
    // execute($args) binds every value as PARAM_STR.
    $s->bindValue($k, $v, \PDO::PARAM_STR);
    if ($t[0] === 'float') {
      // JSON keeps the exact double as text with 17 digits.
      $typed[$k] = ['float', sprintf('%.17g', $t[1])];
    }
  }
  $s->execute();
  ob_start();
  $s->debugDumpParams();
  $d = ob_get_clean();
  preg_match('/Sent SQL: \[\d+\] (.*)\nParams/s', $d, $m);
  $row = $s->fetch(\PDO::FETCH_NUM);
  $out[] = [
    'name' => $name,
    'sql' => $sql,
    'args' => $typed,
    'sent_hex' => bin2hex($m[1]),
    'row_hex' => array_map(fn($v) => $v === NULL ? NULL : bin2hex(is_resource($v) ? stream_get_contents($v) : (string) $v), $row),
  ];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
