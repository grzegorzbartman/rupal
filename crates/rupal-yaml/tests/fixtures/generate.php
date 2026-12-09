<?php

/**
 * @file
 * Golden fixtures for rupal-yaml from Drupal 12.0.0-rc1 (Symfony YAML 8.2).
 *
 * Run in the DDEV container (see generate.sh):
 *   php generate.php files <root> <list.txt> <out.json>
 *     For each path in list.txt (relative to <root>): PHP serialize() of
 *     Yaml::decode() ("ser"), and Yaml::encode() of that value ("enc"),
 *     or the exception message ("error").
 *   php generate.php tricky <out.json>
 *     A list of PHP values ("ser" = serialize($value)) and Yaml::encode($value).
 *
 * Strings that are not valid UTF-8 are written as {"b64": "..."}.
 */

declare(strict_types=1);

use Drupal\Component\Serialization\Yaml;

$mode = $argv[1] ?? '';
$args = array_map(static fn ($p) => $p, array_slice($argv, 2));
// Resolve paths before anything changes the working directory.
foreach ($args as $i => $p) {
  if (file_exists($p)) {
    $args[$i] = realpath($p);
  }
}
require '/var/www/html/vendor/autoload.php';

function j(string $s): string|array {
  return mb_check_encoding($s, 'UTF-8') ? $s : ['b64' => base64_encode($s)];
}

function entry(mixed $value): array {
  $out = ['ser' => j(serialize($value))];
  try {
    $out['enc'] = j(Yaml::encode($value));
  }
  catch (\Throwable $e) {
    $out['enc_error'] = $e->getMessage();
  }
  return $out;
}

$flags = JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR;

if ($mode === 'files') {
  [$root, $list, $out] = $args;
  $result = [];
  foreach (file($list, FILE_IGNORE_NEW_LINES | FILE_SKIP_EMPTY_LINES) as $rel) {
    $raw = file_get_contents($root . '/' . $rel);
    try {
      $value = Yaml::decode($raw);
      $result[$rel] = entry($value);
    }
    catch (\Throwable $e) {
      $result[$rel] = ['error' => $e->getMessage()];
    }
  }
  file_put_contents($out, json_encode($result, $flags) . "\n");
  exit(0);
}

