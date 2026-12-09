<?php

/**
 * @file
 * Golden fixture generator for rupal-component: Graph, Uuid, Transliteration,
 * Gettext, Datetime, Diff (Drupal\Component outside Utility).
 *
 * Runs in the DDEV reference site (PHP 8.5, Drupal 12.0.0-rc1). See
 * generate-component.sh next to this file. Usage inside the container:
 *   php rupal-spikes/component/generate_component.php <out_dir> [part ...]
 *
 * Inputs: the data providers of Drupal's own unit tests (loaded with a stub
 * PHPUnit TestCase), hand-picked edge cases and seeded random input
 * (mt_srand). Outputs always come from the real Drupal classes.
 */

declare(strict_types=1);

if (($argv[1] ?? '') === '--plural-child') {
  ini_set('display_errors', 'stderr');
  require '/var/www/html/vendor/autoload.php';
  plural_child(base64_decode($argv[2]));
  exit(0);
}

$out_dir = realpath($argv[1] ?? '');
if ($out_dir === FALSE || !is_dir($out_dir)) {
  fwrite(STDERR, "Usage: generate_component.php <existing out dir> [part ...]\n");
  exit(1);
}
$parts = array_slice($argv, 2) ?: ['graph', 'uuid', 'transliteration', 'gettext', 'datetime', 'diff'];

require '/var/www/html/vendor/autoload.php';
const CORE = '/var/www/html/web/core';

if (!class_exists('PHPUnit\Framework\TestCase')) {
  eval('namespace PHPUnit\Framework; abstract class TestCase {}');
}

function write_fixture(string $dir, string $name, array $data): void {
  $flags = JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE;
  $parts = [];
  foreach ($data as $key => $cases) {
    if (is_array($cases) && array_is_list($cases)) {
      $lines = array_map(fn($c) => '    ' . json_encode($c, $flags), $cases);
      $parts[] = '  ' . json_encode((string) $key) . ": [\n" . implode(",\n", $lines) . "\n  ]";
    }
    else {
      $parts[] = '  ' . json_encode((string) $key) . ': ' . json_encode($cases, $flags);
    }
  }
  file_put_contents("$dir/$name.json", "{\n" . implode(",\n", $parts) . "\n}\n");
  $counts = array_map(fn($c) => is_array($c) ? count($c) : 1, $data);
  fwrite(STDERR, sprintf("%s.json: %d cases (%s)\n", $name, array_sum($counts), json_encode($counts)));
}

/**
 * A list of [key, value] pairs: keeps PHP key types and order.
 */
function pairs(array $a): array {
  $out = [];
  foreach ($a as $k => $v) {
    $out[] = [$k, $v];
  }
  return $out;
}

/**
 * A PHP string for JSON: the string, or {"__bytes": hex} if not UTF-8.
 */
function bstr(string $s) {
  return mb_check_encoding($s, 'UTF-8') ? $s : ['__bytes' => bin2hex($s)];
}

/**
 * A random string of up to $max tokens from $alphabet.
 */
function rnd_str(array $alphabet, int $max): string {
  $n = mt_rand(0, $max);
  $s = '';
  for ($i = 0; $i < $n; $i++) {
    $s .= $alphabet[mt_rand(0, count($alphabet) - 1)];
  }
  return $s;
}

function rnd_bytes(int $n): string {
  $b = '';
  for ($k = 0; $k < $n; $k++) {
    $b .= chr(mt_rand(0, 255));
  }
  return $b;
}

/* ------------------------------------------------------------------ Graph */

function graph_case(array $graph): array {
  $input = [];
  foreach ($graph as $vertex => $data) {
    $input[] = [$vertex, pairs($data['edges'] ?? [])];
  }
  $result = (new \Drupal\Component\Graph\Graph($graph))->searchAndSort();
  $output = [];
  foreach ($result as $vertex => $data) {
    $output[] = [$vertex, [
      'paths' => pairs($data['paths']),
      'reverse_paths' => pairs($data['reverse_paths'] ?? []),
      'component' => $data['component'],
      'weight' => $data['weight'],
    ]];
  }
  return ['input' => $input, 'output' => $output];
}

function gen_graph(string $dir): void {
  $cases = [];
  // GraphTest::testDepthFirstSearch.
  $test = [1 => [2], 2 => [3, 4], 3 => [], 4 => [3], 5 => [6], 7 => [4, 5], 8 => [9], 9 => []];
  $g = [];
  foreach ($test as $v => $edges) {
    $g[$v] = [];
    foreach ($edges as $e) {
      $g[$v]['edges'][$e] = TRUE;
    }
  }
  $cases[] = graph_case($g);
  // Edge cases.
  $cases[] = graph_case([]);
  $cases[] = graph_case(['a' => []]);
  $cases[] = graph_case(['a' => ['edges' => ['a' => TRUE]]]);
  $cases[] = graph_case(['a' => ['edges' => ['b' => TRUE]], 'b' => ['edges' => ['a' => TRUE]]]);
  $cases[] = graph_case(['a' => ['edges' => ['b' => 1, 'c' => 2]], 'b' => ['edges' => ['c' => 3]], 'c' => []]);
  $cases[] = graph_case(['a' => ['edges' => ['missing' => TRUE, 'b' => TRUE]], 'b' => ['edges' => ['missing2' => 5]]]);
  $cases[] = graph_case([0 => ['edges' => ['x' => TRUE]], 'x' => ['edges' => [0 => TRUE]], 'y' => ['edges' => ['x' => TRUE]]]);

  // Core modules, as ModuleHandler::buildModuleDependencies() builds it.
  $modules = [];
  foreach (glob(CORE . '/modules/*/*.info.yml') as $file) {
    $modules[basename($file, '.info.yml')] = \Drupal\Component\Serialization\Yaml::decode(file_get_contents($file));
  }
  foreach (glob(CORE . '/profiles/*/*.info.yml') as $file) {
    $modules[basename($file, '.info.yml')] = \Drupal\Component\Serialization\Yaml::decode(file_get_contents($file));
  }
  $g = [];
  foreach ($modules as $name => $info) {
    $g[$name]['edges'] = [];
    foreach (array_merge($info['dependencies'] ?? [], $info['install'] ?? []) as $dep) {
      $d = \Drupal\Core\Extension\Dependency::createFromString($dep);
      $g[$name]['edges'][$d->getName()] = TRUE;
    }
  }
  $cases[] = graph_case($g);
  // Same graph, reversed vertex order.
  $cases[] = graph_case(array_reverse($g, TRUE));

  // Random graphs: int and string vertices, cycles, missing vertices.
  for ($i = 0; $i < 300; $i++) {
    $n = mt_rand(1, 14);
    $names = [];
    for ($j = 0; $j < $n; $j++) {
      $names[] = mt_rand(0, 2) ? 'v' . mt_rand(0, 20) : mt_rand(0, 20);
    }
    $names = array_values(array_unique($names, SORT_REGULAR));
    $g = [];
    foreach ($names as $v) {
      $g[$v] = [];
      $m = mt_rand(0, 4);
      for ($k = 0; $k < $m; $k++) {
        $target = mt_rand(0, 6) ? $names[mt_rand(0, count($names) - 1)] : 'm' . mt_rand(0, 3);
        $g[$v]['edges'][$target] = mt_rand(0, 3) ? TRUE : mt_rand(1, 9);
      }
    }
    $cases[] = graph_case($g);
  }
  write_fixture($dir, 'graph', ['searchAndSort' => $cases]);
}

