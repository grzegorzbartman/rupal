<?php

/**
 * @file
 * Golden fixture generator for rupal-component (Drupal\Component\Utility).
 *
 * Runs in the DDEV reference site (PHP 8.5, Drupal 12.0.0-rc1). See
 * generate.sh next to this file. Usage inside the container:
 *   php rupal-spikes/component-utility/generate.php <out_dir>
 *
 * Inputs: the data providers of Drupal's own unit tests (HtmlTest, XssTest,
 * UnicodeTest, UrlHelperTest), hand-picked edge cases and random strings with
 * a fixed seed. Outputs are computed by the real Drupal classes, never copied
 * from the providers' expected values.
 *
 * Value encoding in the JSON (function enc()):
 * - null, bool, int, float, UTF-8 string: JSON scalar.
 * - string that is not valid UTF-8: {"__bytes": "<hex>"}.
 * - array: {"__a": [[key, value], ...]} (key is a JSON int or string), so
 *   that key types and order are exact.
 */

declare(strict_types=1);

// NestedArray::unsetValue() with empty parents passes NULL to
// array_key_exists(): deprecated in PHP 8.5, same result.
error_reporting(E_ALL & ~E_DEPRECATED);

$out_dir = realpath($argv[1] ?? '');
if ($out_dir === FALSE || !is_dir($out_dir)) {
  fwrite(STDERR, "Usage: generate.php <existing out dir>\n");
  exit(1);
}

require '/var/www/html/vendor/autoload.php';

// The ref site has no PHPUnit: stub the base class so that the test classes
// (and their static data providers) can be loaded.
if (!class_exists('PHPUnit\Framework\TestCase')) {
  eval('namespace PHPUnit\Framework; abstract class TestCase {}');
}
$tests = '/var/www/html/web/core/tests/Drupal/Tests/Component/Utility';
foreach (['HtmlTest', 'XssTest', 'UnicodeTest', 'UrlHelperTest'] as $t) {
  require_once "$tests/$t.php";
}

use Drupal\Component\Utility\Crypt;
use Drupal\Component\Utility\Html;
use Drupal\Component\Utility\NestedArray;
use Drupal\Component\Utility\Unicode;
use Drupal\Component\Utility\UrlHelper;
use Drupal\Component\Utility\Xss;
use Drupal\Tests\Component\Utility\HtmlTest;
use Drupal\Tests\Component\Utility\UnicodeTest;
use Drupal\Tests\Component\Utility\UrlHelperTest;
use Drupal\Tests\Component\Utility\XssTest;

function enc($v) {
  if (is_array($v)) {
    $out = [];
    foreach ($v as $k => $x) {
      $out[] = [$k, enc($x)];
    }
    return ['__a' => $out];
  }
  if (is_string($v) && !mb_check_encoding($v, 'UTF-8')) {
    return ['__bytes' => bin2hex($v)];
  }
  if (is_object($v)) {
    return enc((string) $v);
  }
  return $v;
}

/**
 * Calls $fn and returns the encoded result, or {"__error": class}.
 */
function run(callable $fn) {
  try {
    return enc($fn());
  }
  catch (\Throwable $e) {
    return ['__error' => get_class($e)];
  }
}

mt_srand(20261202);

function rnd_str(array $alphabet, int $max_tokens): string {
  $n = mt_rand(0, $max_tokens);
  $s = '';
  for ($i = 0; $i < $n; $i++) {
    $s .= $alphabet[mt_rand(0, count($alphabet) - 1)];
  }
  return $s;
}