if ($mode === 'tricky') {
  [$out] = $args;
  $strings = [
    '1', '1.0', '1.5', '-1', '+1', '-1.5', '1e3', '1E3', '1e-3', '.5', '5.', '0', '00', '00123', '0123', '-0',
    '0x1F', '0x1f', '0xG', '0o17', '0o8', '0b101', '1_000', '1_000.5', '+1_0', '12:30', '12:30:45',
    'true', 'false', 'True', 'FALSE', 'null', 'NULL', 'Null', '~', '', ' ', '  ', 'y', 'n', 'Y', 'N', 'yes', 'no',
    'Yes', 'NO', 'on', 'off', 'On', 'OFF', '.inf', '-.inf', '.Inf', '.NaN', '.nan', '...', '---', '- x', '-x', '-',
    ' leading space', 'trailing space ', 'a: b', 'a:b', 'a :b', 'a #b', 'a#b', '#x', 'x#', '@x', '`x', '%x', '!x',
    '&x', '*x', '|x', '>x', '?x', '? x', '<x', '=x', '=', '<<', 'x?', 'x!', 'x%', 'x@', 'x|', 'x>', 'x&', 'x*',
    "'", '"', "it's", 'say "hi"', "it's \"x\"", "'''", '\\', '\\n', 'a\\b', "a\tb", "\t", "a\nb", "a\n", "\n",
    "a\n\n", "\n\na", " a\nb", "a\r\nb", "a\rb", "\x00", "\x01", "\x07", "\x08", "\x1b", "\x1f", "\x7f", "a\x7fb",
    "\x0b", "\x0c", 'é', 'naïve café', '日本語', "\u{00A0}", "a\u{00A0}b", "\u{0085}", "\u{2028}", "\u{2029}",
    "\u{FEFF}x", "\u{2003}x", "x\u{2003}y", "\u{3000}", "\u{1F600}", "a\u{2028}\nb",
    '2026-01-01', '2026-1-1', '2026-01-01 10:00:00', '2026-01-01T10:00:00Z', '2026-01-01t10:00:00.5+02:00',
    '20260101', '2026-01-01x', '{x}', '[x]', '{', '}', '[', ']', ',', 'a, b', 'a,b', 'a{b', 'a}b', 'a[b', 'a]b',
    'foo bar', 'foo  bar', 'http://example.com/a?b=c&d=e#f', 'mailto:x@y.z', 'C:\\path', '/path/to', 'a/b',
    '<p>html</p>', '<a href="x">', 'entity:node', 'node.type.page', 'field_tags', '%node', '@count items',
    '!placeholder', ':placeholder', 'a: ', 'a:', ':', '::', 'a::b', "multi\nline\ntext", "multi\nline\ntext\n",
    "  indented\nline", "\n  indented", "line\n  indented\n", "trailing\n\n\n", "tab\tin\nblock", "x\x03y",
    "\xff\xfe", "ok\xc3", '1.0E+25', '1e1000', '-0.0', '0.0', '1.', '.', '+', '+.5', '1e', 'e1', ' 1', '1 ', ' 1 ',
    '0o', '0x', "1\n", "\n1", 'INF', '-INF', 'NAN', '1,000', '$1', '1%', '+-1', '--1', '1-1', '1_', '_1',
  ];
  $cases = [];
  foreach ($strings as $s) {
    $cases[] = ['k' => $s];
    $cases[] = [$s => 'v'];
  }
  $cases[] = $strings;
  $values = [
    0, 1, -1, 42, PHP_INT_MAX, PHP_INT_MIN, 0.1, 1.0, -1.0, 1.5, 1e100, -0.0, 0.0, 1e15, 1e16, 1e17, 1e20, 1e21,
    1.0E-5, 0.0001, 1.0E-7, 123456789.123, 3.14159265358979, 1/3, -2.5e-10, INF, -INF, NAN, true, false, null,
    [], [[]], [[], []], ['a' => []], ['a' => [[]]], [1, 2, 3], [1 => 'a', 2 => 'b'], [0 => 'a', 2 => 'b'],
    [1 => 'a', 0 => 'b'], [-1 => 'x'], ['0' => 'a', '1' => 'b'], ['a', 'b', 'k' => 'c'], ['k' => 'c', 0 => 'a'],
    [10 => 'ten', 'x' => [1, 2], 'y' => ['z' => null]], [[1, [2, [3, []]]]], [['a' => 1], ['b' => 2]],
    ['list' => [['id' => 1, 'v' => [true, false]], ['id' => 2]]],
    ['text' => "line1\nline2"], ['text' => "line1\nline2\n"], ['text' => "line1\n\n"], ['text' => "\n"],
    ['text' => "\n\n"], ['text' => " lead\nx"], ['text' => "\n lead"], ['text' => "a\n\n b\n"],
    ['items' => ["one\ntwo", "three\n"]], ['nested' => ['deep' => ['text' => "a\nb\n"]]],
    ['bin' => "x\x03y"], ['bin' => "\xff"], ["\x03" => 'k'],
  ];
  foreach ($values as $v) {
    $cases[] = $v;
    $cases[] = ['v' => $v];
    $cases[] = [$v];
  }
  // One value with everything at the root, as config:export would write it.
  $cases[] = ['uuid' => '0a1b', 'langcode' => 'en', 'status' => true, 'dependencies' => [], 'weight' => -10,
    'settings' => ['a' => 1.0, 'b' => '1', 'c' => null, 'd' => ['x', 'y'], 'e' => "multi\nline"]];

  $result = [];
  foreach ($cases as $case) {
    $e = entry($case);
    // Decode the PHP output again ("dec"): not always the input value (for example -0.0).
    try {
      $e['dec'] = j(serialize(Yaml::decode(Yaml::encode($case))));
    }
    catch (\Throwable $ex) {
      $e['dec_error'] = $ex->getMessage();
    }
    $result[] = $e;
  }
  file_put_contents($out, json_encode($result, $flags) . "\n");
  exit(0);
}