/* ------------------------------------------------------------------- Uuid */

// Php::generate() calls random_bytes() unqualified: a function of the same
// name in its namespace replaces it, so the real class runs on known bytes.
// Defined before the first generate() call (PHP caches the lookup).
eval('namespace Drupal\Component\Uuid; function random_bytes(int $n): string { return $GLOBALS["rupal_uuid_bytes"] ?? \random_bytes($n); }');

function gen_uuid(string $dir): void {
  require_once CORE . '/tests/Drupal/Tests/Component/Uuid/UuidTest.php';
  $valid = [];
  foreach (\Drupal\Tests\Component\Uuid\UuidTest::providerTestValidation() as $c) {
    $valid[] = [$c[0], \Drupal\Component\Uuid\Uuid::isValid($c[0])];
  }
  $edge = [
    '', "6ba7b810-9dad-11d1-80b4-00c04fd430c8\n", "6ba7b810-9dad-11d1-80b4-00c04fd430c8\n\n",
    "\n6ba7b810-9dad-11d1-80b4-00c04fd430c8", "6ba7b810-9dad-11d1-80b4-00c04fd430c8\r",
    '6BA7B810-9DAD-11D1-80B4-00C04FD430C8', '6ba7b8109dad11d180b400c04fd430c8',
    '{6ba7b810-9dad-11d1-80b4-00c04fd430c8}', '6ba7b810-9dad-11d1-80b4-00c04fd430c8 ',
    ' 6ba7b810-9dad-11d1-80b4-00c04fd430c8', '6ba7b810-9dad-11d1-80b4_00c04fd430c8',
    'g ba7b810-9dad-11d1-80b4-00c04fd430c8', '6ba7b810-9dad-11d1-80b4-00c04fd430c',
    "6ba7b810-9dad-11d1-80b4-00c04fd430c8\0", '６ba7b810-9dad-11d1-80b4-00c04fd430c8',
  ];
  foreach ($edge as $s) {
    $valid[] = [$s, \Drupal\Component\Uuid\Uuid::isValid($s)];
  }
  $chars = str_split('0123456789abcdefABCDEF-g ' . "\n");
  for ($i = 0; $i < 200; $i++) {
    // Mutate a valid UUID in zero to two places.
    $GLOBALS['rupal_uuid_bytes'] = rnd_bytes(16);
    $u = (new \Drupal\Component\Uuid\Php())->generate();
    $n = mt_rand(0, 2);
    for ($k = 0; $k < $n; $k++) {
      $pos = mt_rand(0, strlen($u));
      $c = $chars[mt_rand(0, count($chars) - 1)];
      $u = match (mt_rand(0, 2)) {
        0 => substr($u, 0, $pos) . $c . substr($u, $pos + 1),
        1 => substr($u, 0, $pos) . $c . substr($u, $pos),
        2 => substr($u, 0, $pos) . substr($u, $pos + 1),
      };
    }
    $valid[] = [$u, \Drupal\Component\Uuid\Uuid::isValid($u)];
  }

  $generate = [];
  $byte_cases = [str_repeat("\0", 16), str_repeat("\xff", 16), "\x01\x23\x45\x67\x89\xab\xcd\xef\xfe\xdc\xba\x98\x76\x54\x32\x10"];
  for ($i = 0; $i < 200; $i++) {
    $byte_cases[] = rnd_bytes(16);
  }
  foreach ($byte_cases as $b) {
    $GLOBALS['rupal_uuid_bytes'] = $b;
    $generate[] = [bin2hex($b), (new \Drupal\Component\Uuid\Php())->generate()];
  }
  unset($GLOBALS['rupal_uuid_bytes']);
  write_fixture($dir, 'uuid', ['isValid' => $valid, 'generate' => $generate]);
}

/* -------------------------------------------------------- Transliteration */

