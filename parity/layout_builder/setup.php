<?php

/**
 * @file
 * Layout Builder parity content on the scratch site.
 *
 * Run on the scratch site only (never on rupal-ref), after
 * `drush site:install standard --sites-subdir=lb-scratch` and
 * `drush --uri=http://lb-scratch en layout_builder layout_discovery rupal_parity`:
 *   ddev drush --uri=http://lb-scratch php:script lb-setup.php
 * Creates the article type (body, default display with Layout Builder and
 * per-node overrides), the page type (Layout Builder defaults: a two-column
 * section added to the generated one), a reusable basic block, node 1 (an
 * article with an override: a two-column section with field blocks and the
 * links extra field block, a one-column section with an inline block and
 * the reusable block), node 2 (an article without override) and node 3
 * (a page). Not idempotent. Component UUIDs are fixed.
 */

use Drupal\block_content\Entity\BlockContent;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\layout_builder\Section;
use Drupal\layout_builder\SectionComponent;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

foreach (['article' => 'Article', 'page' => 'Basic page'] as $type => $name) {
  NodeType::create(['type' => $type, 'name' => $name])->save();
}
FieldStorageConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'type' => 'text_long',
])->save();
foreach (['article', 'page'] as $type) {
  FieldConfig::create([
    'field_name' => 'body',
    'entity_type' => 'node',
    'bundle' => $type,
    'label' => 'Body',
  ])->save();
  EntityViewDisplay::create([
    'targetEntityType' => 'node',
    'bundle' => $type,
    'mode' => 'default',
    'status' => TRUE,
  ])
    ->setComponent('body', [
      'type' => 'text_default',
      'label' => 'hidden',
      'settings' => [],
      'weight' => 0,
      'region' => 'content',
    ])
    ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
    ->save();
}

// Article: Layout Builder with overrides (adds the layout_builder__layout field).
$display = EntityViewDisplay::load('node.article.default');
$display->enableLayoutBuilder()->setOverridable()->save();

// Page: Layout Builder defaults, plus a two-column section.
$display = EntityViewDisplay::load('node.page.default');
$display->enableLayoutBuilder()->save();
$display = EntityViewDisplay::load('node.page.default');
$display->appendSection(new Section('layout_twocol_section', [
  'label' => 'Page columns',
  'column_widths' => '50-50',
], [
  new SectionComponent('8a1d1b5e-0d6a-4c39-9a8a-5f1f0c6a0001', 'first', [
    'id' => 'field_block:node:page:created',
    'label' => 'Authored on',
    'label_display' => '0',
    'provider' => 'layout_builder',
    'context_mapping' => ['entity' => 'layout_builder.entity', 'view_mode' => 'view_mode'],
    'formatter' => [
      'type' => 'timestamp',
      'label' => 'above',
      'settings' => [],
      'third_party_settings' => [],
    ],
  ]),
  new SectionComponent('8a1d1b5e-0d6a-4c39-9a8a-5f1f0c6a0002', 'second', [
    'id' => 'system_powered_by_block',
    'label' => 'Powered by Drupal',
    'label_display' => 'visible',
    'provider' => 'system',
  ]),
]));
$display->save();

$reusable = BlockContent::create([
  'type' => 'basic',
  'info' => 'Reusable promo',
  'uuid' => '5b9b7c2e-3f0e-4b8e-8f61-7d0b8a0c0001',
  'body' => ['value' => '<p>A reusable block body.</p>', 'format' => 'basic_html'],
  'reusable' => TRUE,
]);
$reusable->save();

$node = Node::create([
  'type' => 'article',
  'title' => 'Layout override',
  'body' => ['value' => '<p>Article body text.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 1,
  'created' => 1767225600,
  'changed' => 1767225600,
]);
$inline = BlockContent::create([
  'type' => 'basic',
  'info' => 'Inline note',
  'body' => ['value' => '<p>An inline block body.</p>', 'format' => 'basic_html'],
  'reusable' => FALSE,
]);
$sections = [
  new Section('layout_twocol_section', [
    'label' => 'Top',
    'column_widths' => '67-33',
  ], [
    new SectionComponent('c0a1e2f3-0000-4000-8000-000000000001', 'first', [
      'id' => 'field_block:node:article:body',
      'label' => 'Body',
      'label_display' => '0',
      'provider' => 'layout_builder',
      'context_mapping' => ['entity' => 'layout_builder.entity', 'view_mode' => 'view_mode'],
      'formatter' => [
        'type' => 'text_default',
        'label' => 'hidden',
        'settings' => [],
        'third_party_settings' => [],
      ],
    ]),
    new SectionComponent('c0a1e2f3-0000-4000-8000-000000000002', 'second', [
      'id' => 'field_block:node:article:uid',
      'label' => 'Authored by',
      'label_display' => 'visible',
      'provider' => 'layout_builder',
      'context_mapping' => ['entity' => 'layout_builder.entity', 'view_mode' => 'view_mode'],
      'formatter' => [
        'type' => 'author',
        'label' => 'inline',
        'settings' => [],
        'third_party_settings' => [],
      ],
    ]),
    new SectionComponent('c0a1e2f3-0000-4000-8000-000000000003', 'second', [
      'id' => 'extra_field_block:node:article:links',
      'label' => 'Links',
      'label_display' => '0',
      'provider' => 'layout_builder',
      'context_mapping' => ['entity' => 'layout_builder.entity'],
    ]),
  ], ['rupal_test' => ['note' => 'third party']]),
  new Section('layout_onecol', ['label' => ''], [
    new SectionComponent('c0a1e2f3-0000-4000-8000-000000000004', 'content', [
      'id' => 'inline_block:basic',
      'label' => 'Inline note',
      'label_display' => 'visible',
      'provider' => 'layout_builder',
      'view_mode' => 'full',
      'block_revision_id' => NULL,
      'block_serialized' => serialize($inline),
      'context_mapping' => [],
    ]),
    new SectionComponent('c0a1e2f3-0000-4000-8000-000000000005', 'content', [
      'id' => 'block_content:' . $reusable->uuid(),
      'label' => 'Reusable promo',
      'label_display' => 'visible',
      'provider' => 'block_content',
      'status' => TRUE,
      'info' => '',
      'view_mode' => 'full',
      'context_mapping' => [],
    ]),
  ]),
];
$node->set('layout_builder__layout', $sections);
$node->save();

Node::create([
  'type' => 'article',
  'title' => 'Layout default article',
  'body' => ['value' => '<p>Second article body.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 1,
  'created' => 1767225700,
  'changed' => 1767225700,
])->save();

Node::create([
  'type' => 'page',
  'title' => 'Layout page',
  'body' => ['value' => '<p>Page body text.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 0,
  'created' => 1767225800,
  'changed' => 1767225800,
])->save();