if ($mode === 'random') {
  // Seeded random values: strings from characters that matter to YAML, nested arrays.
  [$out] = $args;
  mt_srand((int) ($args[2] ?? 20261202));
  $pieces = [' ', '  ', "\n", "\t", ':', ': ', '#', ' #', '-', '- ', '?', '!', '&', '*', '|', '>', '%', '@', '`',
    "'", '"', '\\', ',', '[', ']', '{', '}', '0', '1', '9', '.', 'e', 'E', '+', '_', 'x', 'o', 'a', 'b', 'true',
    'null', 'no', '~', 'é', '日', "\u{00A0}", "\u{2028}", "\x7f", "\x00", "\x1b", "\x03", '2026-01-01', '0x', '0o',
    '.inf', 'abc', 'Hello world', '<p>', '%s', '@x'];
  $rand_string = static function () use ($pieces): string {
    $s = '';
    $n = mt_rand(0, 6);
    for ($k = 0; $k < $n; $k++) {
      $s .= $pieces[mt_rand(0, count($pieces) - 1)];
    }
    return $s;
  };
  $rand_scalar = static function () use ($rand_string): mixed {
    return match (mt_rand(0, 9)) {
      0 => null,
      1 => (bool) mt_rand(0, 1),
      2 => mt_rand(-1000, 1000),
      3 => mt_rand(-1000000, 1000000) / [1, 10, 100, 1000, 7][mt_rand(0, 4)],
      4 => (float) mt_rand(-100, 100),
      default => $rand_string(),
    };
  };
  $rand_value = static function (int $depth) use (&$rand_value, $rand_scalar, $rand_string): mixed {
    if ($depth > 3 || mt_rand(0, 2) === 0) {
      return $rand_scalar();
    }
    $a = [];
    $n = mt_rand(0, 4);
    $list = mt_rand(0, 1) === 0;
    for ($k = 0; $k < $n; $k++) {
      if ($list) {
        $a[] = $rand_value($depth + 1);
      }
      else {
        $key = mt_rand(0, 4) === 0 ? mt_rand(-5, 20) : $rand_string();
        $a[$key] = $rand_value($depth + 1);
      }
    }
    return $a;
  };
  $result = [];
  for ($k = 0; $k < (int) ($args[1] ?? 3000); $k++) {
    $case = ['k' => $rand_value(0)];
    $e = entry($case);
    try {
      $e['dec'] = j(serialize(Yaml::decode(Yaml::encode($case))));
    }
    catch (\Throwable $ex) {
      $e['dec_error'] = $ex->getMessage();
    }
    $result[] = $e;
  }
  file_put_contents($out, json_encode($result, $flags) . "\n");
  exit(0);
}