function gen_transliteration(string $dir): void {
  require_once CORE . '/tests/Drupal/Tests/Component/Transliteration/PhpTransliterationTest.php';
  $test = '\Drupal\Tests\Component\Transliteration\PhpTransliterationTest';
  $t = new \Drupal\Component\Transliteration\PhpTransliteration();

  $translit = [];
  $add = function (string $s, string $lang, string $unknown, ?int $max) use (&$translit, $t) {
    $translit[] = [bstr($s), $lang, $unknown, $max, $t->transliterate($s, $lang, $unknown, $max)];
  };
  foreach ($test::providerTestPhpTransliteration() as $c) {
    $add($c[1], $c[0], $c[3] ?? '?', $c[4] ?? NULL);
  }
  $langs = ['en', 'de', 'da', 'eo', 'kg', 'uk', 'tr', 'pl', 'fr', 'de-ch', 'DE', '../de', 'd!e', '', 'x00'];
  $unknowns = ['?', '_', '', 'é', '--', '??', '?x'];
  $alphabet = [
    'a', 'Z', ' ', '?', '-', '.', 'Ä', 'ö', 'ß', 'Å', 'ø', 'Æ', 'Œ', 'Ĉ', 'ĝ', 'ŭ', 'ı', 'İ', 'ş', 'ğ',
    'ц', 'Щ', 'ї', 'є', 'ґ', 'Ң', 'ү', 'ө', 'ʼ', '’', "'", 'α', 'Ω', 'ש', 'ع', 'ह', '中', '文', 'あ', 'カ',
    '한', 'ᐑ', '𐌰', '😀', '€', '™', '½', "\u{301}", "\u{FEFF}", "\u{A0}", "\x80", "\xF8", "\xC3", "\xE2\x82",
    "\xED\xA0\x80", "\xC0\xAF", "\xF4\x90\x80\x80", "\t", "\n", 'Ǆ', 'ǅ', 'Ŋ', 'Ð', 'þ', 'ﬁ', 'Ａ', '①',
  ];
  for ($i = 0; $i < 600; $i++) {
    $max = mt_rand(0, 2) ? NULL : mt_rand(0, 25);
    $add(rnd_str($alphabet, 12), $langs[mt_rand(0, count($langs) - 1)], $unknowns[mt_rand(0, count($unknowns) - 1)], $max);
  }
  // A question mark in the input and an unknown character that is not '?'
  // (the hash replacement in transliterate()).
  foreach (['?', '??', "a?\x80?", "\x80", "?\xF8"] as $s) {
    foreach (['_', '', '?', 'é', '?x'] as $u) {
      $add($s, 'en', $u, NULL);
    }
  }
  // Every BMP code point (and some above), 64 per case, in some languages.
  $sweep = [];
  foreach (['en', 'de', 'da', 'eo', 'kg', 'uk'] as $lang) {
    $ranges = $lang === 'en' ? [[0x00, 0xFFFF], [0x10000, 0x103FF], [0x1F600, 0x1F63F]] : [[0x00, 0x4FF], [0x2000, 0x20FF]];
    foreach ($ranges as [$from, $to]) {
      for ($start = $from; $start <= $to; $start += 64) {
        $s = '';
        for ($c = $start; $c < $start + 64 && $c <= $to; $c++) {
          if ($c >= 0xD800 && $c <= 0xDFFF) {
            continue;
          }
          $s .= mb_chr($c, 'UTF-8');
        }
        // One marker per code point so that the Rust test can find the
        // character that differs: transliterate each code point alone.
        $out = [];
        foreach (mb_str_split($s) as $ch) {
          $out[] = $t->transliterate($ch, $lang);
        }
        $sweep[] = [$lang, $start, $out];
      }
    }
  }

  $remove = [];
  foreach ($test::providerTestPhpTransliterationRemoveDiacritics() as $c) {
    $remove[] = [$c[0], $t->removeDiacritics($c[0])];
  }
  for ($i = 0; $i < 300; $i++) {
    $s = rnd_str($alphabet, 12);
    if (mb_check_encoding($s, 'UTF-8')) {
      $remove[] = [$s, $t->removeDiacritics($s)];
    }
  }
  for ($start = 0x80; $start <= 0x2FF; $start += 64) {
    $s = '';
    for ($c = $start; $c < $start + 64; $c++) {
      $s .= mb_chr($c, 'UTF-8');
    }
    $remove[] = [$s, $t->removeDiacritics($s)];
  }
  write_fixture($dir, 'transliteration', ['transliterate' => $translit, 'sweep' => $sweep, 'removeDiacritics' => $remove]);
}

/* ---------------------------------------------------------------- Gettext */

/**
 * PoHeader::parsePluralForms() result, encoded.
 *
 * Runs in a child process with a time limit: some malformed formulas make
 * evaluatePlural() loop forever.
 */
function plural_result(string $formula): array {
  $cmd = 'timeout 2 php ' . escapeshellarg(__FILE__) . ' --plural-child ' . escapeshellarg(base64_encode($formula)) . ' 2>/dev/null';
  $out = shell_exec($cmd);
  if ($out === NULL || $out === FALSE || $out === '') {
    return ['hang' => TRUE];
  }
  return json_decode($out, TRUE, 512, JSON_THROW_ON_ERROR);
}

function plural_child(string $formula): void {
  try {
    $r = (new \Drupal\Component\Gettext\PoHeader())->parsePluralForms($formula);
    if ($r === FALSE) {
      $out = ['false' => TRUE];
    }
    else {
      $out = ['ok' => [$r[0], pairs($r[1])]];
    }
  }
  catch (\Throwable $e) {
    $out = ['error' => get_class($e)];
  }
  echo json_encode($out, JSON_THROW_ON_ERROR | JSON_PRESERVE_ZERO_FRACTION);
}

function rnd_plural_expr(int $depth): string {
  $r = mt_rand(0, $depth > 3 ? 1 : 9);
  if ($r === 0) {
    return 'n';
  }
  if ($r === 1) {
    return (string) [0, 1, 2, 3, 4, 5, 10, 11, 20, 100, 0][mt_rand(0, 10)];
  }
  if ($r <= 6) {
    $ops = ['==', '!=', '<', '>', '<=', '>=', '+', '-', '*', '/', '%', '&&', '||', '%', '%', '=='];
    $e = rnd_plural_expr($depth + 1) . $ops[mt_rand(0, count($ops) - 1)] . rnd_plural_expr($depth + 1);
    return mt_rand(0, 2) ? "($e)" : $e;
  }
  $e = rnd_plural_expr($depth + 1) . '?' . rnd_plural_expr($depth + 1) . ':' . rnd_plural_expr($depth + 1);
  return mt_rand(0, 2) ? "($e)" : $e;
}

function rnd_mutate(string $s, string $chars, int $max): string {
  $n = mt_rand(1, $max);
  for ($k = 0; $k < $n; $k++) {
    $pos = mt_rand(0, strlen($s));
    $c = $chars[mt_rand(0, strlen($chars) - 1)];
    $s = match (mt_rand(0, 2)) {
      0 => substr($s, 0, $pos) . $c . substr($s, $pos + 1),
      1 => substr($s, 0, $pos) . $c . substr($s, $pos),
      2 => substr($s, 0, $pos) . substr($s, $pos + 1),
    };
  }
  return $s;
}

