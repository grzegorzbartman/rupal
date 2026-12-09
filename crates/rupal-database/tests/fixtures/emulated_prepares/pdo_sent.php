<?php

/**
 * @file
 * Golden data: the SQL text that PDO MySQL sends with Drupal's
 * options (`ATTR_EMULATE_PREPARES`, charset utf8mb4, sql_mode
 * 'ANSI,TRADITIONAL') for `execute($args)`, as Drupal binds (all values
 * PARAM_STR), read with `debugDumpParams()` ("Sent SQL").
 *
 * Run in the DDEV web container (PHP 8.5, MySQL 8.0):
 *   docker cp pdo_sent.php ddev-rupal-ref-web:/tmp/pdo_sent.php
 *   docker exec ddev-rupal-ref-web php /tmp/pdo_sent.php > pdo_sent.json
 * It runs SELECTs only (database `db`, no table access).
 */

$pdo = new Pdo\Mysql('mysql:host=db;port=3306;charset=utf8mb4;dbname=db', 'db', 'db', [
  \PDO::ATTR_ERRMODE => \PDO::ERRMODE_EXCEPTION,
  Pdo\Mysql::ATTR_USE_BUFFERED_QUERY => TRUE,
  Pdo\Mysql::ATTR_FOUND_ROWS => TRUE,
  \PDO::ATTR_EMULATE_PREPARES => TRUE,
  Pdo\Mysql::ATTR_MULTI_STATEMENTS => FALSE,
  \PDO::ATTR_STRINGIFY_FETCHES => TRUE,
]);
$pdo->exec('SET NAMES utf8mb4');
$pdo->exec("SET sql_mode = 'ANSI,TRADITIONAL'");

// [name, sql, args]; arg values are typed for the Rust side:
// ['int', n], ['float', x], ['null'], ['str', hex bytes].
$cases = [
  ['ints', 'SELECT :a, :b, :c, :d', [':a' => ['int', 1], ':b' => ['int', -7], ':c' => ['int', 0], ':d' => ['int', PHP_INT_MAX]]],
  ['null', 'SELECT :a IS NULL', [':a' => ['null']]],
  ['floats', 'SELECT :a, :b, :c, :d, :e, :f, :g, :h, :i, :j', [
    ':a' => ['float', 0.1 + 0.2], ':b' => ['float', 1e15], ':c' => ['float', 1e14],
    ':d' => ['float', 123456789012345.0], ':e' => ['float', 1767225600.123],
    ':f' => ['float', 1767225600.1234567], ':g' => ['float', 0.00001],
    ':h' => ['float', -0.0], ':i' => ['float', 1.0], ':j' => ['float', 3.0e300],
  ]],
  ['specials', 'SELECT :a', [':a' => ['str', bin2hex("x'y\\z\"\0\x1a\n\r\t%_")]]],
  ['utf8', 'SELECT :a', [':a' => ['str', bin2hex("Grüße — 日本語 🦀")]]],
  ['quote_after_mb', 'SELECT :a', [':a' => ['str', bin2hex("\u{00bf}'")]]],
  ['empty', 'SELECT :a', [':a' => ['str', '']]],
  ['in_literal_and_comment', "/* :a */ SELECT ':a' AS \":b\", :a", [':a' => ['str', bin2hex('v')]]],
  ['repeated', 'SELECT :a, :b, :a', [':a' => ['str', bin2hex('1')], ':b' => ['int', 2]]],
  ['like_escape', "SELECT 'a' LIKE :a ESCAPE '\\\\'", [':a' => ['str', bin2hex('50\\%')]]],
];

$out = [];
foreach ($cases as [$name, $sql, $typed]) {
  $args = [];
  foreach ($typed as $k => $t) {
    $args[$k] = match ($t[0]) {
      'int' => $t[1],
      'float' => $t[1],
      'null' => NULL,
      'str' => hex2bin($t[1]),
    };
    if ($t[0] === 'float') {
      // JSON keeps the exact double as text with 17 digits.
      $typed[$k] = ['float', sprintf('%.17g', $t[1])];
    }
  }
  $s = $pdo->prepare($sql);
  $s->execute($args);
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
    'row_hex' => array_map(fn($v) => $v === NULL ? NULL : bin2hex((string) $v), $row),
  ];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