function write_fixture(string $dir, string $name, array $data): void {
  // One case per line: small diffs, readable.
  $flags = JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR;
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

$general_alphabet = [
  'a', 'B', 'z', 'Q', ' ', '_', '-', '[', ']', '/', '.', '0', '9', ':', ',', ';',
  'é', 'Ü', 'ß', '€', '😀', "\t", "\n", "\r", '<', '>', '&', '"', "'", '&amp;',
  '&lt;', '&#39;', '&#x41;', '&euro;', '&apos;', '&#0;', '&#128;', '&#xD800;',
  '&nbsp;', '&copy', '&#x110000;', '--', '__', '#', '¡', 'İ', 'Σ', 'ς', 'ǅ', 'ﬁ',
  "\u{00A0}", "\u{200B}", "\u{FEFF}", '&#9;', '&#x;', '&#;', '&;', '&ZZ;', '&AElig;',
  '&#65;', '&#X6a;', '&#00065;', '&#xFFFE;', '&#1114111;', '&#99999999999999999999;',
  "\u{0130}", "\u{1E9E}", 'ǈ', '¢', '٣', '中文', 'ﾟ', '⁄', "\x7f", "\x01", '{', '}',
  '*', '+', '%', '=', '?', '!', '@', '$', '^', '`', '|', '~', '\\',
];

// ---------------------------------------------------------------------------
// Html.
// ---------------------------------------------------------------------------
$html = [
  'escape' => [],
  'decode_entities' => [],
  'get_class' => [],
  'clean_css_identifier' => [],
  'get_id' => [],
  'get_unique_id' => [],
  'entity_table' => [],
];

$escape_inputs = array_map(fn($c) => $c[1], HtmlTest::providerEscape());
$decode_inputs = array_map(fn($c) => $c[0], HtmlTest::providerDecodeEntities());
$decode_inputs[] = '<em>répét&eacute;</em>';
$decode_inputs[] = '&lt;em&gt;répét&amp;eacute;&lt;/em&gt;';
foreach ([
  '', '&', '&a', '&a;', '&lt', '&lt;', '&LT;', '&apos;', '&#39;', '&#039;', '&#x27;',
  '&#X27;', '&#x;', '&#;', '&#0;', '&#1;', '&#9;', '&#10;', '&#13;', '&#31;', '&#127;',
  '&#128;', '&#159;', '&#160;', '&#xD7FF;', '&#xD800;', '&#xDFFF;', '&#xE000;',
  '&#xFDD0;', '&#xFDEF;', '&#xFDF0;', '&#xFFFE;', '&#xFFFF;', '&#x1FFFE;', '&#x10FFFD;',
  '&#x10FFFF;', '&#x110000;', '&#4294967296;', '&#99999999999999999999;', '&#65',
  '&#65;&#66;', '&&lt;', '&amp;amp;', '&nbsp;&ensp;&thetasym;&hearts;&loz;', '&Aring;&aring;',
  '&notin;&not;', '&amp ;', '& amp;', '&am;', '&ampx;', '&#x00041;', '&#000065;',
  "&#65\n;", '&#-65;', '&#+65;', '&# 65;', '&#x 41;', '&lt;&gt;&quot;&#039;&amp;',
  '&yuml;&Yuml;&OElig;&fnof;&circ;&tilde;&zwnj;&lrm;&euro;&trade;&image;&weierp;',
  '&Alpha;&alpha;&sigmaf;&piv;&upsih;&bull;&hellip;&prime;&oline;&frasl;',
] as $s) {
  $decode_inputs[] = $s;
}
$escape_inputs = array_merge($escape_inputs, [
  '', '<>&"\'', '&amp;', "a\0b", "\x80", "\xC3", "\xC3\x28", "\xE2\x82", "\xF0\x9F\x98",
  "\xED\xA0\x80", "\xF4\x90\x80\x80", "\xC0\xAF", "\xFF\xFE", "ok\xE2\x82\xACok",
]);
for ($i = 0; $i < 200; $i++) {
  $s = rnd_str($general_alphabet, 12);
  $escape_inputs[] = $s;
  $decode_inputs[] = $s;
}
foreach ($escape_inputs as $s) {
  $html['escape'][] = ['in' => enc($s), 'out' => run(fn() => Html::escape($s))];
}
foreach ($decode_inputs as $s) {
  $html['decode_entities'][] = ['in' => enc($s), 'out' => run(fn() => Html::decodeEntities($s))];
}

// The entity table that html_entity_decode() uses (HTML 4.01).
foreach (get_html_translation_table(HTML_ENTITIES, ENT_QUOTES | ENT_HTML401, 'UTF-8') as $char => $entity) {
  $html['entity_table'][] = [$entity, $char];
}

$css_cases = [];
foreach (HtmlTest::providerTestCleanCssIdentifier() as $c) {
  $css_cases[] = [$c[1], $c[2] ?? NULL];
}
foreach ([
  '', '0', '00', '-', '--', '-0', '-a', '---a', '_', '__', '___', 'a__b', 'a##b', 'a__b##c',
  'a b_c/d[e]f', 'UPPER Case', '¡', ' ', "\u{00A0}x", "\u{FFFF}", "\u{10000}x", '😀x',
  "x\u{FFFF}y\u{10000}z", '9lives', '-9', '--x', 'a.b:c', 'é-ü', '#', '##', 'a###b',
] as $s) {
  $css_cases[] = [$s, NULL];
}
$css_cases[] = ['a__b', ['_' => '+']];
$css_cases[] = ['a__b', ['__' => '-', '_' => '.']];
$css_cases[] = ['a b c', [' ' => '__']];
$css_cases[] = ['a-b-c', ['-' => '_', '_' => '-']];
$css_cases[] = ['abc', ['a' => 'b', 'b' => 'c']];
$css_cases[] = ['x##y__z', []];
for ($i = 0; $i < 100; $i++) {
  $css_cases[] = [rnd_str($general_alphabet, 10), NULL];
}
foreach ($css_cases as [$s, $filter]) {
  $html['clean_css_identifier'][] = [
    'in' => enc($s),
    'filter' => $filter === NULL ? NULL : enc($filter),
    'out' => run(fn() => $filter === NULL ? Html::cleanCssIdentifier($s) : Html::cleanCssIdentifier($s, $filter)),
  ];
}

$id_inputs = array_map(fn($c) => $c[1], HtmlTest::providerTestHtmlGetId());
$id_inputs = array_merge($id_inputs, [
  '', 'ID NAME_[1]', 'a--b', '--', 'a---', 'Ünïcödé', 'İstanbul', 'ΣΑΣ', 'a.b:c', 'x__y',
  "a\tb", '-a-', '0', 'test-unique-id1--',
]);
for ($i = 0; $i < 100; $i++) {
  $id_inputs[] = rnd_str($general_alphabet, 10);
}
foreach ($id_inputs as $s) {
  $html['get_id'][] = ['in' => enc($s), 'out' => run(fn() => Html::getId($s))];
  $html['get_class'][] = ['in' => enc($s), 'out' => run(fn() => Html::getClass($s))];
}

// getUniqueId is stateful: record sequences. 'reset' calls resetSeenIds()
// before the call.
Html::resetSeenIds();
$seq = [];
foreach (HtmlTest::providerTestHtmlGetUniqueId() as $c) {
  $seq[] = ['in' => $c[1], 'reset' => $c[2] ?? FALSE];
}
foreach (['a', 'a', 'A', 'a--2', 'a', 'b', 'a--2', 'a--2', 'x y', 'x-y', 'x_y'] as $s) {
  $seq[] = ['in' => $s, 'reset' => FALSE];
}
$seq[] = ['in' => 'a', 'reset' => TRUE];
$seq[] = ['in' => 'a', 'reset' => FALSE];
foreach ($seq as $step) {
  if ($step['reset']) {
    Html::resetSeenIds();
  }
  $html['get_unique_id'][] = $step + ['out' => Html::getUniqueId($step['in'])];
}
write_fixture($out_dir, 'html', $html);

// ---------------------------------------------------------------------------
// Xss.
// ---------------------------------------------------------------------------
$xss_protocols = ['http', 'https', 'ftp', 'news', 'nntp', 'telnet', 'mailto', 'irc', 'ssh', 'sftp', 'webcal', 'rtsp'];
UrlHelper::setAllowedProtocols($xss_protocols);
$xss = ['protocols' => $xss_protocols, 'filter' => [], 'filter_admin' => []];
$xss_cases = [];
foreach (XssTest::providerTestFilterXssNormalized() as $c) {
  $xss_cases[] = [$c[0], $c[3] ?? NULL];
}
foreach (XssTest::providerTestFilterXssNotNormalized() as $c) {
  $xss_cases[] = [$c[0], $c[3] ?? NULL];
}
foreach (XssTest::providerTestInvalidMultiByte() as $c) {
  $xss_cases[] = [$c[0], NULL];
}
foreach (XssTest::providerTestAttributes() as $c) {
  $xss_cases[] = [$c[0], $c[4] ?? NULL];
}
$xss_cases[] = ['<span data-caption="foo &lt;em&gt;bar&lt;/em&gt;"></span>', ['span']];
$xss_cases[] = ['<style /><iframe /><frame /><frameset /><meta /><link /><embed /><applet /><param /><layer />', NULL];
foreach ([
  '', '<', '>', '<>', '< a>', '<a', '<a href="x"', '<a href=x>', "<a\nhref='x'>", '<!-- c -->', '<!-- c',
  '<!x <!--y-->', '<a b c=d e="f" g=\'h\' i>', '<a title="javascript:x" href="javascript:x">',
  '<a href="&#106;avascript:x">', '<a href="java&#x09;script:x">', '<a href=" javascript:x">',
  '<img src="x" onerror="y">', '<p style="x">', '<a hx-get="x" data-hx-on="y" -x="z">', '<em/>',
  '<em />', '<em / >', '<br/>', '<a href="x"/>', '<a\0 href="x">', '&{alert(1)};', '& {x}', '&{x',
  '&#x0041;', '&#X41;', '&#x041;', '&#65;', '&amp;', '&lt;', '&foo;', '&1;', '&#;', '&#x;',
  '<a href="http://x?a=1&b=2">', '<A HREF="X">', '</a>', '</ a>', '< / a >', '</a foo>',
  '<a "x">', '<a x=">">', "<a x='>'>", '<a =x>', '<a x=>', '<a x =y>', '<a x= y z>', '<a x="y"z>',
  "<a x=\"y\"\tz>", '<a ' . str_repeat('q', 97) . '="x">', '<a ' . str_repeat('q', 96) . '="x">',
  '<a data-x="javascript:y" class="javascript:z" alt="mailto:q">', '<a href="mailto:x@y">',
  '<a href="vbscript:x">', '<a href="ht:tp:x">', '<a href="/x:y">', '<a href="?x:y">', '<a href="#x:y">',
  '<a href="javascript:javascript:x">', '<a srcdoc="x" onclick="y" style="z" title="t">',
  "<em>\xC3\xA9</em>", "a\xC3b", '<embed>', '<a\xC2\xA0href="x">', "<a\u{00A0}href=\"x\">",
  '<a href="x" href="y">', '<a href = "x" >', '<a href="x"     >', '<a / >', '<<a>>', '<a<b>',
  '<cite>x</cite><blockquote>y</blockquote>', '<dl><dt>a</dt><dd>b</dd></dl>', '<ul><li>x</li></ul>',
  '<code><script>x</script></code>', '<a href="data:text/html,x">', '<a href="HTTP://x">',
] as $s) {
  $xss_cases[] = [$s, NULL];
}
$xss_alphabet = [
  '<a href="', '">', '</a>', '<script>', '</script>', '<img src=x onerror=alert(1)>', 'javascript:',
  'java&#x09;script:', '<', '>', '&', '&#', '{', '}', ';', '=', '"', "'", ' ', "\n", 'x', '<!--', '-->',
  '<em', '/>', 'style=', '<p class="c">', 'data-x=', '<br/>', '&amp;', '%', 'alert(1)', '<!', '<?',
  "<a\nhref=", '<IMG SRC=', 'vbscript:', '&#106;', ':', 'é', '😀', '</', 'strong', '<strong>',
  'title=', 'href=', '/', "\t", 'onclick=', '&lt;', '&#x3C;', 'mailto:', 'http://', '#', '?',
];
for ($i = 0; $i < 300; $i++) {
  $xss_cases[] = [rnd_str($xss_alphabet, 14), NULL];
}
foreach ($xss_cases as [$s, $tags]) {
  $xss['filter'][] = [
    'in' => enc($s),
    'tags' => $tags,
    'out' => run(fn() => Xss::filter($s, $tags)),
  ];
}
foreach ($xss_cases as [$s, $tags]) {
  if ($tags !== NULL) {
    continue;
  }
  $xss['filter_admin'][] = ['in' => enc($s), 'out' => run(fn() => Xss::filterAdmin($s))];
}
foreach (XssTest::providerTestFilterXssAdminNotNormalized() as $c) {
  $xss['filter_admin'][] = ['in' => enc($c[0]), 'out' => run(fn() => Xss::filterAdmin($c[0]))];
}
// The default protocols (http, https) for a smaller set.
UrlHelper::setAllowedProtocols(['http', 'https']);
$xss['filter_default_protocols'] = [];
foreach (array_slice($xss_cases, 0, 150) as [$s, $tags]) {
  $xss['filter_default_protocols'][] = [
    'in' => enc($s),
    'tags' => $tags,
    'out' => run(fn() => Xss::filter($s, $tags)),
  ];
}
write_fixture($out_dir, 'xss', $xss);

// ---------------------------------------------------------------------------
// Unicode.
// ---------------------------------------------------------------------------
$unicode = [
  'ucfirst' => [], 'lcfirst' => [], 'ucwords' => [], 'truncate' => [],
  'truncate_bytes' => [], 'validate_utf8' => [], 'strcasecmp' => [],
  'encoding_from_bom' => [], 'convert_to_utf8' => [],
];
$uni_alphabet = [
  'a', 'b', 'Z', ' ', '  ', '.', '..', ',', '-', '_', "\n", "\t", 'é', 'É', 'ß', 'ẞ', 'İ', 'ı',
  'Σ', 'σ', 'ς', 'ǅ', 'ǆ', 'Ǆ', 'ﬁ', 'ŉ', 'ΐ', '中', '文', '😀', '٣', '¿', '¡', '(', ')', '"',
  "'", '’', '–', '—', '…', "\u{00A0}", "\u{2003}", "\u{200B}", "\u{3000}", 'ﾟ', 'Ⅻ', 'ⓐ',
  'Ꭰ', 'ꭰ', 'ǰ', 'Å', 'Å', 'ä', "a\u{0308}", 'word', 'Word', 'WORD', 'x1', '1x', '@', '/',
];
$texts = [];
foreach (UnicodeTest::providerUcfirst() as $c) {
  $texts[] = $c[0];
}
foreach (UnicodeTest::providerLcfirst() as $c) {
  $texts[] = $c[0];
}
foreach (UnicodeTest::providerUcwords() as $c) {
  $texts[] = $c[0];
}
for ($i = 0; $i < 200; $i++) {
  $texts[] = rnd_str($uni_alphabet, 10);
}
foreach ($texts as $s) {
  $unicode['ucfirst'][] = ['in' => $s, 'out' => run(fn() => Unicode::ucfirst($s))];
  $unicode['lcfirst'][] = ['in' => $s, 'out' => run(fn() => Unicode::lcfirst($s))];
  $unicode['ucwords'][] = ['in' => $s, 'out' => run(fn() => Unicode::ucwords($s))];
}
$trunc = [];
foreach (UnicodeTest::providerTruncate() as $c) {
  $trunc[] = [$c[0], $c[1], $c[3] ?? FALSE, $c[4] ?? FALSE, 1];
}
for ($i = 0; $i < 400; $i++) {
  $s = rnd_str($uni_alphabet, 14);
  $trunc[] = [$s, mt_rand(-1, 20), (bool) mt_rand(0, 1), (bool) mt_rand(0, 1), mt_rand(-1, 6)];
}
foreach ($trunc as [$s, $max, $ws, $el, $min]) {
  $unicode['truncate'][] = [
    'in' => $s, 'max_length' => $max, 'wordsafe' => $ws, 'add_ellipsis' => $el,
    'min_wordsafe_length' => $min,
    'out' => run(fn() => Unicode::truncate($s, $max, $ws, $el, $min)),
  ];
}
$tb = [];
foreach (UnicodeTest::providerTestTruncateBytes() as $c) {
  $tb[] = [$c[0], $c[1]];
}
for ($i = 0; $i < 100; $i++) {
  $tb[] = [rnd_str($uni_alphabet, 8), mt_rand(0, 20)];
}
foreach ($tb as [$s, $len]) {
  $unicode['truncate_bytes'][] = ['in' => enc($s), 'len' => $len, 'out' => run(fn() => Unicode::truncateBytes($s, $len))];
}
$v = [];
foreach (UnicodeTest::providerTestValidateUtf8() as $c) {
  $v[] = $c[0];
}
foreach ([
  '', 'a', "\x00", "\x7f", "\x80", "\xC2\x80", "\xC0\x80", "\xC1\xBF", "\xE0\x80\x80", "\xE0\xA0\x80",
  "\xED\x9F\xBF", "\xED\xA0\x80", "\xEF\xBF\xBF", "\xF0\x80\x80\x80", "\xF0\x90\x80\x80",
  "\xF4\x8F\xBF\xBF", "\xF4\x90\x80\x80", "\xF5\x80\x80\x80", "\xF8\x88\x80\x80\x80", "\xFE", "\xFF",
  "a\xC3", "\xC3a", "😀\xF0\x9F\x98",
] as $s) {
  $v[] = $s;
}
for ($i = 0; $i < 100; $i++) {
  $n = mt_rand(1, 6);
  $s = '';
  for ($j = 0; $j < $n; $j++) {
    $s .= chr(mt_rand(0, 255));
  }
  $v[] = $s;
}
foreach ($v as $s) {
  $unicode['validate_utf8'][] = ['in' => enc($s), 'out' => Unicode::validateUtf8($s)];
}
for ($i = 0; $i < 150; $i++) {
  $a = rnd_str($uni_alphabet, 4);
  $b = mt_rand(0, 3) === 0 ? $a : (mt_rand(0, 1) ? mb_strtoupper($a) : rnd_str($uni_alphabet, 4));
  $unicode['strcasecmp'][] = ['a' => $a, 'b' => $b, 'out' => Unicode::strcasecmp($a, $b)];
}
foreach (['', 'abc', "\xEF\xBB\xBFx", "\xFE\xFFx", "\xFF\xFEx", "\xFF\xFE\x00\x00x", "\x00\x00\xFE\xFFx", "\x2B\x2F\x76\x38", "\x2B\x2F\x76\x39", "\x2B\x2F\x76\x2B", "\x2B\x2F\x76\x2F", "\x2B\x2F\x76\x38\x2D", "\x2B\x2F\x76\x30", "\xEF\xBB"] as $s) {
  $unicode['encoding_from_bom'][] = ['in' => enc($s), 'out' => Unicode::encodingFromBOM($s)];
}
foreach (UnicodeTest::providerTestConvertToUtf8() as $c) {
  $unicode['convert_to_utf8'][] = ['in' => enc($c[0]), 'encoding' => $c[1], 'out' => run(fn() => Unicode::convertToUtf8($c[0], $c[1]))];
}
foreach ([["caf\xE9", 'ISO-8859-1'], ["\x80\x81\x8D\x9F", 'Windows-1252'], ["\xA4", 'ISO-8859-15'], ['abc', 'ASCII'], ["\xFF", 'ASCII'], ['abc', 'UTF-8'], ["\xC3", 'UTF-8']] as [$d, $e]) {
  $unicode['convert_to_utf8'][] = ['in' => enc($d), 'encoding' => $e, 'out' => run(fn() => Unicode::convertToUtf8($d, $e))];
}
write_fixture($out_dir, 'unicode', $unicode);

// ---------------------------------------------------------------------------
// UrlHelper.
// ---------------------------------------------------------------------------
$url = [
  'build_query' => [], 'filter_query_parameters' => [], 'parse' => [], 'encode_path' => [],
  'is_external' => [], 'is_valid' => [], 'external_is_local' => [], 'filter_bad_protocol' => [],
  'strip_dangerous_protocols' => [], 'compress_query_parameter' => [], 'uncompress_query_parameter' => [],
];
$url_alphabet = [
  'a', 'b', '/', '//', '?', '#', '&', '=', '[', ']', '[]', '%20', '%2F', '%5B', '%00', '%zz', '%', '+', ' ',
  '.', 'http', 'https', '://', 'example.com', ':', '\\', '@', 'é', '..', 'foo', 'bar', '1', '0', '-1',
  'javascript:', "\x00", "\x1f", "\x7f", "\u{200E}", "\u{FEFF}", "\t", "\n", 'x[y]', 'a.b', 'a b', 'q=1',
  '&&', '==', ';', ',', '~', '*', '!', '$', "'", '(', ')', '|', '^', '{', '}', '%2e', 'HTTP', 'mailto:',
];
$queries = [];
foreach (UrlHelperTest::providerTestBuildQuery() as $c) {
  $queries[] = $c[0];
}
$queries[] = [];
$queries[] = ['a' => 1, 'b' => TRUE, 'c' => FALSE, 'd' => 1.5, 'e' => NULL, 'f' => ''];
$queries[] = [0 => 'x', 1 => ['y', 'z'], 'k' => [['deep' => ['er' => 'v']]]];
$queries[] = ['a' => [], 'b' => 'c'];
$queries[] = ['a/b' => 'c/d', 'é' => 'ü', '' => 'empty'];
function rnd_query(array $alphabet, int $depth): array {
  $q = [];
  $n = mt_rand(0, 4);
  for ($i = 0; $i < $n; $i++) {
    $k = mt_rand(0, 3) === 0 ? mt_rand(0, 3) : rnd_str($alphabet, 3);
    $r = mt_rand(0, 5);
    if ($r === 0 && $depth > 0) {
      $q[$k] = rnd_query($alphabet, $depth - 1);
    }
    elseif ($r === 1) {
      $q[$k] = NULL;
    }
    else {
      $q[$k] = rnd_str($alphabet, 4);
    }
  }
  return $q;
}
for ($i = 0; $i < 120; $i++) {
  $queries[] = rnd_query($url_alphabet, 2);
}
foreach ($queries as $q) {
  $url['build_query'][] = ['in' => enc($q), 'out' => run(fn() => UrlHelper::buildQuery($q))];
}
foreach (UrlHelperTest::providerTestFilterQueryParameters() as $c) {
  $url['filter_query_parameters'][] = ['in' => enc($c['query']), 'exclude' => enc($c['exclude']), 'out' => run(fn() => UrlHelper::filterQueryParameters($c['query'], $c['exclude']))];
}
$fq = [
  [['a' => ['b' => 'c', 'd' => ['e' => 'f', 'g' => 'h']], 'i' => 'j', 0 => 'k'], ['a[d][e]', 'i']],
  [['a' => ['b' => 'c']], ['a']],
  [['a' => ['b' => 'c']], ['a[b]', 'a[x]', 'zz']],
  [[0 => ['1' => 'x', 2 => 'y'], 'k' => 'v'], ['0[1]']],
  [[0 => ['1' => 'x', 2 => 'y'], 'k' => 'v'], [0]],
  [['a' => ['b' => ['c' => 'd']]], ['a[b][c]']],
  [['a' => 'b'], ['']],
];
foreach ($fq as [$q, $ex]) {
  $url['filter_query_parameters'][] = ['in' => enc($q), 'exclude' => enc($ex), 'out' => run(fn() => UrlHelper::filterQueryParameters($q, $ex))];
}
for ($i = 0; $i < 60; $i++) {
  $q = rnd_query(['a', 'b', 'c', '0', '1'], 2);
  $ex = [];
  foreach (array_keys($q) as $k) {
    if (mt_rand(0, 2) === 0) {
      $ex[] = (string) $k;
    }
    if (is_array($q[$k])) {
      foreach (array_keys($q[$k]) as $k2) {
        if (mt_rand(0, 1) === 0) {
          $ex[] = "{$k}[{$k2}]";
        }
      }
    }
  }
  if (!$ex) {
    $ex = ['zz'];
  }
  $url['filter_query_parameters'][] = ['in' => enc($q), 'exclude' => enc($ex), 'out' => run(fn() => UrlHelper::filterQueryParameters($q, $ex))];
}
$parse_inputs = array_map(fn($c) => $c[0], UrlHelperTest::providerTestParse());
foreach ([
  '', '?', '#', '?#', '#?', 'a?b#c', 'a#b?c', 'node/1?x=1&y[]=2&y[]=3&z[a][b]=4#top', 'a?a=1&a=2',
  'a?a[]=1&a[x]=2&a[]=3', 'a?a=1&a[]=2', 'a?a[]=1&a=2', 'a?=x&&b=&c', 'a?a.b=1&a b=2&a[b.c]=3',
  'a?a[b=1', 'a?a]b=1', 'a?a[b]c=1', 'a?a[b][c=1', 'a?a[]b[]=1', 'a? a=1&  b=2', 'a?a%20b=1&a+c=2',
  'a?%5B%5D=1', 'a?a%5Bb%5D=1', 'a?a=%zz%2', 'a?a=%00b', 'a?a%00b=1', 'a?1=x&01=y&-1=z&-0=w&1.5=v',
  'a?9223372036854775807=x&9223372036854775808=y', 'a?a[1]=x&a[01]=y&a[-1]=z', 'a?a[ b ]=1',
  'a?a.[b]=1', 'a?.a=1', 'a?[a]=1', 'a?a[=1', 'a?a[]]=1', 'a?a[[]]=1', 'foo/bar:1', 'foo:bar/baz',
  'http://', 'http://?x=1', 'http://a', 'http://a?x=1#f', 'http://a#f?x=1', 'a?x=http://b', 'a#x://b',
  "a\nb?c\td#e\x01f", "a b/é?q=é#é", '//example.com/x?y', 'http:///x', '?x=1://y', 'a?b=1;c=2',
  'mailto:x@y', 'https://example.com/a:b@c', 'a%2Fb?c%26d=e%3Df', '/leading?x', 'trailing/?x#',
] as $s) {
  $parse_inputs[] = $s;
}
for ($i = 0; $i < 200; $i++) {
  $parse_inputs[] = rnd_str($url_alphabet, 10);
}
foreach ($parse_inputs as $s) {
  $url['parse'][] = ['in' => enc($s), 'out' => run(fn() => UrlHelper::parse($s))];
}
$ep = array_map(fn($c) => $c[0], UrlHelperTest::providerTestEncodePath());
for ($i = 0; $i < 60; $i++) {
  $ep[] = rnd_str($url_alphabet, 6);
}
foreach ($ep as $s) {
  $url['encode_path'][] = ['in' => enc($s), 'out' => run(fn() => UrlHelper::encodePath($s))];
}
UrlHelper::setAllowedProtocols($xss_protocols);
$url['protocols'] = $xss_protocols;
$ie = array_map(fn($c) => $c[0], UrlHelperTest::providerTestIsExternal());
foreach ([
  '', '/', '//', '\\\\x', '/\\x', 'a:b', 'http://x', 'HTTP://x', 'javascript:x', 'x/y:z', 'x?y:z',
  'x#y:z', ':x', "\x00//x", "\u{200E}http://x", "\u{FEFF}x", "\u{E000}x", "\u{0378}x", "\x7fx",
  'mailto:x', 'tel:1', 'node/1', 'http:x', 'ftp:', 'é:x', "\t//x",
] as $s) {
  $ie[] = $s;
}
for ($i = 0; $i < 100; $i++) {
  $ie[] = rnd_str($url_alphabet, 5);
}
foreach ($ie as $s) {
  $url['is_external'][] = ['in' => enc($s), 'out' => run(fn() => UrlHelper::isExternal($s))];
}
$iv = [];
foreach (UrlHelperTest::providerTestValidAbsoluteData() as $c) {
  $iv[] = [$c[1] . '://' . $c[0], TRUE];
  $iv[] = [$c[1] . '://' . $c[0], FALSE];
}
foreach (UrlHelperTest::providerTestInvalidAbsolute() as $c) {
  $iv[] = [$c[1] . '://' . $c[0], TRUE];
}
foreach (UrlHelperTest::providerTestValidRelativeData() as $c) {
  $iv[] = [$c[1] . $c[0], FALSE];
}
foreach (UrlHelperTest::providerTestInvalidRelativeData() as $c) {
  $iv[] = [$c[1] . $c[0], FALSE];
}
foreach (['', 'é', "a\nb", "http://a\n", 'http://a/é', 'http://[::1]:80/x', 'http://[zz]/', 'HTTP://A.B', 'feed://x', 'http://a/b|c', 'http://u:p@h/', 'http://%41/', 'http://a/%4', 'x%2', "a\n", 'http://a/' . "\n"] as $s) {
  $iv[] = [$s, TRUE];
  $iv[] = [$s, FALSE];
}
for ($i = 0; $i < 100; $i++) {
  $iv[] = [rnd_str($url_alphabet, 6), (bool) mt_rand(0, 1)];
}
foreach ($iv as [$s, $abs]) {
  $url['is_valid'][] = ['in' => enc($s), 'absolute' => $abs, 'out' => run(fn() => UrlHelper::isValid($s, $abs))];
}
$el = [];
foreach (UrlHelperTest::providerTestExternalIsLocal() as $c) {
  $el[] = [$c[0], $c[1]];
}
foreach (UrlHelperTest::providerTestExternalIsLocalInvalid() as $c) {
  $el[] = [$c[0], $c[1]];
}
foreach ([
  ['http://EXAMPLE.com/Foo', 'http://example.com/foo'], ['http://example.com/FOO/bar', 'http://example.com/foo'],
  ['http://example.com:8080/x', 'http://example.com/'], ['https://example.com/x', 'http://example.com/'],
  ['http://u:p@example.com/x', 'http://example.com/'], ['http://example.com?x', 'http://example.com/'],
  ['http://example.com#x', 'http://example.com/'], ['http://example.com/', 'http://example.com'],
  ['//example.com/x', 'http://example.com/'], ['http://example.com', ''], ['', 'http://example.com'],
  ['http://example.com/x', 'http://example.com/x?y'], ['http://[::1]/x', 'http://[::1]/'],
  ['http://example.com/é', 'http://example.com/É'], ['http:/example.com', 'http://example.com'],
  ['http://example.com:abc/x', 'http://example.com/'], ['http://example.com:65536/', 'http://example.com/'],
  ["http://exa\x01mple.com/", 'http://exa_mple.com/'], ['http://a/b/../c', 'http://a/b/'],
] as $c) {
  $el[] = $c;
}
foreach ($el as [$a, $b]) {
  $url['external_is_local'][] = ['url' => enc($a), 'base_url' => enc($b), 'out' => run(fn() => UrlHelper::externalIsLocal($a, $b))];
}
$fbp = [];
foreach (UrlHelperTest::providerTestFilterBadProtocol() as $c) {
  $fbp[] = [$c[0], $c[2]];
}
$sdp = [];
foreach (UrlHelperTest::providerTestStripDangerousProtocols() as $c) {
  $sdp[] = [$c[0], $c[2]];
}
$prot_sets = [['http', 'https'], $xss_protocols, [], ['HTTP'], ['javascript']];
foreach ([
  'javascript:alert(1)', 'JaVaScRiPt:x', 'javascript:javascript:x', 'java&#x09;script:x', '&#106;avascript:x',
  'http://x?a&b', 'mailto:x', 'data:text/html', ':x', '::x', 'a:b:c', '/a:b', '?a:b', '#a:b', 'a/b:c',
  '', 'x', 'vbscript:x', 'http:x', 'HTTP://X', ' javascript:x', "java\0script:x", '&quot;javascript:x',
  '&lt;b&gt;', 'é:x', 'a&amp;b', 'a&b', '"\'<>',
] as $s) {
  foreach ($prot_sets as $p) {
    $fbp[] = [$s, $p];
    $sdp[] = [$s, $p];
  }
}
for ($i = 0; $i < 100; $i++) {
  $s = rnd_str(array_merge($url_alphabet, ['&amp;', '&#58;', '&colon;', '&#x3a;', 'vbscript:']), 6);
  $p = $prot_sets[mt_rand(0, count($prot_sets) - 1)];
  $fbp[] = [$s, $p];
  $sdp[] = [$s, $p];
}
foreach ($fbp as [$s, $p]) {
  UrlHelper::setAllowedProtocols($p);
  $url['filter_bad_protocol'][] = ['in' => enc($s), 'protocols' => $p, 'out' => run(fn() => UrlHelper::filterBadProtocol($s))];
}
foreach ($sdp as [$s, $p]) {
  UrlHelper::setAllowedProtocols($p);
  $url['strip_dangerous_protocols'][] = ['in' => enc($s), 'protocols' => $p, 'out' => run(fn() => UrlHelper::stripDangerousProtocols($s))];
}
$cq = ['', 'a', 'hello world', str_repeat('abc', 1000), '{"libraries":"core/drupal,system/base"}', "\x00\xFF binary", 'é😀'];
for ($i = 0; $i < 30; $i++) {
  $cq[] = rnd_str($general_alphabet, 30);
}
foreach ($cq as $s) {
  $c = UrlHelper::compressQueryParameter($s);
  $url['compress_query_parameter'][] = ['in' => enc($s), 'out' => $c];
  $url['uncompress_query_parameter'][] = ['in' => $c, 'out' => enc(UrlHelper::uncompressQueryParameter($c))];
}
foreach (['', 'abc', 'not base64 !', '!!!', 'eJw', 'eJwrSS0uAQAEXQHB', 'eJwrSS0uAQAEXQHB==', UrlHelper::compressQueryParameter(str_repeat('x', 10001)), UrlHelper::compressQueryParameter(str_repeat('x', 10000))] as $s) {
  $url['uncompress_query_parameter'][] = ['in' => $s, 'out' => enc(UrlHelper::uncompressQueryParameter($s))];
}
write_fixture($out_dir, 'url_helper', $url);

// ---------------------------------------------------------------------------
// NestedArray.
// ---------------------------------------------------------------------------
$nested = ['get_value' => [], 'set_value' => [], 'unset_value' => [], 'key_exists' => [], 'merge_deep_array' => [], 'filter' => []];
function rnd_value(int $depth) {
  $r = mt_rand(0, 9);
  if ($depth > 0 && $r < 4) {
    return rnd_array($depth - 1);
  }
  return [NULL, TRUE, FALSE, 0, 1, 2, -1, 0.0, 1.5, '', '0', 'a', 'b', [], '1'][mt_rand(0, 14)];
}
function rnd_key() {
  return [0, 1, 2, 5, -1, 'a', 'b', 'c', '#x', '', 'k'][mt_rand(0, 10)];
}
function rnd_array(int $depth): array {
  $a = [];
  $n = mt_rand(0, 4);
  for ($i = 0; $i < $n; $i++) {
    if (mt_rand(0, 3) === 0) {
      $a[] = rnd_value($depth);
    }
    else {
      $a[rnd_key()] = rnd_value($depth);
    }
  }
  return $a;
}
function rnd_parents(): array {
  $p = [];
  $n = mt_rand(0, 3);
  for ($i = 0; $i < $n; $i++) {
    $p[] = [0, 1, 'a', 'b', 'k', '1', '#x', ''][mt_rand(0, 7)];
  }
  return $p;
}
$form = ['details' => ['element' => ['#value' => 'Nested element']]];
$na_arrays = [$form, [], [0 => [1 => [2 => 'x']]], ['a' => NULL], ['a' => 'str'], ['a' => ['b' => NULL]]];
for ($i = 0; $i < 60; $i++) {
  $na_arrays[] = rnd_array(2);
}
foreach ($na_arrays as $idx => $arr) {
  $parent_sets = [['details', 'element'], ['details', 'element', '#value'], ['a'], ['a', 'b'], ['a', 'b', 'c'], [0, 1, 2], ['0', '1'], []];
  for ($j = 0; $j < 3; $j++) {
    $parent_sets[] = rnd_parents();
  }
  if ($idx > 5) {
    $parent_sets = array_slice($parent_sets, 8);
  }
  foreach ($parent_sets as $parents) {
    $ke = NULL;
    $copy = $arr;
    $val = NestedArray::getValue($copy, $parents, $ke);
    $nested['get_value'][] = ['array' => enc($arr), 'parents' => $parents, 'out' => enc($val), 'key_exists' => $ke];
    $nested['key_exists'][] = ['array' => enc($arr), 'parents' => $parents, 'out' => NestedArray::keyExists($arr, $parents)];
    foreach ([FALSE, TRUE] as $force) {
      $copy = $arr;
      $value = rnd_value(1);
      try {
        NestedArray::setValue($copy, $parents, $value, $force);
        $out = enc($copy);
      }
      catch (\Throwable $e) {
        $out = ['__error' => get_class($e)];
      }
      $nested['set_value'][] = ['array' => enc($arr), 'parents' => $parents, 'value' => enc($value), 'force' => $force, 'out' => $out];
    }
    $copy = $arr;
    $existed = NULL;
    NestedArray::unsetValue($copy, $parents, $existed);
    $nested['unset_value'][] = ['array' => enc($arr), 'parents' => $parents, 'out' => enc($copy), 'key_existed' => $existed];
  }
}
$merge_sets = [
  [[], []],
  [['a' => 1], ['a' => 2]],
  [[0 => 'a', 1 => 'b'], [0 => 'c', 1 => 'd']],
  [['a' => [0 => 'x']], ['a' => [0 => 'y']]],
  [['a' => ['b' => 1]], ['a' => 'scalar']],
  [['a' => 'scalar'], ['a' => ['b' => 1]]],
  [['a' => NULL], ['a' => ['b' => 1]]],
  [['a' => ['b' => 1]], ['a' => NULL]],
  [[5 => 'a', 3 => 'b'], [5 => 'c', 'k' => 'd', 0 => 'e']],
  [[-5 => 'a'], ['x']],
  [['k' => [1, 2]], ['k' => [3]], ['k' => ['n' => [4]]]],
  [['#attached' => ['library' => ['a/b']]], ['#attached' => ['library' => ['c/d'], 'drupalSettings' => ['x' => ['y' => 1]]]]],
];
foreach ($merge_sets as $set) {
  foreach ([FALSE, TRUE] as $pk) {
    $nested['merge_deep_array'][] = ['arrays' => enc($set), 'preserve_integer_keys' => $pk, 'out' => enc(NestedArray::mergeDeepArray($set, $pk))];
  }
}
for ($i = 0; $i < 150; $i++) {
  $set = [];
  $n = mt_rand(1, 3);
  for ($j = 0; $j < $n; $j++) {
    $set[] = rnd_array(3);
  }
  $pk = (bool) mt_rand(0, 1);
  $nested['merge_deep_array'][] = ['arrays' => enc($set), 'preserve_integer_keys' => $pk, 'out' => enc(NestedArray::mergeDeepArray($set, $pk))];
}
$filter_arrays = [[0, 1, '', TRUE], [[0, 1, '', TRUE], [0, 1, 2, 3]], ['a' => [], 'b' => [0], 'c' => '0', 'd' => 0.0, 'e' => '0.0', 'f' => ' ', 'g' => NULL, 'h' => FALSE]];
for ($i = 0; $i < 100; $i++) {
  $filter_arrays[] = rnd_array(3);
}
foreach ($filter_arrays as $arr) {
  $nested['filter'][] = [
    'array' => enc($arr),
    'out' => enc(NestedArray::filter($arr)),
    'out_empty_string' => enc(NestedArray::filter($arr, fn($e): bool => $e === '')),
    'out_array_or_3' => enc(NestedArray::filter($arr, fn($e): bool => is_array($e) || $e === 3)),
  ];
}
write_fixture($out_dir, 'nested_array', $nested);

// ---------------------------------------------------------------------------
// Crypt.
// ---------------------------------------------------------------------------
$crypt = ['hash_base64' => [], 'hmac_base64' => []];
$cs = ['', 'a', 'abc', 'é', str_repeat('x', 1000), "\x00\xFF"];
for ($i = 0; $i < 30; $i++) {
  $cs[] = rnd_str($general_alphabet, 10);
}
foreach ($cs as $i => $s) {
  $crypt['hash_base64'][] = ['in' => enc($s), 'out' => Crypt::hashBase64($s)];
  $k = $cs[($i + 3) % count($cs)];
  $crypt['hmac_base64'][] = ['data' => enc($s), 'key' => enc($k), 'out' => Crypt::hmacBase64($s, $k)];
}
write_fixture($out_dir, 'crypt', $crypt);

// ---------------------------------------------------------------------------
// Html::normalize() and Html::transformRootRelativeUrlsToAbsolute()
// (masterminds/html5 parser + HtmlSerializerRules).
// ---------------------------------------------------------------------------
$hn = ['normalize' => [], 'transform_root_relative_urls_to_absolute' => []];
$html_inputs = [
  '', 'plain text', 'a & b < c > d " e \' f', 'x&amp;y&lt;z&gt;&quot;&#39;&nbsp;&copy;&euro;&bogus;',
  "nbsp\u{00A0}here", '<p>Hello</p>', '<P CLASS="A">Up</P>', '<p>one<p>two', '<ul><li>a<li>b</ul>',
  '<br>', '<br/>', '<br />', '<img src="a.png" alt="">', '<input type="checkbox" checked>',
  '<input value="">', '<a href="">x</a>', '<div data-x="">x</div>', '<div title="">x</div>',
  '<a href="/x?a=1&b=2">l</a>', '<a title="&quot;q&quot; &amp; &lt;b&gt;">x</a>', "<a title='single \"q\"'>x</a>",
  '<a title=unquoted>x</a>', '<a title="nbsp' . "\u{00A0}" . 'x">x</a>', '<a href="x" href="y">dup</a>',
  '<span data-caption="foo &lt;em&gt;bar&lt;/em&gt;"></span>', '<!-- comment -->', '<!--a--b-->', 'x<!-- c',
  '<script>if (a < b && c > d) { alert("x"); }</script>', '<style>a > b { color: red; }</style>',
  '<script><![CDATA[x < y]]></script>', '<![CDATA[raw]]>', '<svg><rect width="1"/></svg>',
  '<svg viewBox="0 0 1 1"><path d="M0"></path></svg>', '<math><mi>x</mi></math>',
  '<table><tr><td>1</td></tr></table>', '<table><td>1</td></table>', '<td>cell</td>', '<tr><td>x</td></tr>',
  '<b><i>x</b>y</i>', '<p><div>x</div></p>', '<a><a>x</a></a>', '<div><span>unclosed', '</p>', '</div>x',
  '<textarea>a <b> c</textarea>', "<pre>\nline</pre>", "<pre>\n\nline</pre>", '<title>t</title>', '<noscript><p>x</p></noscript>',
  '<template><p>x</p></template>', '<iframe src="x"></iframe>', '<video poster="/p.png" src="/v.mp4"></video>',
  '<head><meta charset="utf-8"></head>x', '<html><body>inner</body></html>', '<body class="c">x</body>',
  "a\r\nb\rc", "<p\nclass='x'\n>y</p>", '<img srcset="/a.png 1x, /b.png 2x">', '<object data="/o"></object>',
  '<form action="/f"><button formaction="/b">b</button></form>', '<blockquote cite="/c">q</blockquote>',
  '<div about="/a">x</div>', '<custom-element foo="bar">x</custom-element>', '<x:y>ns</x:y>',
  '<p>é 😀 中文</p>', '<p>&#x1F600; &#0; &#128;</p>', '<a href="javascript:alert(1)">x</a>',
  '<select><option selected>a</option></select>', '<p>a</p>  <p>b</p>', "<p>\ttab</p>", '<wbr>', '<hr>',
  '<dl><dt>a<dd>b</dl>', '<em>a<strong>b</em>c</strong>', '<h1>a<h2>b</h2></h1>', '<li>orphan</li>',
  '<frameset><frame></frameset>', '<image src="x">', '<p>a<br>b</p>', '<area>', '<embed src="/e">',
  '<div class="a b" id="x" data-drupal-selector="y">z</div>', '<drupal-media data-entity-uuid="u"></drupal-media>',
  '<p>a <strong>b</strong> c</p>', "<ol start=\"3\">\n  <li>x</li>\n</ol>", '<a name=x>', '<p title=>x</p>',
];
foreach ($html_inputs as $s) {
  $hn['normalize'][] = ['in' => enc($s), 'out' => run(fn() => Html::normalize($s))];
}
foreach (HtmlTest::providerTestTransformRootRelativeUrlsToAbsolute() as $c) {
  $hn['transform_root_relative_urls_to_absolute'][] = [
    'in' => enc($c[0]), 'scheme_and_host' => $c[1],
    'out' => run(fn() => Html::transformRootRelativeUrlsToAbsolute($c[0], $c[1])),
  ];
}
foreach ($html_inputs as $s) {
  foreach (['http://example.com', 'https://example.com:8080'] as $base) {
    $hn['transform_root_relative_urls_to_absolute'][] = [
      'in' => enc($s), 'scheme_and_host' => $base,
      'out' => run(fn() => Html::transformRootRelativeUrlsToAbsolute($s, $base)),
    ];
  }
}
foreach ([
  '<img srcset="/a.png 1x,/b.png 2x , //c.png 3x, http://d/e.png 4x,,">', '<img srcset=" /a.png">',
  '<img srcset="/">', '<a href="/">r</a><a href="//">p</a><a href="/x" src="/y" poster="/z">m</a>',
  '<A HREF="/upper">u</A>', '<div><a href="/n1"><img src="/n2"></a></div>', '<img srcset="0, /a">',
] as $s) {
  $hn['transform_root_relative_urls_to_absolute'][] = [
    'in' => enc($s), 'scheme_and_host' => 'http://example.com',
    'out' => run(fn() => Html::transformRootRelativeUrlsToAbsolute($s, 'http://example.com')),
  ];
}
write_fixture($out_dir, 'html_normalize', $hn);