/**
 * Encodes a PoItem: context, source, translation, plural, comment, langcode.
 */
function po_item($item): array {
  $enc = function ($v) {
    if (is_array($v)) {
      return ['__a' => array_map(fn($p) => [$p[0], bstr((string) $p[1])], pairs($v))];
    }
    return is_string($v) ? bstr($v) : $v;
  };
  return [
    'context' => $enc($item->getContext()),
    'source' => $enc($item->getSource()),
    'translation' => $enc($item->getTranslation()),
    'plural' => $item->isPlural(),
    'comment' => $enc($item->getComment()),
  ];
}

function po_read(string $content): array {
  $file = tempnam(sys_get_temp_dir(), 'po');
  file_put_contents($file, $content);
  $reader = new \Drupal\Component\Gettext\PoStreamReader();
  $reader->setURI($file);
  $reader->setLangcode('xx');
  $items = [];
  $seeks = [];
  $error = NULL;
  try {
    $reader->open();
    while ($item = $reader->readItem()) {
      $items[] = po_item($item);
      $seeks[] = $reader->getSeek();
    }
  }
  catch (\Throwable $e) {
    $error = get_class($e);
  }
  $header = $reader->getHeader();
  $errors = (fn() => $this->errors)->call($reader) ?? [];
  unlink($file);
  return [
    'header_plural_forms' => $header ? $header->getPluralForms() : NULL,
    'items' => $items,
    'seeks' => $seeks,
    'errors' => array_map(fn($m) => str_replace($file, 'URI', (string) $m), $errors),
    'exception' => $error,
  ];
}

