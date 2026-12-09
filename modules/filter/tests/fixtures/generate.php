<?php

/**
 * @file
 * Golden data for the filter plugins and the core text formats. Read-only: filters only transform strings; check_markup() of
 * processed text has no render cache keys.
 *
 * Run: modules/filter/tests/fixtures/generate.sh (as root).
 * Output (stdout): JSON {filters: [{filter, settings, input, output}],
 * formats: [{format, input, output}]}.
 */

$inputs = [
  'plain' => 'Hello world',
  'paragraph' => '<p>Hello from PHP, revision 2</p>',
  'newlines' => "Line one\nLine two\n\nNew paragraph",
  'crlf' => "First\r\nSecond\r\n\r\nThird",
  'block_newlines' => "<div>\nA\n</div>\n\nText after\n<ul>\n<li>one</li>\n<li>two</li>\n</ul>",
  'pre' => "<pre>\nline 1\n\nline 2\n</pre>\nAfter",
  'url' => 'Visit https://www.drupal.org/project/drupal or www.example.com now.',
  'email' => 'Mail me at someone@example.com please.',
  'url_in_link' => '<a href="https://example.com">https://example.com</a> and http://example.org/a?b=c&d=e.',
  'long_url' => 'See https://www.example.com/a/very/long/path/that/goes/on/and/on/for/more/than/seventy/two/characters/index.html',
  'script' => '<p>Safe</p><script>alert(1)</script><p onclick="x()">Click</p>',
  'disallowed_attrs' => '<a href="/x" class="c" title="t" hreflang="en">Link</a><h2 id="top" class="big">Title</h2>',
  'list_type' => '<ol start="2" type="A"><li>a</li></ol><ul type="disc circle"><li>b</li></ul>',
  'lang_dir' => '<p lang="de" dir="rtl" style="color:red">Text</p><p dir="up">x</p>',
  'unclosed' => '<p>One<p>Two <strong>bold',
  'entities' => '<p>Tom &amp; Jerry &lt;3 &copy; "quotes" \'apos\'</p>',
  'comment' => '<p>a</p><!-- comment --><p>b</p>',
  'image_local' => '<img src="/core/misc/druplicon.png" alt="Druplicon">',
  'image_external' => '<img src="https://example.com/x.png" alt="ext">',
  'image_lazy' => '<p><img src="/core/misc/druplicon.png" width="10" height="10" alt="d"></p>',
  'align' => '<p data-align="center">Centered</p><img src="/core/misc/druplicon.png" data-align="left" alt="x">',
  'caption' => '<img src="/core/misc/druplicon.png" data-caption="A &lt;em&gt;caption&lt;/em&gt;" alt="x">',
  'code' => '<code>if (a &lt; b) { return; }</code>',
  'br' => 'a<br>b<br/>c',
  'mixed_case' => '<P>Upper</P><A HREF="/y">Y</A>',
  // align, caption, nofollow and more
  // filter_html, filter_autop and filter_url edges.
  'align_classes' => '<p data-align="center" class="x">a</p><img data-align="up" src="/core/misc/druplicon.png" alt="u"><div data-align="right" class="">r</div><blockquote DATA-ALIGN="left">q</blockquote>',
  'caption_link' => '<p><a href="/x"><img src="/core/misc/druplicon.png" class="c" data-align="left" data-caption="Cap <strong>bold</strong> <script>x</script> <a href=&quot;/y&quot; onclick=&quot;z&quot;>l</a>" alt="l"></a></p>',
  'caption_empty' => '<img src="/core/misc/druplicon.png" class="c" data-caption="<script></script>" alt="e"><blockquote data-caption=" ">Quote</blockquote><p data-caption="">p</p>',
  'caption_other' => '<blockquote data-caption="Dries &amp; co" class="q" title="t&quot;x" data-align="right">Drupal is <em>awesome</em><!-- c --> &amp; more</blockquote><code data-caption="JS">alert("Hello");</code>',
  'caption_classes' => '<div><img src="/core/misc/druplicon.png" data-caption="one" class="0"></div><img src="/core/misc/druplicon.png" data-caption="two" class="a&amp;b &quot;c&quot;" width="10" height="10" alt="&lt;x&gt;">',
  'nofollow' => '<p><a href="/x" rel="author">x</a> <a href="https://example.com" title="t">y</a> <a name="n">z</a></p>',
  'xss_attrs' => '<a href="javascript:alert(1)">j</a><img src="x" onerror="y"><p style="x" class="y">z</p><a href="/ok" hreflang="en" target="_blank">t</a>',
  'autop_blocks' => "<blockquote>\nquote\n</blockquote>\n<!-- c -->\nText<br>\nmore\n\n<table><tr><td>a\nb</td></tr></table>\n<hr>\nend",
  'url_edges' => '(https://example.com/x), <https://a.org/b>, ftp://f.org/x. news:comp.lang www.example.com/path?x=1&y=2! user.name+tag@sub.example.org.',
  'nested_inline' => "<p>One <em>two <strong>three</strong></em>\nfour</p>\n\n<ul><li>a<ul><li>b</li></ul></li></ul>",
];

$basic = \Drupal::config('filter.format.basic_html')->get('filters');
$restricted = \Drupal::config('filter.format.restricted_html')->get('filters');
$filters = [
  ['filter_html', $basic['filter_html']['settings']],
  ['filter_html', $restricted['filter_html']['settings']],
  ['filter_autop', []],
  ['filter_url', ['filter_url_length' => 72]],
  ['filter_url', ['filter_url_length' => 20]],
  ['filter_htmlcorrector', []],
  ['filter_html_escape', []],
  ['filter_align', []],
  ['filter_caption', []],
  ['filter_html_image_secure', []],
  ['filter_image_lazy_load', []],
  ['filter_html', ['filter_html_nofollow' => TRUE] + $basic['filter_html']['settings']],
];

$manager = \Drupal::service('plugin.manager.filter');
$renderer = \Drupal::service('renderer');
$out = ['filters' => [], 'formats' => [], 'format_config' => []];
foreach (['basic_html', 'restricted_html', 'full_html', 'plain_text'] as $f) {
  $out['format_config'][$f] = \Drupal::config('filter.format.' . $f)->getRawData();
}
foreach ($filters as [$id, $settings]) {
  $filter = $manager->createInstance($id, ['settings' => $settings, 'status' => TRUE]);
  foreach ($inputs as $name => $input) {
    $text = str_replace(["\r\n", "\r"], "\n", $input);
    $text = $filter->prepare($text, 'en');
    $result = $renderer->executeInRenderContext(new \Drupal\Core\Render\RenderContext(), fn() => (string) $filter->process($text, 'en'));
    $out['filters'][] = [
      'filter' => $id,
      'settings' => $settings ?: new \stdClass(),
      'case' => $name,
      'input' => $input,
      'output' => $result,
    ];
  }
}
foreach (['basic_html', 'restricted_html', 'full_html', 'plain_text'] as $format) {
  foreach ($inputs as $name => $input) {
    $build = ['#type' => 'processed_text', '#text' => $input, '#format' => $format, '#langcode' => 'en'];
    $output = (string) $renderer->renderInIsolation($build);
    $out['formats'][] = ['format' => $format, 'case' => $name, 'input' => $input, 'output' => $output];
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
