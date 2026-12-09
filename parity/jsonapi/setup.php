<?php

/**
 * @file
 * JSON:API parity content on the scratch site.
 *
 * Run on the scratch site only (never on rupal-ref):
 *   ddev drush --uri=http://jsonapi-scratch php:script jsonapi-setup.php
 * Creates node types article/page, vocabulary tags, fields body/field_tags/
 * field_image, terms, users, a role, a file and nodes, all with fixed UUIDs.
 * The site has rupal_parity (fixed clock); created times are explicit.
 * Not idempotent: run it once after `site:install standard`.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Term;
use Drupal\taxonomy\Entity\Vocabulary;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));
\Drupal::configFactory()->getEditable('system.date')->set('timezone.default', 'Europe/Berlin')->save();

NodeType::create(['type' => 'article', 'name' => 'Article', 'uuid' => '0a000000-0000-4000-8000-000000000001'])->save();
NodeType::create(['type' => 'page', 'name' => 'Basic page', 'uuid' => '0a000000-0000-4000-8000-000000000002'])->save();
Vocabulary::create(['vid' => 'tags', 'name' => 'Tags', 'uuid' => '0b000000-0000-4000-8000-000000000001'])->save();

$fields = [
  'body' => ['type' => 'text_long', 'cardinality' => 1, 'settings' => [], 'bundles' => ['article', 'page']],
  'field_tags' => ['type' => 'entity_reference', 'cardinality' => -1, 'settings' => ['target_type' => 'taxonomy_term'], 'bundles' => ['article']],
  'field_image' => ['type' => 'image', 'cardinality' => 1, 'settings' => [], 'bundles' => ['article']],
];
foreach ($fields as $name => $def) {
  FieldStorageConfig::create([
    'field_name' => $name,
    'entity_type' => 'node',
    'type' => $def['type'],
    'cardinality' => $def['cardinality'],
    'settings' => $def['settings'],
  ])->save();
  foreach ($def['bundles'] as $bundle) {
    $settings = $name === 'field_tags'
      ? ['handler' => 'default:taxonomy_term', 'handler_settings' => ['target_bundles' => ['tags' => 'tags']]]
      : [];
    FieldConfig::create([
      'field_name' => $name,
      'entity_type' => 'node',
      'bundle' => $bundle,
      'label' => ucfirst(str_replace(['field_', '_'], ['', ' '], $name)),
      'settings' => $settings,
    ])->save();
  }
}

Role::create(['id' => 'editor', 'label' => 'Editor', 'uuid' => '0c000000-0000-4000-8000-000000000001'])
  ->grantPermission('access content')
  ->grantPermission('view own unpublished content')
  ->grantPermission('access user profiles')
  ->save();

$alice = User::create([
  'uuid' => '0d000000-0000-4000-8000-000000000002',
  'name' => 'alice',
  'mail' => 'alice@example.com',
  'pass' => 'alice',
  'status' => 1,
  'roles' => ['editor'],
  'created' => 1767000000,
  'timezone' => 'America/New_York',
]);
$alice->save();
$bob = User::create([
  'uuid' => '0d000000-0000-4000-8000-000000000003',
  'name' => 'bob',
  'mail' => 'bob@example.com',
  'status' => 0,
  'created' => 1767100000,
]);
$bob->save();

$terms = [];
foreach ([
  ['Rust', 0, NULL, 1, '<p>A <em>systems</em> language.</p>'],
  ['PHP', 1, NULL, 1, ''],
  ['Drupal', 2, NULL, 1, '<p>CMS</p>'],
  ['Cargo', 0, 'Rust', 1, ''],
  ['Hidden', 5, NULL, 0, ''],
] as $i => [$name, $weight, $parent, $status, $desc]) {
  $term = Term::create([
    'uuid' => sprintf('0e000000-0000-4000-8000-%012d', $i + 1),
    'vid' => 'tags',
    'name' => $name,
    'weight' => $weight,
    'status' => $status,
    'description' => ['value' => $desc, 'format' => 'basic_html'],
    'parent' => $parent ? [$terms[$parent]->id()] : [],
  ]);
  $term->save();
  $terms[$name] = $term;
}

$png = base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==');
$dir = 'public://jsonapi';
\Drupal::service('file_system')->prepareDirectory($dir, 1);
$uri = \Drupal::service('file_system')->saveData($png, 'public://jsonapi/pixel.png', \Drupal\Core\File\FileExists::Replace);
$file = File::create([
  'uuid' => '0f000000-0000-4000-8000-000000000001',
  'uri' => $uri,
  'filename' => 'pixel.png',
  'status' => 1,
  'uid' => 1,
]);
$file->save();

$nodes = [
  // title, type, uid, status, promote, sticky, created, tags, body, image, alias
  ['First article', 'article', 1, 1, 1, 0, 1767100000, ['Rust', 'PHP'], '<p>Hello <strong>JSON:API</strong></p><script>alert(1)</script>', TRUE, '/articles/first'],
  ['Second article', 'article', 2, 1, 1, 1, 1767200000, ['Drupal'], '<p>Second</p>', FALSE, NULL],
  ['Third article', 'article', 1, 1, 0, 0, 1767150000, [], '', FALSE, NULL],
  ['Fourth article', 'article', 2, 1, 1, 0, 1767050000, ['Rust', 'Cargo', 'Hidden'], '<p>Fourth &amp; more</p>', FALSE, NULL],
  ['Fifth article', 'article', 1, 1, 1, 0, 1767300000, ['PHP'], '<p>Fifth</p>', FALSE, NULL],
  ['Unpublished article', 'article', 2, 0, 0, 0, 1767250000, ['Rust'], '<p>Draft</p>', FALSE, NULL],
  ['About us', 'page', 1, 1, 0, 0, 1767010000, [], '<h2>About</h2><p>Page body</p>', FALSE, '/about'],
  ['Contact', 'page', 1, 1, 0, 0, 1767020000, [], '<p>Contact page</p>', FALSE, NULL],
];
foreach ($nodes as $i => [$title, $type, $uid, $status, $promote, $sticky, $created, $tags, $body, $image, $alias]) {
  $values = [
    'uuid' => sprintf('01000000-0000-4000-8000-%012d', $i + 1),
    'type' => $type,
    'title' => $title,
    'uid' => $uid,
    'status' => $status,
    'promote' => $promote,
    'sticky' => $sticky,
    'created' => $created,
    'changed' => $created + 60,
    'body' => $body === '' ? [] : ['value' => $body, 'format' => 'basic_html'],
  ];
  if ($type === 'article') {
    $values['field_tags'] = array_map(fn($t) => ['target_id' => $terms[$t]->id()], $tags);
    if ($image) {
      $values['field_image'] = ['target_id' => $file->id(), 'alt' => 'Pixel', 'title' => 'One pixel', 'width' => 1, 'height' => 1];
    }
  }
  if ($alias) {
    $values['path'] = ['alias' => $alias];
  }
  $node = Node::create($values);
  $node->save();
  if ($i === 0) {
    $node->setNewRevision(TRUE);
    $node->setRevisionLogMessage('Second revision');
    $node->body->value = '<p>Hello <strong>JSON:API</strong>, revision 2</p>';
    $node->save();
  }
}
echo "ok\n";