function gen_gettext(string $dir): void {
  require_once CORE . '/tests/Drupal/Tests/Component/Gettext/PoHeaderTest.php';
  require_once CORE . '/tests/Drupal/Tests/Component/Gettext/PoItemTest.php';

  // parsePluralForms().
  $formulas = [];
  foreach (\Drupal\Tests\Component\Gettext\PoHeaderTest::providerTestPluralsFormula() as $c) {
    $formulas[] = $c[0];
  }
  // Formulas of real languages (gettext manual, Drupal localize server).
  $formulas = array_merge($formulas, [
    'nplurals=2; plural=n != 1;',
    'nplurals=2; plural=(n != 1);',
    'nplurals=1; plural=0;',
    'nplurals=2; plural=n>1;',
    'nplurals=3; plural=n%10==1 && n%100!=11 ? 0 : n != 0 ? 1 : 2;',
    'nplurals=3; plural=n==1 ? 0 : n==2 ? 1 : 2;',
    'nplurals=3; plural=n==1 ? 0 : (n==0 || (n%100 > 0 && n%100 < 20)) ? 1 : 2;',
    'nplurals=3; plural=n%10==1 && n%100!=11 ? 0 : n%10>=2 && (n%100<10 || n%100>=20) ? 1 : 2;',
    'nplurals=3; plural=n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2;',
    'nplurals=3; plural=(n==1) ? 0 : (n>=2 && n<=4) ? 1 : 2;',
    'nplurals=3; plural=n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2;',
    'nplurals=4; plural=n%100==1 ? 0 : n%100==2 ? 1 : n%100==3 || n%100==4 ? 2 : 3;',
    'nplurals=6; plural=n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5;',
    'nplurals=5; plural=n==1 ? 0 : n==2 ? 1 : n<7 ? 2 : n<11 ? 3 : 4;',
    'nplurals=4; plural=(n==1 || n==11) ? 0 : (n==2 || n==12) ? 1 : (n > 2 && n < 20) ? 2 : 3;',
    'nplurals=2; plural=(n%10!=1 || n%100==11);',
    'nplurals=3; plural=(n==0 ? 0 : n==1 ? 1 : 2);',
    "nplurals=2;\tplural=(n\t>\t1);",
    'nplurals=0; plural=0;', 'nplurals=00; plural=n;', 'nplurals=0.0; plural=n;', 'nplurals=x; plural=n;',
    'nplurals=; plural=n;', 'nplurals=2 plural=n;', 'nplurals=2; plural=n', 'plural=n; nplurals=2;',
    'nplurals=2; plural=;', 'nplurals=2; plural=n/2;', 'nplurals=2; plural=n/0;', 'nplurals=2; plural=n%0;',
    'nplurals=2; plural=100/n;', 'nplurals=2; plural=(n;', 'nplurals=2; plural=n);', 'nplurals=2; plural=((n;',
    'nplurals=2; plural=n=1;', 'nplurals=2; plural=!n;', 'nplurals=2; plural=n?1;', 'nplurals=2; plural=n:1;',
    'nplurals=2; plural=n++1;', 'nplurals=2; plural=1++;', 'nplurals=2; plural=007;', 'nplurals=2; plural=n==007;',
    'nplurals=2; plural=99999999999999999999*n;', 'nplurals=2; plural=n*9999999999999999999;',
    'nplurals=2; plural=n-200;', 'nplurals=2; plural=n&1;', 'nplurals=2; plural=n|1;', 'nplurals=2; plural=N;',
    "nplurals=2; plural=n\n>1;", 'nplurals=2; plural=n>1?n<5?1:2:0;', 'nplurals=2; plural=n?n?n:n:n;',
    'nplurals=2; plural=(n>1)+(n>5)*2;', 'nplurals=2; plural=n>1>0;', 'nplurals=2; plural=1==1==1;',
    'nplurals=2; plural=n&&0||1;', 'nplurals=2; plural=n%7%3;', 'nplurals=2; plural=n-n-n;', 'nplurals=2; plural=n/3*3==n;',
    'nplurals=2; plural=n/7;', 'nplurals=2; plural=7/n?1:0;', 'nplurals=2; plural=(n%10==1)?(0):1;',
  ]);
  for ($i = 0; $i < 250; $i++) {
    $formulas[] = 'nplurals=' . mt_rand(1, 6) . '; plural=' . rnd_plural_expr(0) . ';';
  }
  for ($i = 0; $i < 150; $i++) {
    $base = $formulas[mt_rand(0, 40)];
    $formulas[] = rnd_mutate($base, "n0123456789()?:=!<>&|%+-*/ ;\t", 3);
  }
  $plural_cases = [];
  foreach ($formulas as $f) {
    $plural_cases[] = [$f, plural_result($f)];
  }

  // PoHeader::setFromString() + __toString() (fixed date).
  $headers = [];
  $header_inputs = [
    "Project-Id-Version: Drupal 8\nPlural-Forms: nplurals=3; plural=n==1 ? 0 : 2;\n",
    "Plural-Forms:   nplurals=1; plural=0;  ",
    "Plural-Forms:\nContent-Type: text/plain",
    "plural-forms: nplurals=1; plural=0;",
    "Content-Type: text/plain; charset=UTF-8\nPlural-Forms: a: b: c\nPlural-Forms: nplurals=2; plural=(n!=1);",
    "no colon line\nPlural-Forms: nplurals=4; plural=n;",
    "",
    " Plural-Forms : 0 ",
  ];
  foreach ($header_inputs as $h) {
    foreach ([[NULL, NULL, []], ['French', 'Drupal', ['Someone <a@b.c>', 'Other']]] as [$lang, $project, $authors]) {
      $header = new \Drupal\Component\Gettext\PoHeader('fr');
      $header->setFromString($h);
      if ($lang !== NULL) {
        $header->setLanguageName($lang);
        $header->setProjectName($project);
      }
      (function () use ($authors) {
        $this->poDate = '2026-12-02 04:00+0000';
        $this->authors = $authors;
      })->call($header);
      $headers[] = [$h, $lang, $project, $authors, $header->getPluralForms(), (string) $header];
    }
  }

  // PoItem::__toString() and setFromArray().
  $items = [];
  foreach (\Drupal\Tests\Component\Gettext\PoItemTest::providerStrings() as $c) {
    [$source, $context, $translation] = $c;
    $item = new \Drupal\Component\Gettext\PoItem();
    $item->setSource($source);
    if (is_array($source)) {
      $item->setPlural(TRUE);
    }
    if (!empty($context)) {
      $item->setContext($context);
    }
    if (!empty($translation)) {
      $item->setTranslation($translation);
    }
    $items[] = [po_item($item), (string) $item];
  }
  $alphabet = [
    'a', 'b', 'Word', ' ', ' ', '  ', "\n", '\n', '\\', '"', "'", "\t", "\r", "\0", "\x01", "\x1b", "\x7f",
    'é', '中文', '%name', '@count', '<em>', '&amp;', 'supercalifragilisticexpialidocious', '-', '.', "\x03",
  ];
  $from_array = [];
  for ($i = 0; $i < 400; $i++) {
    $plural = mt_rand(0, 3) === 0;
    $values = [];
    if (mt_rand(0, 2) === 0) {
      $values['context'] = rnd_str($alphabet, 6);
    }
    if (mt_rand(0, 9)) {
      $values['source'] = $plural ? rnd_str($alphabet, 30) . "\x03" . rnd_str($alphabet, 30) : rnd_str($alphabet, 40);
    }
    if (mt_rand(0, 3)) {
      $n = $plural ? mt_rand(1, 4) : 1;
      $t = [];
      for ($k = 0; $k < $n; $k++) {
        $t[] = rnd_str($alphabet, 40);
      }
      $values['translation'] = implode("\x03", $t);
    }
    if (mt_rand(0, 3) === 0) {
      $values['comment'] = rnd_str($alphabet, 5);
    }
    $item = new \Drupal\Component\Gettext\PoItem();
    $item->setFromArray($values);
    try {
      $out = (string) $item;
    }
    catch (\Throwable $e) {
      $out = ['__error' => get_class($e)];
    }
    $from_array[] = [array_map('bstr', $values), po_item($item), is_string($out) ? bstr($out) : $out];
  }

  // PoStreamReader on core .po files and on mutated .po files; the
  // PoStreamWriter output for what was read.
  $files = [];
  foreach (array_merge(glob(CORE . '/modules/locale/tests/*.po'), glob(CORE . '/tests/fixtures/files/translations/*.po'), glob(CORE . '/modules/system/tests/fixtures/HtaccessTest/*.po')) as $f) {
    $files[substr($f, strlen(CORE) + 1)] = file_get_contents($f);
  }
  // A synthetic file with every construct.
  $files['synthetic'] = "\xEF\xBB\xBF# Header comment\nmsgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: x\\n\"\n\"Plural-Forms: nplurals=3; plural=(n==1?0:(n==2?1:2));\\n\"\n\n"
    . "#: file.php:1\n#, fuzzy\n# translator comment that is quite long and goes on and on and on and on and on and on and on and on and on\n#. extracted\nmsgctxt \"ctx\"\nmsgid \"one\"\nmsgstr \"uno\"\n\n"
    . "msgid \"apple\"\nmsgid_plural \"apples\"\nmsgstr[0] \"manzana\"\nmsgstr[2] \"manzanas2\"\nmsgstr[1] \"manzanas\"\n\n"
    . "msgid \"\"\n\"multi \"\n\"line\\n\"\nmsgstr \"\"\n\"multi\\tline \\\"q\\\" \\\\ \\101\\x41\\z\"\n\n"
    . "msgid 'single'\nmsgstr 'quoted \\n'\n"
    . "msgid \"cont\\\n\"\nmsgstr \"x\"\r\n\r\n"
    . "msgid \"no blank before\"\nmsgstr \"y\"\nmsgid \"next\"\nmsgstr \"z\"\n# trailing comment\n";
  $reader = [];
  foreach ($files as $name => $content) {
    $reader[] = [$name, bstr($content), po_read($content)];
  }
  $lines_alphabet = [
    'msgid "a"', 'msgid ""', 'msgstr "b"', 'msgstr ""', 'msgctxt "c"', 'msgid_plural "p"', 'msgstr[0] "x"', 'msgstr[1] "y"',
    'msgstr[a] "z"', 'msgstr[]', 'msgstr[0]"q"', '"cont"', "'single'", '# comment', '#: ref', '#', '', '  ', 'garbage',
    'msgid "unterminated', '"bad\\x4g\\777"', 'msgidx "y"', "msgstr\t\"tab\"", '"\\"', 'msgstr "trailing\\\\"',
  ];
  $base = $files['synthetic'];
  $base_lines = explode("\n", $base);
  for ($i = 0; $i < 300; $i++) {
    $lines = $base_lines;
    $n = mt_rand(1, 5);
    for ($k = 0; $k < $n; $k++) {
      $pos = mt_rand(0, count($lines));
      $new = $lines_alphabet[mt_rand(0, count($lines_alphabet) - 1)];
      match (mt_rand(0, 2)) {
        0 => array_splice($lines, $pos, 1, [$new]),
        1 => array_splice($lines, $pos, 0, [$new]),
        2 => array_splice($lines, $pos, 1),
      };
    }
    $content = implode("\n", $lines);
    $reader[] = ["mutation $i", bstr($content), po_read($content)];
  }
  for ($i = 0; $i < 100; $i++) {
    $content = '';
    $n = mt_rand(0, 25);
    for ($k = 0; $k < $n; $k++) {
      $content .= $lines_alphabet[mt_rand(0, count($lines_alphabet) - 1)] . "\n";
    }
    $reader[] = ["random $i", bstr($content), po_read($content)];
  }

  // PoStreamWriter: header + every item read from a file.
  $writer = [];
  foreach ($files as $name => $content) {
    $in = tempnam(sys_get_temp_dir(), 'po');
    $out = tempnam(sys_get_temp_dir(), 'po');
    file_put_contents($in, $content);
    $r = new \Drupal\Component\Gettext\PoStreamReader();
    $r->setURI($in);
    $r->open();
    $header = $r->getHeader() ?? new \Drupal\Component\Gettext\PoHeader();
    (fn() => $this->poDate = '2026-12-02 04:00+0000')->call($header);
    $header->setLanguageName('Testish');
    $header->setProjectName('Drupal');
    $w = new \Drupal\Component\Gettext\PoStreamWriter();
    $w->setURI($out);
    $w->setHeader($header);
    $w->open();
    $w->writeItems($r);
    $w->close();
    $r->close();
    $mem_reader = new \Drupal\Component\Gettext\PoStreamReader();
    $mem_reader->setURI($in);
    $mem_reader->open();
    $mem = new \Drupal\Component\Gettext\PoMemoryWriter();
    $mem->writeItems($mem_reader);
    $data = [];
    foreach ($mem->getData() as $ctx => $strings) {
      $data[] = [bstr((string) $ctx), array_map(fn($p) => [bstr((string) $p[0]), bstr((string) $p[1])], pairs($strings))];
    }
    $writer[] = [$name, bstr(file_get_contents($out)), $data];
    unlink($in);
    unlink($out);
  }

  write_fixture($dir, 'gettext', [
    'parsePluralForms' => $plural_cases,
    'header' => $headers,
    'item' => $items,
    'setFromArray' => $from_array,
    'reader' => $reader,
    'writer' => $writer,
  ]);
}