if ($mode === 'docs' || $mode === 'mutations') {
  // YAML documents for the parser edge cases: serialize(Yaml::decode($doc)) or the error.
  [$out] = $args;
  $docs = [
    '', "\n", '# only a comment', "---\na: 1", "--- \na: 1\n...\n", "%YAML 1.2\n---\na: 1", "a: 1\n---\nb: 2",
    "\u{FEFF}a: 1", "a: 1\r\nb: 2\r\n", "a: 1\rb: 2",
    'x', '1', '1.5', 'true', 'null', '~', '"q"', "'q'", '[1, 2]', '{a: 1}', "- a\n- b", "-\n- b", "- \n- b",
    "a:\nb:", "a: ~\nb: null\nc: Null\nd: NULL\ne: nULL", "a: yes\nb: no\nc: on\nd: off\ne: y\nf: n",
    "a: True\nb: FALSE\nc: tRUE", "a: 0x1F\nb: 0o17\nc: 017\nd: 0b11\ne: -0o17\nf: +0x10\ng: 0x_1F",
    "a: 1_000\nb: 1_000.5\nc: +12\nd: -0\ne: 007\nf: 9223372036854775807\ng: 9223372036854775808\nh: -9223372036854775808",
    "a: 1e3\nb: 1E-3\nc: .5\nd: 5.\ne: -.5\nf: +.5\ng: 1.0e+3\nh: 6.02e23",
    "a: .inf\nb: -.inf\nc: +.inf\nd: .Inf\ne: .INF\nf: .nan\ng: .NaN",
    "a: 2026-01-01\nb: 2026-01-01 10:00:00\nc: 2026-01-01T10:00:00Z\nd: 2026-01-01T10:00:00.5+02:00\ne: 2026-02-30\nf: 1970-01-01",
    "1: a\n2: b", "'1': a\n\"2\": b", "01: a\n-1: b\n-0: c\n1.5: d\n1.0: e", "0x10: a", "a b: c\n'd e': f",
    "a: b # comment\nc: 'd' # c\ne: \"f\"  # c\ng: h#i\nj: k #l",
    "a: 'it''s'\nb: \"say \\\"hi\\\"\"\nc: \"tab\\there\"\nd: \"\\x41\\u00e9\\U0001F600\"\ne: \"\\N\\_\\L\\P\\0\\a\\e\"",
    "a: \"multi\n  line\n\n  text\"\nb: 'single\n  multi'", "a: \"esc \\\n  continued\"",
    "a: |\n  line1\n  line2\nb: 1", "a: |-\n  line1\n  line2\n", "a: |+\n  line1\n\n\nb: 1", "a: |\n  line1\n\n\n",
    "a: |2\n    indented\n  normal\n", "a: |\n\n  after blank\n", "a: >\n  folded\n  text\n\n  para\n", "a: >-\n  f\n    more\n  back\n",
    "a: >+\n  keep\n\n", "a: |\n  # not a comment\n  x", "a: |\nb: 1", "a: |\n", "a: | # comment\n  x\n",
    "a:\n  - 1\n  - 2", "a:\n- 1\n- 2\nb: 3", "- a: 1\n  b: 2\n- c: 3", "- - 1\n  - 2\n- - 3", "-\n  a: 1\n-\n  - x",
    "a:\n  b:\n    c: d\n  e: f\ng: h", "a: [1, [2, 3], {b: c}]", "a: {b: [1, 2], c: {d: e}}", "a: [a: b, c]",
    "a: [\n  1,\n  2\n]", "a: {\n  b: 1,\n  c: 2\n}", "a: []\nb: {}\nc: [ ]\nd: { }", "a: [,]", "a: [1,,2]",
    "a: {b: , c: d}", "a: {b, c}", "a: [\"x, y\", 'z']", "a: {'b': \"c\"}", "a: {1: a, 2: b}", "a: [true, null, ~, 1.5, '1']",
    "a: plain\n  continued\n  lines", "a: plain\n\n  para", "- plain\n  continued", "a: x\n  # comment\n  y",
    "a:\n  # comment\n  b: 1", "a:\n\n  b: 1\n\nc: 2", "a:\n    b: 1\n    c: 2", "a:\n  b: 1\n   c: 2",
    "a: 1\na: 2", "a: \nb: 2", "a: null\na: 2", "a:\n  - b\n  c: d", "  a: 1\n  b: 2", "a: 1\n b: 2",
    "a: &x 1\nb: *x", "a: &x\n  k: v\nb: *x", "base: &b\n  k: v\nc:\n  <<: *b\n  z: 1", "c:\n  <<: [{a: 1}, {b: 2}]",
    "a: !foo bar", "a: !foo\n  b: c", "- !foo bar", "a: !!str 123", "a: !!int '12'", "a: !!float 1", "a: !!binary aGVsbG8=",
    "a: !!null ''", "a: !!bool true", "a: !!binary |\n  aGVs\n  bG8=", "a: !foo |\n  x", "!foo\na: 1", "a: ! x",
    "a: !php/const PHP_EOL", "a: @x", "a: `x", "a: %x", "a: |x", "a: >x", "a: 'x' y", "a: [1, 2] x", "a: \"x", "a: [1, 2",
    "a: b: c", "a:b", "a :b", "'a': b", "a\tb: c", "\ta: 1", "a: \tb", "a: b\t", "- a\n-b", "? a\n: b", "a: {? b: c}",
    "a: 'x'\n  y: z", "a: -", "a: - b", "a: '-'", "- - - x", "-  a\n-   b", "- a\n  - b",
    "a: \u{00e9}t\u{00e9}\nb: \u{65e5}\u{672c}", "a: \"\u{2028}\"", "key with spaces: value with spaces",
    "\"quoted # key\": v\n'x: y': z", "a#b: c", "a #b: c", "a: 'b'\"c\"", "a: >\n\n  x\n", "a: >\n    x\n  y\n",
    "a:\n  b: |\n    nested\n    block\n  c: d", "a:\n  - |\n    in seq\n  - x", "- |\n  root seq block\n- y",
    "|\n  root block\n", ">\n  root folded\n", "- 1\n# comment\n- 2", "a: 1 # c\n# c2\nb: 2\n\n\n",
  ];
  if ($mode === 'mutations') {
    // Seeded random edits of the documents above and of three core config files.
    $seeds = $docs;
    if (($args[3] ?? "") === "all") {
      // Every non-test core YAML file as a seed too.
      $it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator("/var/www/html/web/core", FilesystemIterator::SKIP_DOTS));
      foreach ($it as $file) {
        if (str_ends_with($file->getPathname(), ".yml") && !str_contains($file->getPathname(), "/tests/")) {
          $seeds[] = file_get_contents($file->getPathname());
        }
      }
    }
    foreach (['modules/system/config/install/system.site.yml', 'profiles/standard/config/install/editor.editor.basic_html.yml', 'modules/node/config/optional/views.view.content.yml'] as $f) {
      $seeds[] = file_get_contents('/var/www/html/web/core/' . $f);
    }
    $pieces = [' ', '  ', "\n", "\t", ':', ': ', '#', ' #', '-', '- ', '?', '!', '!!', '&a', '*a', '|', '>', '|-',
      '|+', '|2', '>-', '%', '@', '`', "'", '"', '\\', ',', '[', ']', '{', '}', '0', '1', '.', 'e', 'x', '<<',
      '---', '...', '!foo', '!!binary', '!!str', "\r", 'é', '~', 'null', 'true', '0x1', '1e3', '"a"', "'b'"];
    mt_srand((int) ($args[2] ?? 1202));
    $docs = [];
    for ($k = 0; $k < (int) ($args[1] ?? 6000); $k++) {
      $v = $seeds[$k % count($seeds)];
      $edits = mt_rand(1, 4);
      for ($e = 0; $e < $edits; $e++) {
        $pos = mt_rand(0, strlen($v));
        switch (mt_rand(0, 2)) {
          case 0:
            $v = substr($v, 0, $pos) . substr($v, $pos + 1);
            break;
          case 1:
            $v = substr($v, 0, $pos);
            break;
          default:
            $v = substr($v, 0, $pos) . $pieces[mt_rand(0, count($pieces) - 1)] . substr($v, $pos);
        }
      }
      if (mb_check_encoding($v, 'UTF-8')) {
        $docs[] = $v;
      }
    }
  }
  $result = [];
  foreach ($docs as $doc) {
    try {
      $result[] = ['yaml' => $doc, 'ser' => j(serialize(Yaml::decode($doc)))];
    }
    catch (\Throwable $e) {
      $result[] = ['yaml' => $doc, 'error' => $e->getMessage()];
    }
  }
  file_put_contents($out, json_encode($result, $flags) . "\n");
  exit(0);
}

fwrite(STDERR, "usage: generate.php files <root> <list> <out> | tricky <out> | docs <out> | mutations <out>\n");
exit(1);
