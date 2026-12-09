<?php

/**
 * @file
 * Golden data of FieldPluginBase::renderText() on the views plugins scratch site
 * (parity/views-plugins/scratch.sh): each case builds the in-memory view
 * `plugins/views.view.rupal_plugins.yml` with the case's fields, runs it
 * twice (with the fields' `alter` options and without them) as user 1 on
 * the request `/rt-list`, and prints for every row and field the output of
 * `advancedRender()` without the rewrite (`raw`, the input of renderText())
 * and with it (`final`), and each field's `alter` options after init().
 *
 * Read-only. The golden was made on `VP_SITE=vrw-scratch` (its absolute URLs
 * name that host; `plugins_golden.rs` generates them for it). Usage:
 *   docker cp render_text.php ddev-rupal-ref-web:/tmp/views-render-text.php
 *   docker cp plugins/views.view.rupal_plugins.yml ddev-rupal-ref-web:/tmp/views.view.rupal_plugins.yml
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://vrw-scratch php:script /tmp/views-render-text.php > render_text.json
 */

use Drupal\Core\Render\RenderContext;
use Drupal\Core\Serialization\Yaml;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;

/**
 * One handler item: `[$id => [...]]`.
 */
function h(string $id, string $table, string $field, string $plugin, array $extra = []): array {
  return [$id => $extra + ['id' => $id, 'table' => $table, 'field' => $field, 'relationship' => 'none', 'plugin_id' => $plugin]];
}

/**
 * A node base field through its formatter.
 */
function nf(string $id, string $field, string $type, array $alter = [], array $extra = []): array {
  $settings = match ($type) {
    'number_integer' => ['thousand_separator' => '', 'prefix_suffix' => TRUE],
    'string' => ['link_to_entity' => FALSE],
    default => [],
  };
  return h($id, 'node_field_data', $field, 'field', $extra + [
    'entity_type' => 'node',
    'entity_field' => $field,
    'type' => $type,
    'settings' => $settings,
    'alter' => $alter,
  ]);
}

/**
 * The body field (text_default).
 */
function body(string $id, array $alter = [], array $extra = []): array {
  return h($id, 'node__body', 'body', 'field', $extra + [
    'entity_type' => 'node',
    'entity_field' => 'body',
    'type' => 'text_default',
    'settings' => [],
    'alter' => $alter,
  ]);
}

$base = nf('nid', 'nid', 'number_integer') + nf('title', 'title', 'string');
$link = fn(string $path, array $extra = []) => $extra + ['make_link' => TRUE, 'path' => $path];
$cases = [];
$add = function (string $name, array $fields, array $nids = [1, 4, 5]) use (&$cases) {
  $cases[] = ['name' => $name, 'fields' => $fields, 'nids' => $nids];
};