/* --------------------------------------------------------------- Datetime */

const DT_ZONES = [
  'UTC', 'America/Chicago', 'America/New_York', 'Europe/Berlin', 'Europe/London', 'Australia/Canberra',
  'Asia/Kolkata', 'Asia/Kathmandu', 'America/Sao_Paulo', 'Pacific/Chatham', 'America/St_Johns',
  'Asia/Tokyo', 'Etc/GMT+5', 'Pacific/Apia', 'Australia/Lord_Howe', 'Africa/Cairo', 'Europe/Dublin',
];

// Every format character Drupal core uses, plus the rest of date().
const DT_ALL = 'd|D|j|l|N|S|w|z|W|F|m|M|n|t|L|o|Y|y|a|A|B|g|G|h|H|i|s|u|v|e|I|O|P|p|T|Z|U|\\x\\\\|c|r';

/**
 * A DateTimePlus as [errors, format('c e T'), or exception].
 */
function dt_out(callable $make, string $format = 'c e T'): array {
  try {
    $d = $make();
    return ['errors' => $d->getErrors(), 'out' => $d->hasErrors() ? NULL : $d->format($format)];
  }
  catch (\Throwable $e) {
    return ['exception' => get_class($e)];
  }
}

function gen_datetime(string $dir): void {
  if (!trait_exists('Drupal\TestTools\PhpUnitCompatibility\ForwardCompatibilityTrait')) {
    eval('namespace Drupal\TestTools\PhpUnitCompatibility; trait ForwardCompatibilityTrait {}');
  }
  require_once CORE . '/tests/Drupal/Tests/Component/Datetime/DateTimePlusTest.php';
  $test = '\Drupal\Tests\Component\Datetime\DateTimePlusTest';
  $plus = '\Drupal\Component\Datetime\DateTimePlus';
  date_default_timezone_set('UTC');

  // format(): timestamps x time zones x all format characters.
  $timestamps = [0, -1, 1, 86399, 951782400, 1234567890, 2147483647, 2147483648, -2147483648, 1700000000,
    // DST changes (US, EU, AU) and leap days.
    1236495599, 1236495600, 1257055199, 1257055200, 1269737999, 1269738000, 1288486799, 1288486800,
    1301760000, 1317484800, 951825600, 1078012800, 4107542400, -2208988800, -5000000000, 253402300799,
    // Samoa skipped 2011-12-30.
    1325239199, 1325239200, 1325325600,
  ];
  for ($i = 0; $i < 120; $i++) {
    $timestamps[] = mt_rand(-2208988800, 4102444800);
  }
  $format = [];
  foreach ($timestamps as $ts) {
    foreach (DT_ZONES as $tz) {
      $d = $plus::createFromTimestamp($ts, $tz);
      $format[] = [$ts, $tz, DT_ALL, $d->format(DT_ALL)];
    }
  }
  // Drupal core date formats, escapes, and settings['timezone'].
  $core_formats = ['D, m/d/Y - H:i', 'l, F j, Y - H:i', 'm/d/Y - H:i', 'D, j M Y - H:i', 'H:i:s', 'Y',
    'Y-m-d\TH:i:sO', 'j M Y - H:i', 'jS F Y', 'l, j F Y - H:i', 'Y-\WW', 'Y-m', 'Y-m-d', 'm-d',
    \Drupal\Component\Datetime\DateTimePlus::FORMAT, \Drupal\Component\Datetime\DateTimePlus::RFC7231,
    '\\\\Y \\Y \\', 'Q q k K', '', 'U.u', 'D, d M y', 'g:i a', 'h:i A'];
  $settings_tz = [];
  for ($i = 0; $i < 200; $i++) {
    $ts = $timestamps[mt_rand(0, count($timestamps) - 1)];
    $tz = DT_ZONES[mt_rand(0, count(DT_ZONES) - 1)];
    $f = $core_formats[mt_rand(0, count($core_formats) - 1)];
    $to = DT_ZONES[mt_rand(0, count(DT_ZONES) - 1)];
    $d = $plus::createFromTimestamp($ts, $tz);
    $settings_tz[] = [$ts, $tz, $f, $to, $d->format($f, ['timezone' => $to]), $d->render()];
  }

  // Constructor with a time string.
  $construct = [];
  foreach ($test::providerTestDates() as $c) {
    $construct[] = [$c[0], $c[1], dt_out(fn() => new $plus($c[0], $c[1]))];
  }
  foreach ($test::providerTestInvalidConstructor() as $c) {
    $construct[] = [$c[0], 'UTC', dt_out(fn() => new $plus($c[0], 'UTC'))];
  }
  $strings = ['2009-03-08 02:30', '2009-03-08 01:59:59', '2009-11-01 01:30', '2009-11-01 00:59', '2010-02-30',
    '2010-02-29 10:00', '2012-02-29', '2017-13-01', '2017-03-07 24:00', '2017-03-07 23:59:59',
    '2017-03-07T10:00:00', '2017-03-07T10:00', '1970-01-01 00:00:00', '0001-01-01 00:00:00', '9999-12-31 23:59:59',
    '@1234567890', '@-1000', '@0', '2011-12-30 12:00', '2011-12-29 23:59'];
  foreach ($strings as $s) {
    foreach (['UTC', 'America/Chicago', 'Pacific/Apia', 'Europe/London', 'Australia/Lord_Howe'] as $tz) {
      $construct[] = [$s, $tz, dt_out(fn() => new $plus($s, $tz))];
    }
  }
  for ($i = 0; $i < 150; $i++) {
    $ts = mt_rand(-2208988800, 4102444800);
    $tz = DT_ZONES[mt_rand(0, count(DT_ZONES) - 1)];
    $f = ['Y-m-d H:i:s', 'Y-m-d', 'Y-m-d\TH:i:s', 'Y-m-d H:i', 'Y-m-d\TH:i'][mt_rand(0, 4)];
    $s = (new \DateTime('@' . $ts))->setTimezone(new \DateTimeZone($tz))->format($f);
    $construct[] = [$s, $tz, dt_out(fn() => new $plus($s, $tz))];
  }

  // createFromArray(), arrayToISO(), checkArray().
  $arrays = [];
  foreach ($test::providerTestDateArrays() as $c) {
    $arrays[] = [pairs($c[0]), $c[1], dt_out(fn() => $plus::createFromArray($c[0], $c[1]))];
  }
  foreach ($test::providerTestInvalidDateArrays() as $c) {
    $arrays[] = [pairs($c[0]), $c[1], dt_out(fn() => $plus::createFromArray($c[0], $c[1]))];
  }
  $values = [0, 1, 2, 12, 13, 28, 29, 30, 31, 32, 59, 60, 23, 24, 2000, 2010, 1900, 2100, -1, '1', '01', '1.5', 'a', '', '24', '009'];
  for ($i = 0; $i < 300; $i++) {
    $a = [];
    foreach (['year', 'month', 'day', 'hour', 'minute', 'second'] as $k) {
      $r = mt_rand(0, 9);
      if ($r < 7) {
        $a[$k] = match ($k) {
          'year' => mt_rand(1, 3000),
          'month' => mt_rand(1, 12),
          'day' => mt_rand(1, 28),
          'hour' => mt_rand(0, 23),
          default => mt_rand(0, 59),
        };
      }
      elseif ($r < 9) {
        $a[$k] = $values[mt_rand(0, count($values) - 1)];
      }
    }
    if (!isset($a['year'])) {
      $a['year'] = 2020;
    }
    $tz = DT_ZONES[mt_rand(0, count(DT_ZONES) - 1)];
    $arrays[] = [pairs($a), $tz, dt_out(fn() => $plus::createFromArray($a, $tz))];
  }
  $iso = [];
  foreach ($arrays as $c) {
    $a = [];
    foreach ($c[0] as [$k, $v]) {
      $a[$k] = $v;
    }
    if (isset($a['year'])) {
      // Without force: '' for missing parts.
      $iso[] = [pairs($a), FALSE, $plus::arrayToISO($a, FALSE)];
    }
  }
  $check = [];
  $check_fn = (new \ReflectionMethod($plus, 'checkArray'));
  foreach ($test::providerTestCheckArray() as $c) {
    $check[] = [pairs($c[0]), $check_fn->invoke(NULL, $c[0])];
  }
  $pad = [];
  foreach ([0, 1, 9, 10, 99, 100, -1, -10, 12345, '7', '07', 'x'] as $v) {
    foreach ([2, 4] as $size) {
      $pad[] = [$v, $size, $plus::datePad($v, $size)];
    }
  }

  // createFromFormat() with formats that need no current time ('!'/'|' or
  // every field), valid and invalid input, with and without validation.
  $cff = [];
  foreach ($test::providerTestInvalidDates() as $c) {
    $cff[] = [$c[2], $c[0], 'UTC', TRUE, dt_out(fn() => $plus::createFromFormat($c[2], $c[0], $c[1]))];
  }
  $cff_formats = ['Y-m-d H:i:s', 'Y-m-d\TH:i:s', '!Y-m-d', 'Y-m-d|', 'd/m/Y H:i|', 'j.n.Y G:i|', 'U',
    'Y-m-d\TH:i:sP', 'Y-m-d\TH:i:sO', 'D, d M Y H:i:s O', 'M j, Y g:i a|', 'F j, Y, g:i A|', 'Y-m-d H:i:s e', '!H:i', '!Y'];
  for ($i = 0; $i < 400; $i++) {
    $ts = mt_rand(-2208988800, 4102444800);
    $tz = DT_ZONES[mt_rand(0, count(DT_ZONES) - 1)];
    $f = $cff_formats[mt_rand(0, count($cff_formats) - 1)];
    $s = (new \DateTime('@' . $ts))->setTimezone(new \DateTimeZone($tz))->format(str_replace(['!', '|'], '', $f));
    if (mt_rand(0, 2) === 0) {
      $s = rnd_mutate($s, "0123456789 -:/TZ+aA", 2);
    }
    $validate = (bool) mt_rand(0, 1);
    $cff[] = [$f, $s, $tz, $validate, dt_out(fn() => $plus::createFromFormat($f, $s, $tz, ['validate_format' => $validate]))];
  }

  write_fixture($dir, 'datetime', [
    'format' => $format,
    'formatTimezone' => $settings_tz,
    'construct' => $construct,
    'createFromArray' => $arrays,
    'arrayToISO' => $iso,
    'checkArray' => $check,
    'datePad' => $pad,
    'createFromFormat' => $cff,
  ]);
}

