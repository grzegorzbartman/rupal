<?php

/**
 * @file
 * The page on a views plugins scratch
 * site (scratch.sh up; never the shared `db`): saves the view `rupal_rt`
 * (page `/rt-page`, a table of node fields with the rewrite options
 * `make_link`, `trim`, `strip_tags`, `nl2br`, `trim_whitespace`, the "more"
 * link and the entity links' `output_url_as_text`/`absolute`).
 * `render_text_page.sh` compares the cells of PHP's and Rupal's page.
 */

use Drupal\views\Entity\View;

function h(string $id, string $table, string $field, string $plugin, array $extra = []): array {
  return [$id => $extra + ['id' => $id, 'table' => $table, 'field' => $field, 'relationship' => 'none', 'plugin_id' => $plugin, 'label' => $id]];
}

function nf(string $id, string $field, string $type, array $alter = []): array {
  $settings = match ($type) {
    'number_integer' => ['thousand_separator' => '', 'prefix_suffix' => TRUE],
    'string' => ['link_to_entity' => FALSE],
    default => [],
  };
  return h($id, $field === 'body' ? 'node__body' : 'node_field_data', $field, 'field', [
    'entity_type' => 'node',
    'entity_field' => $field,
    'type' => $type,
    'settings' => $settings,
    'alter' => $alter,
  ]);
}

$fields = nf('nid', 'nid', 'number_integer')
  + nf('title', 'title', 'string')
  + nf('x1', 'title', 'string', [
    'make_link' => TRUE,
    'path' => 'node/{{ nid }}',
    'link_class' => 'my-link n-{{ nid }}',
    'alt' => 'Go to {{ title }}',
    'rel' => 'nofollow',
    'target' => '_blank',
    'prefix' => '<em>Pre</em> {{ nid }}: ',
    'suffix' => ' <b>suf</b>',
  ])
  + nf('x2', 'title', 'string', ['make_link' => TRUE, 'path' => 'node/{{ nid }}?a=b&c=%c#top', 'absolute' => TRUE])
  + nf('x3', 'nid', 'number_integer', ['make_link' => TRUE, 'path' => 'example.com/n/{{ nid }}', 'external' => TRUE])
  + nf('body', 'body', 'text_default', ['strip_tags' => TRUE, 'trim' => TRUE, 'max_length' => 15, 'word_boundary' => TRUE, 'ellipsis' => TRUE, 'more_link' => TRUE, 'more_link_text' => 'Read {{ nid }}', 'more_link_path' => 'node/{{ nid }}'])
  + nf('body_1', 'body', 'text_default', ['trim' => TRUE, 'max_length' => 24, 'html' => TRUE, 'strip_tags' => TRUE, 'preserve_tags' => '<strong>'])
  + nf('x4', 'title', 'string', ['alter_text' => TRUE, 'text' => "Line {{ x4 }}\nSecond", 'nl2br' => TRUE])
  + nf('x5', 'title', 'string', [
    'alter_text' => TRUE,
    'text' => "<p>{{ x5 }} by\n{{ nid }}</p>",
    'strip_tags' => TRUE,
    'trim' => TRUE,
    'max_length' => 14,
    'ellipsis' => TRUE,
    'nl2br' => TRUE,
    'make_link' => TRUE,
    'path' => 'node/{{ nid }}',
    'link_class' => 'c',
  ])
  + nf('x6', 'nid', 'number_integer', ['alter_text' => TRUE, 'text' => '  [{{ x6 }}] ', 'trim_whitespace' => TRUE])
  + h('view_node', 'node', 'view_node', 'entity_link', ['output_url_as_text' => TRUE, 'absolute' => TRUE])
  + h('edit_node', 'node', 'edit_node', 'entity_link_edit', ['output_url_as_text' => TRUE])
  + h('delete_node', 'node', 'delete_node', 'entity_link_delete', ['absolute' => TRUE]);

if ($existing = View::load('rupal_rt')) {
  $existing->delete();
}
View::create([
  'id' => 'rupal_rt',
  'label' => 'Rupal rewrite',
  'module' => 'views',
  'base_table' => 'node_field_data',
  'base_field' => 'nid',
  'display' => [
    'default' => [
      'id' => 'default',
      'display_plugin' => 'default',
      'display_title' => 'Default',
      'position' => 0,
      'display_options' => [
        'title' => 'Rewrite',
        'fields' => $fields,
        'pager' => ['type' => 'some', 'options' => ['items_per_page' => 8, 'offset' => 0]],
        'exposed_form' => ['type' => 'basic', 'options' => ['submit_button' => 'Apply']],
        'access' => ['type' => 'perm', 'options' => ['perm' => 'access content']],
        'cache' => ['type' => 'none', 'options' => []],
        'sorts' => h('nid', 'node_field_data', 'nid', 'standard', ['order' => 'ASC']),
        'filters' => h('status', 'node_field_data', 'status', 'boolean', ['operator' => '=', 'value' => '1', 'group' => 1, 'exposed' => FALSE]),
        'style' => ['type' => 'table', 'options' => ['default' => '', 'info' => []]],
        'row' => ['type' => 'fields'],
      ],
    ],
    'page_1' => [
      'id' => 'page_1',
      'display_plugin' => 'page',
      'display_title' => 'Page',
      'position' => 1,
      'display_options' => ['path' => 'rt-page'],
    ],
  ],
])->save();
print "saved rupal_rt\n";