// make_link.
$add('link-node', $base + nf('x', 'title', 'string', $link('node/{{ nid }}')));
$add('link-leading-slash', $base + nf('x', 'title', 'string', $link('/node/{{ nid }}/edit')));
$add('link-absolute', $base + nf('x', 'title', 'string', $link('node/{{ nid }}', ['absolute' => TRUE])));
$add('link-external', $base + nf('x', 'title', 'string', $link('example.com/n/{{ nid }}', ['external' => TRUE])));
$add('link-external-scheme', $base + nf('x', 'title', 'string', $link('https://example.com/a b/{{ nid }}?x=1&y=%y&z=#frag', ['replace_spaces' => TRUE])));
$add('link-attributes', $base + nf('x', 'title', 'string', $link('node/{{ nid }}', [
  'link_class' => 'my-link n-{{ nid }}',
  'alt' => 'Go to {{ title }}',
  'rel' => 'nofollow',
  'target' => ' _blank ',
  'prefix' => '<em>Pre</em> {{ nid }}: ',
  'suffix' => ' <b>suf</b><script>x</script>',
])));
$add('link-alt-equal', $base + nf('x', 'title', 'string', $link('node/{{ nid }}', ['alt' => '{{ x }}'])));
$add('link-front', $base + nf('x', 'title', 'string', $link('<front>')));
$add('link-query-fragment', $base + nf('x', 'title', 'string', $link('node/{{ nid }}?a=b&c=%c&d=#top')));
$add('link-unrouted-case', $base + nf('x', 'title', 'string', $link('Some/Path-{{ nid }}', ['path_case' => 'lower'])));
$add('link-unrouted-ucwords', $base + nf('x', 'title', 'string', $link('some/path {{ nid }}', ['path_case' => 'ucwords', 'replace_spaces' => TRUE])));
$add('link-title-token', $base + nf('x', 'nid', 'number_integer', $link('search/node?keys={{ title }}')));
$add('link-admin', $base + nf('x', 'title', 'string', $link('admin/content?type=article')));
$add('link-empty-path', $base + nf('x', 'title', 'string', ['make_link' => TRUE, 'path' => '']));
$add('link-self-token', $base + nf('x', 'nid', 'number_integer', $link('node/{{ x }}', ['alt' => 'Node {{ x }}'])));
// strip_tags, trim, nl2br.
$add('strip-body', $base + body('body', ['strip_tags' => TRUE]), [1, 7]);
$add('strip-preserve', $base + body('body', ['strip_tags' => TRUE, 'preserve_tags' => '<strong> <em>']), [1, 7]);
$add('trim-plain', $base + body('body', ['trim' => TRUE, 'max_length' => 12]), [1, 7]);
$add('trim-word-ellipsis-html', $base + body('body', ['trim' => TRUE, 'max_length' => 30, 'word_boundary' => TRUE, 'ellipsis' => TRUE, 'html' => TRUE]), [1, 7]);
$add('trim-html-cut', $base + body('body', ['trim' => TRUE, 'max_length' => 24, 'html' => TRUE]), [1, 7]);
$add('trim-title-entity', $base + nf('x', 'title', 'string', ['trim' => TRUE, 'max_length' => 7, 'word_boundary' => FALSE, 'ellipsis' => TRUE]), [1, 5]);
$add('trim-title-word', $base + nf('x', 'title', 'string', ['trim' => TRUE, 'max_length' => 9, 'word_boundary' => TRUE, 'ellipsis' => TRUE]), [1, 5]);
$add('trim-strip-more', $base + body('body', ['strip_tags' => TRUE, 'trim' => TRUE, 'max_length' => 15, 'word_boundary' => TRUE, 'ellipsis' => TRUE, 'more_link' => TRUE, 'more_link_text' => 'Read <b>{{ nid }}</b>', 'more_link_path' => 'node/{{ nid }}']), [1, 7]);
$add('trim-more-default', $base + nf('x', 'title', 'string', ['trim' => TRUE, 'max_length' => 4, 'more_link' => TRUE, 'more_link_path' => '/node/{{ nid }}']), [1]);
$add('nl2br-text', $base + nf('x', 'title', 'string', ['alter_text' => TRUE, 'text' => "Line {{ x }}\nSecond\r\nThird", 'nl2br' => TRUE]), [1, 5]);
$add('trim-whitespace', $base + nf('x', 'nid', 'number_integer', ['alter_text' => TRUE, 'text' => "  [{{ x }}]\n ", 'trim_whitespace' => TRUE]), [1]);
// Combinations: the order alter → strip → trim → nl2br → link.
$add('combo-all', $base + nf('x', 'title', 'string', [
  'alter_text' => TRUE,
  'text' => "<p>{{ x }} by\n{{ nid }}</p>",
  'strip_tags' => TRUE,
  'trim' => TRUE,
  'max_length' => 14,
  'ellipsis' => TRUE,
  'nl2br' => TRUE,
  'make_link' => TRUE,
  'path' => 'node/{{ nid }}',
  'link_class' => 'c',
]), [1, 5]);
$add('combo-tokens-chain', $base
  + nf('t2', 'title', 'string', ['strip_tags' => TRUE, 'make_link' => TRUE, 'path' => 'node/{{ nid }}'])
  + nf('x', 'nid', 'number_integer', $link('node/{{ nid }}', ['alt' => '{{ t2 }}', 'prefix' => '[{{ t2 }}] '])), [1, 5]);