/* ------------------------------------------------------------------- Diff */

function diff_ops(array $edits): array {
  return array_map(fn($e) => [$e->type, $e->orig, $e->closing], $edits);
}

function diff_case(array $from, array $to): array {
  $diff = new \Drupal\Component\Diff\Diff($from, $to);
  $formatted = [];
  foreach ([[0, 0, TRUE], [2, 2, TRUE], [3, 1, TRUE], [5, 0, FALSE], [1, 4, TRUE]] as [$lead, $trail, $header]) {
    $f = new \Drupal\Component\Diff\DiffFormatter();
    $f->leading_context_lines = $lead;
    $f->trailing_context_lines = $trail;
    $f->show_header = $header;
    $formatted[] = [$lead, $trail, $header, $f->format($diff)];
  }
  // Word level diff of each change, as Drupal\Core\Diff\DiffFormatter does.
  $words = [];
  foreach ($diff->getEdits() as $edit) {
    if ($edit->type === 'change') {
      $w = new \Drupal\Component\Diff\WordLevelDiff($edit->orig, $edit->closing);
      $words[] = [$edit->orig, $edit->closing, diff_ops($w->getEdits()), $w->orig(), $w->closing()];
    }
  }
  return ['from' => $from, 'to' => $to, 'ops' => diff_ops($diff->getEdits()), 'formatted' => $formatted, 'words' => $words];
}

