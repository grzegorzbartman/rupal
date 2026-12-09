<?php

/**
 * @file
 * Golden data for rupal-mail: MailFormatHelper::htmlToText() and
 * wrapMail() of HTML fragments. Read-only.
 *
 *   docker cp mail_format.php ddev-rupal-ref-web:/tmp/tok-mail-format.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://rupal-ref.ddev.site php:script /tmp/tok-mail-format.php > mail_format.json
 */

use Drupal\Core\Mail\MailFormatHelper;

$long = str_repeat('word ', 40);
$longword = str_repeat('x', 1100);
$html = [
  '',
  'Plain text only.',
  '<p>One paragraph.</p>',
  '<p>First.</p><p>Second.</p>',
  "<p>Line one<br>Line two<br />Line three</p>",
  '<em>emphasis</em> and <strong>strong</strong> and <i>i</i> <b>b</b>',
  '<em class="x">styled</em> <strong id="y">bold</strong>',
  '<a href="https://www.drupal.org">the Drupal site</a>',
  'See <a href="https://example.com/a">A</a> and <a href="/node/1">node one</a> and <a href="node/2">rel</a>.',
  '<a href="mailto:x@example.com">mail</a> <a href="#frag">frag</a>',
  "<a href=\"https://example.com\">multi\nline\r\nlabel</a>",
  '<a href="https://example.com" title="t">titled</a> <a title="t" href="https://example.org/x?y=1&amp;z=2">q</a>',
  '<a name="anchor">no href</a>',
  '<ul><li>One</li><li>Two</li><li>Three</li></ul>',
  '<ol><li>First</li><li>Second</li><li>Third</li></ol>',
  '<ul><li>Outer<ul><li>Inner A</li><li>Inner B</li></ul></li><li>Outer 2</li></ul>',
  '<ol><li>A<ol><li>A1</li><li>A2</li></ol></li><li>B</li></ol>',
  '<ul><li><p>Para in item</p></li></ul>',
  '<dl><dt>Term</dt><dd>Definition text.</dd><dt>Term 2</dt><dd>Def 2</dd></dl>',
  '<h1>Heading one</h1><p>Text</p>',
  '<h2>Heading two</h2><p>Text</p>',
  '<h3>Heading three</h3><p>Text</p>',
  '<h4>Heading four</h4><p>Text</p>',
  '<h5>Heading five</h5><p>Text</p>',
  '<h6>Heading six</h6><p>Text</p>',
  '<h1>A very long heading that goes on and on and on and on and on and on and on</h1>',
  '<blockquote>Quoted text.</blockquote>',
  '<blockquote><p>Quoted para.</p><blockquote>Nested quote.</blockquote></blockquote>',
  '<ul><li>Item with <blockquote>inline quote</blockquote> after</li></ul>',
  '<p>Before</p><hr><p>After</p>',
  '<hr />',
  '<ul><li>x<hr>y</li></ul>',
  '<table><tr><td>Cell 1</td><td>Cell 2</td></tr><tr><td>Cell 3</td></tr></table>',
  '<div>Div text</div><span>Span text</span>',
  '<script>alert(1)</script><p>After script</p>',
  '<style>p{color:red}</style>Visible',
  '<p>' . $long . '</p>',
  '<p>' . $longword . '</p>',
  '<ul><li>' . $long . '</li></ul>',
  '<blockquote>' . $long . '</blockquote>',
  '<p>Ünïcödé text: ñ, 日本語, emoji 😀, ß.</p>',
  '<p>' . str_repeat('日本語テキスト', 20) . '</p>',
  '&amp; &lt;tag&gt; &quot;quoted&quot; &#039;apos&#039; &nbsp;nbsp &copy;',
  '<p>Text with   multiple   spaces</p>',
  "<p>Text with\nnewline inside</p>",
  "Line with trailing spaces   \nNext line",
  "-- \nSignature",
  '<p>From the start</p><p>&gt; quoted looking</p><p> leading space</p>',
  'From me to you',
  '<p>Unclosed paragraph<p>Another',
  '<b>Unclosed bold',
  '<ul><li>No closing li<li>Second</ul>',
  '<P>Upper case tags</P><BR><EM>em</EM>',
  '<p onclick="evil()">attr</p>',
  '<img src="x.png" alt="alt text">Image',
  '<p><a href="https://example.com/very/long/url/that/is/really/long/and/longer/than/seventy/seven/characters/index.html">long link</a></p>',
  'Content-Type: text/plain; charset=utf-8; format=flowed; delsp=yes and more text to make this longer than seventy seven',
  '<h2>Title</h2><ul><li>a</li></ul><h3>Sub</h3><ol><li>b</li></ol><blockquote>c</blockquote><hr><p>d</p>',
  '<p>Password reset: <a href="https://example.com/user/reset/1/123/abc">https://example.com/user/reset/1/123/abc</a></p>',
  "admin,\n\nA request to reset the password for your account has been made at RupalRef.\n\nYou may now log in by clicking this link or copying and pasting it into your browser:\n\nhttp://rupal-ref.ddev.site/user/reset/1/1767225600/abc\n\nThis link can only be used once to log in and will lead you to a page where you can set your password. It expires after one day and nothing will happen if it's not used.\n\n--  RupalRef team",
  '<dl><dd>' . $long . '</dd></dl>',
  '<h3>' . $long . '</h3>',
];

$wrap = [
  ['', ''],
  ['short line', ''],
  [$long, ''],
  [$long, '> '],
  [$long, '    '],
  [$long, ' * '],
  ["a\nb\n\nc", ''],
  ["trailing   \nspaces", ''],
  ["-- \nsig", ''],
  ["> quoted\nFrom here\n leading", ''],
  [$longword, ''],
  [$longword, '> '],
  ["Content-Type: " . $long, ''],
  ["\r\nwin\r\nlines", ''],
  ["word " . $longword . " end", ''],
];

$out = ['base_url' => $GLOBALS['base_url'] ?? NULL, 'base_path' => $GLOBALS['base_path'] ?? NULL, 'html' => [], 'html_allowed' => [], 'wrap' => []];
foreach ($html as $h) {
  $out['html'][] = ['in' => $h, 'out' => MailFormatHelper::htmlToText($h)];
}
foreach ([['a', 'p'], ['ul', 'li'], ['h1', 'em', 'script']] as $allowed) {
  foreach (array_slice($html, 0, 30) as $h) {
    $out['html_allowed'][] = ['in' => $h, 'allowed' => $allowed, 'out' => MailFormatHelper::htmlToText($h, $allowed)];
  }
}
foreach ($wrap as [$text, $indent]) {
  $out['wrap'][] = ['in' => $text, 'indent' => $indent, 'out' => MailFormatHelper::wrapMail($text, $indent)];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