$add('combo-body-link', $base + body('body', ['trim' => TRUE, 'max_length' => 20, 'html' => TRUE, 'make_link' => TRUE, 'path' => 'node/{{ nid }}', 'target' => '_self']), [1]);
// Entity links: the URL as text and absolute URLs.
$add('entity-link-url-text', $base
  + h('view_node', 'node', 'view_node', 'entity_link', ['output_url_as_text' => TRUE])
  + h('view_node_1', 'node', 'view_node', 'entity_link', ['output_url_as_text' => TRUE, 'absolute' => TRUE])
  + h('view_node_2', 'node', 'view_node', 'entity_link', ['absolute' => TRUE, 'text' => 'Open'])
  + h('edit_node', 'node', 'edit_node', 'entity_link_edit', ['output_url_as_text' => TRUE])
  + h('edit_node_1', 'node', 'edit_node', 'entity_link_edit', ['output_url_as_text' => TRUE, 'absolute' => TRUE])
  + h('delete_node', 'node', 'delete_node', 'entity_link_delete', ['absolute' => TRUE]), [1, 4]);

$yaml = Yaml::decode(file_get_contents('/tmp/views.view.rupal_plugins.yml'));
$switcher = \Drupal::service('account_switcher');
$switcher->switchTo(User::load(1));
$stack = \Drupal::requestStack();
$strip = function (array $fields): array {
  foreach ($fields as &$f) {
    unset($f['alter']);
  }
  return $fields;
};
$run = function (array $fields, array $nids) use ($yaml, $stack) {
  $request = Request::create('/rt-list');
  $request->setSession(\Drupal::request()->getSession() ?? new \Symfony\Component\HttpFoundation\Session\Session(new \Symfony\Component\HttpFoundation\Session\Storage\MockArraySessionStorage()));
  $stack->push($request);
  $values = $yaml;
  $values['display']['default']['display_options']['fields'] = $fields;
  $values['display']['default']['display_options']['filters'] = [
    'nid' => [
      'id' => 'nid', 'table' => 'node_field_data', 'field' => 'nid', 'relationship' => 'none',
      'plugin_id' => 'numeric', 'operator' => 'between', 'group' => 1, 'exposed' => FALSE,
      'value' => ['min' => '0', 'max' => '99', 'value' => ''],
    ],
  ];
  $view = \Drupal::service('views.executable')->get(\Drupal::entityTypeManager()->getStorage('view')->create($values));
  $view->setRequest($request);
  $view->setDisplay('default');
  $view->preExecute();
  $view->execute();
  $out = [];
  $alters = [];
  foreach ($view->field as $id => $handler) {
    $alters[$id] = $handler->options['alter'];
  }
  foreach ($view->result as $i => $row) {
    $nid = (int) $row->nid;
    if (!in_array($nid, $nids, TRUE)) {
      continue;
    }
    $view->row_index = $i;
    foreach ($view->field as $id => $handler) {
      try {
        $out[$nid][$id] = \Drupal::service('renderer')->executeInRenderContext(new RenderContext(), fn() => (string) $handler->advancedRender($row));
      }
      catch (\Throwable $e) {
        $out[$nid][$id] = 'EXCEPTION: ' . get_class($e) . ': ' . $e->getMessage();
      }
    }
  }
  $stack->pop();
  return [$out, $alters];
};

$out = [];
foreach ($cases as $case) {
  [$final, $alters] = $run($case['fields'], $case['nids']);
  [$raw] = $run($strip($case['fields']), $case['nids']);
  $rows = [];
  foreach ($final as $nid => $fields) {
    $row = ['nid' => $nid, 'fields' => []];
    foreach ($fields as $id => $html) {
      $row['fields'][] = ['id' => $id, 'raw' => $raw[$nid][$id], 'final' => $html];
    }
    $rows[] = $row;
  }
  $out[] = [
    'name' => $case['name'],
    'alter' => $alters,
    'options' => array_map(fn($f) => array_diff_key($f, ['alter' => 1]), $case['fields']),
    'rows' => $rows,
  ];
}
$switcher->switchBack();
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