function gen_diff(string $dir): void {
  $tests = CORE . '/tests/Drupal/Tests/Component/Diff';
  require_once "$tests/DiffFormatterTest.php";
  require_once "$tests/DiffOpOutputBuilderTest.php";
  $cases = [];
  foreach (\Drupal\Tests\Component\Diff\DiffFormatterTest::provideTestDiff() as $c) {
    $cases[] = diff_case($c[1], $c[2]);
  }
  foreach (\Drupal\Tests\Component\Diff\DiffOpOutputBuilderTest::provideTestDiff() as $c) {
    $cases[] = diff_case($c[1], $c[2]);
  }
  $cases[] = diff_case(
    explode("\n", file_get_contents("$tests/Engine/fixtures/file1.txt")),
    explode("\n", file_get_contents("$tests/Engine/fixtures/file2.txt")),
  );
  // Config files: install config vs. the same name in another profile or
  // module, as config sync compares them.
  $files = glob(CORE . '/profiles/*/config/install/*.yml');
  $by_name = [];
  foreach ($files as $f) {
    $by_name[basename($f)][] = $f;
  }
  foreach ($by_name as $name => $list) {
    if (count($list) > 1) {
      $cases[] = diff_case(explode("\n", file_get_contents($list[0])), explode("\n", file_get_contents($list[1])));
    }
    if (count($cases) > 60) {
      break;
    }
  }
  // Random line lists with many repeats (LCS tie-breaking) and edits of
  // real config files.
  $alphabet = ['a', 'b', 'c', 'd', '', ' x', "e\r", 'foo: bar', '  - item', 'é'];
  for ($i = 0; $i < 250; $i++) {
    $from = [];
    $n = mt_rand(0, 15);
    for ($k = 0; $k < $n; $k++) {
      $from[] = $alphabet[mt_rand(0, count($alphabet) - 1)];
    }
    $to = $from;
    $m = mt_rand(0, 6);
    for ($k = 0; $k < $m; $k++) {
      $pos = mt_rand(0, count($to));
      $line = $alphabet[mt_rand(0, count($alphabet) - 1)];
      match (mt_rand(0, 2)) {
        0 => array_splice($to, $pos, 1, [$line]),
        1 => array_splice($to, $pos, 0, [$line]),
        2 => array_splice($to, $pos, 1),
      };
    }
    $cases[] = diff_case($from, $to);
  }
  $yml = array_slice($files, 0, 40);
  foreach ($yml as $f) {
    $from = explode("\n", file_get_contents($f));
    $to = $from;
    for ($k = mt_rand(1, 5); $k > 0; $k--) {
      $pos = mt_rand(0, count($to));
      $line = '  changed_' . mt_rand(0, 9) . ': value ' . mt_rand(0, 9);
      match (mt_rand(0, 2)) {
        0 => array_splice($to, $pos, 1, [$line]),
        1 => array_splice($to, $pos, 0, [$line]),
        2 => array_splice($to, $pos, 1),
      };
    }
    $cases[] = diff_case($from, $to);
  }
  // Large inputs: more than 853 differing lines selects sebastian/diff's
  // memory efficient LCS.
  $from = [];
  $to = [];
  for ($k = 0; $k < 1000; $k++) {
    $from[] = 'line ' . mt_rand(0, 40);
    $to[] = 'line ' . mt_rand(0, 40);
  }
  $cases[] = diff_case($from, $to);
  write_fixture($dir, 'diff', ['diff' => $cases]);
}

/* ------------------------------------------------------------------- Main */

foreach ($parts as $part) {
  // One seed per part: regenerating one part gives the same input.
  mt_srand(20261202);
  $fn = "gen_$part";
  $fn($out_dir);
}
