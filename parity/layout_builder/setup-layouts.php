<?php

/**
 * @file
 * More Layout Builder parity content, after setup.php.
 *
 * Node 4: an article whose override uses every core layout (the five of
 * layout_discovery and the three section layouts of layout_builder) with
 * blocks in several regions, a hidden-label inline block reference to a
 * reusable block that does not exist, and a system block. Node 5: an article
 * with an empty body (its body field block is not shown).
 *   ddev drush --uri=http://lb-scratch php:script lb-setup-layouts.php
 */

use Drupal\layout_builder\Section;
use Drupal\layout_builder\SectionComponent;
use Drupal\node\Entity\Node;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

$n = 0;
$component = function (string $region, array $configuration) use (&$n) {
  $n++;
  return new SectionComponent(sprintf('d0a1e2f3-0000-4000-8000-%012d', $n), $region, $configuration);
};
$body = fn(string $label = 'above') => [
  'id' => 'field_block:node:article:body',
  'label' => 'Body',
  'label_display' => 'visible',
  'provider' => 'layout_builder',
  'context_mapping' => ['entity' => 'layout_builder.entity', 'view_mode' => 'view_mode'],
  'formatter' => [
    'type' => 'text_default',
    'label' => $label,
    'settings' => [],
    'third_party_settings' => [],
  ],
];
$title = [
  'id' => 'field_block:node:article:title',
  'label' => 'Title',
  'label_display' => '0',
  'provider' => 'layout_builder',
  'context_mapping' => ['entity' => 'layout_builder.entity', 'view_mode' => 'view_mode'],
  'formatter' => [
    'type' => 'string',
    'label' => 'hidden',
    'settings' => ['link_to_entity' => TRUE],
    'third_party_settings' => [],
  ],
];
$powered = [
  'id' => 'system_powered_by_block',
  'label' => 'Powered',
  'label_display' => '0',
  'provider' => 'system',
];
$missing = [
  'id' => 'block_content:00000000-0000-4000-8000-00000000dead',
  'label' => 'Missing block',
  'label_display' => 'visible',
  'provider' => 'block_content',
  'status' => TRUE,
  'info' => '',
  'view_mode' => 'full',
  'context_mapping' => [],
];

$sections = [
  new Section('layout_onecol', ['label' => 'One'], [
    $component('content', $title),
    $component('content', $missing),
  ]),
  new Section('layout_twocol', ['label' => ''], [
    $component('top', $powered),
    $component('second', $body('inline')),
    $component('bottom', $powered),
  ]),
  new Section('layout_twocol_bricks', [], [
    $component('first_above', $powered),
    $component('middle', $body('hidden')),
    $component('second_below', $powered),
  ]),
  new Section('layout_threecol_25_50_25', ['label' => 'Three A'], [
    $component('first', $powered),
    $component('third', $title),
  ]),
  new Section('layout_threecol_33_34_33', ['label' => 'Three B'], [
    $component('second', $powered),
    $component('bottom', $title),
  ]),
  new Section('layout_threecol_section', ['label' => 'Three C', 'column_widths' => '33-34-33'], [
    $component('first', $powered),
    $component('third', $body()),
  ]),
  new Section('layout_fourcol_section', ['label' => 'Four'], [
    $component('first', $powered),
    $component('fourth', $title),
  ]),
  new Section('layout_twocol_section', ['label' => 'Two', 'column_widths' => '25-75'], [
    $component('second', $powered),
  ]),
];

$node = Node::create([
  'type' => 'article',
  'title' => 'All layouts',
  'body' => ['value' => '<p>All layouts body.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'created' => 1767225900,
  'changed' => 1767225900,
]);
$node->set('layout_builder__layout', $sections);
$node->save();

$empty = Node::create([
  'type' => 'article',
  'title' => 'Empty body',
  'uid' => 1,
  'status' => 1,
  'created' => 1767226000,
  'changed' => 1767226000,
]);
$empty->set('layout_builder__layout', [
  new Section('layout_onecol', ['label' => ''], [
    $component('content', $body()),
    $component('content', $title),
  ]),
]);
$empty->save();
