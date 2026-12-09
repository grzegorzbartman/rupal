<?php

/**
 * @file
 * Data of the views plugins scratch site: the `article`
 * and `page` types (created when the profile has none), a `tags`
 * vocabulary with a hierarchy (Rust > Async, Rust > Web, PHP), the
 * `field_tags` reference on articles, the roles `editor` and `writer`,
 * three users (an editor, a blocked writer, a plain user), 16 nodes by
 * the four users over two years (fixed `created`/`changed`, promoted,
 * sticky, unpublished ones; tags on the articles). Idempotent: does
 * nothing when node 1 exists. Run with Drush on the scratch site only:
 * see scratch.sh.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\taxonomy\Entity\Term;
use Drupal\taxonomy\Entity\Vocabulary;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

foreach (['article' => 'Article', 'page' => 'Basic page'] as $type => $name) {
  if (!NodeType::load($type)) {
    NodeType::create(['type' => $type, 'name' => $name])->save();
  }
}
if (!Vocabulary::load('tags')) {
  Vocabulary::create(['vid' => 'tags', 'name' => 'Tags'])->save();
}
if (!FieldStorageConfig::loadByName('node', 'field_tags')) {
  FieldStorageConfig::create([
    'field_name' => 'field_tags',
    'entity_type' => 'node',
    'type' => 'entity_reference',
    'cardinality' => -1,
    'settings' => ['target_type' => 'taxonomy_term'],
  ])->save();
}
if (!FieldConfig::loadByName('node', 'article', 'field_tags')) {
  FieldConfig::create([
    'field_name' => 'field_tags',
    'entity_type' => 'node',
    'bundle' => 'article',
    'label' => 'Tags',
    'settings' => ['handler' => 'default:taxonomy_term', 'handler_settings' => ['target_bundles' => ['tags' => 'tags']]],
  ])->save();
}
// generic entity fields on articles (a body, an integer
// and a boolean field).
foreach ([
  'body' => ['text_long', 'Body', []],
  'field_rating' => ['integer', 'Rating', ['settings' => ['prefix' => '', 'suffix' => ' pts']]],
  'field_featured' => ['boolean', 'Featured', ['settings' => ['on_label' => 'Featured', 'off_label' => 'Regular']]],
] as $name => [$type, $label, $extra]) {
  if (!FieldStorageConfig::loadByName('node', $name)) {
    FieldStorageConfig::create(['field_name' => $name, 'entity_type' => 'node', 'type' => $type])->save();
  }
  if (!FieldConfig::loadByName('node', 'article', $name)) {
    FieldConfig::create($extra + ['field_name' => $name, 'entity_type' => 'node', 'bundle' => 'article', 'label' => $label])->save();
  }
}
foreach (['editor' => 'Editor', 'writer' => 'Writer'] as $rid => $label) {
  if (!Role::load($rid)) {
    Role::create(['id' => $rid, 'label' => $label])->save();
  }
}
Role::load('editor')->grantPermission('access content overview')->save();

if (Node::load(1)) {
  echo "data exists\n";
  return;
}

// 2026-01-01 00:00:00 UTC.
$t0 = 1767225600;
$users = [1 => User::load(1)];
foreach ([2 => ['editor1', 'editor', 1], 3 => ['writer2', 'writer', 0], 4 => ['plain3', NULL, 1]] as $uid => [$name, $role, $status]) {
  $u = User::create([
    'name' => $name,
    'mail' => "$name@example.com",
    'pass' => 'x',
    'status' => $status,
    'created' => $t0 - 86400 * $uid,
    'access' => $uid === 4 ? 0 : $t0 + 3600 * $uid,
    'login' => $t0 + 3600 * $uid,
  ]);
  if ($role) {
    $u->addRole($role);
  }
  $u->save();
  $users[$uid] = $u;
}

$terms = [];
foreach ([1 => ['Rust', 0], 2 => ['Async', 1], 3 => ['Web', 1], 4 => ['PHP', 0], 5 => ['Café & <b>bar</b>', 0]] as $i => [$name, $parent]) {
  $term = Term::create([
    'vid' => 'tags',
    'name' => $name,
    'weight' => $i,
    'parent' => $parent ? [$terms[$parent]->id()] : [],
    'changed' => $t0,
  ]);
  $term->save();
  $terms[$i] = $term;
}

// Created times over two years: days, weeks and months apart (the date
// arguments and the date filter).
$offsets = [0, 3600, 86400, 86400 * 7, 86400 * 31, 86400 * 45, 86400 * 90, 86400 * 200, 86400 * 365, 86400 * 400, -86400 * 10, -86400 * 100, -86400 * 380, 86400 * 2 + 7200, 86400 * 60, 86400 * 500];
foreach (range(1, 16) as $i) {
  $type = $i % 4 === 0 ? 'page' : 'article';
  $created = $t0 + $offsets[$i - 1];
  $values = [
    'type' => $type,
    'title' => match ($i) {
      5 => 'Café & <em>tea</em> 5',
      9 => 'Zebra 9',
      default => ($type === 'page' ? 'Page ' : 'Article ') . $i,
    },
    'uid' => [1, 2, 3, 4][$i % 4],
    'created' => $created,
    'changed' => $created + 600 * $i,
    'status' => in_array($i, [6, 11], TRUE) ? 0 : 1,
    'promote' => $i % 3 !== 0 ? 1 : 0,
    'sticky' => in_array($i, [2, 7], TRUE) ? 1 : 0,
  ];
  // a body on some nodes (generic entity fields).
  if ($i % 3 === 1 && $type === 'article') {
    $values['body'] = ['value' => "<p>Body of node $i with <strong>bold</strong> text.</p>", 'format' => 'basic_html'];
  }
  if ($type === 'article') {
    $values['field_rating'] = $i % 4 === 2 ? [] : [['value' => $i * 250]];
    $values['field_featured'] = [['value' => (int) ($i % 3 === 0)]];
    $tags = [];
    if ($i % 2 === 1) {
      $tags[] = $terms[1]->id();
    }
    if ($i % 3 === 0) {
      $tags[] = $terms[2]->id();
    }
    if ($i % 5 === 0) {
      $tags[] = $terms[4]->id();
    }
    if ($i === 7) {
      $tags[] = $terms[5]->id();
      $tags[] = $terms[3]->id();
    }
    $values['field_tags'] = array_map(fn($t) => ['target_id' => $t], $tags);
  }
  Node::create($values)->save();
}
echo "users, terms, nodes\n";
