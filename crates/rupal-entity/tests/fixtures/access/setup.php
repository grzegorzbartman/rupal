<?php

/**
 * @file
 * Content for the access parity matrix on the access scratch site (a copy of
 * the save scratch snapshot): a role, users (one blocked), nodes of different
 * owners and states, terms, files, block content, menu links, a path alias.
 *
 * Usage: php setup.php sites/rupal-scratch-access
 */

use Drupal\block_content\Entity\BlockContent;
use Drupal\file\Entity\File;
use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\path_alias\Entity\PathAlias;
use Drupal\taxonomy\Entity\Term;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

require __DIR__ . '/boot.inc.php';
rupal_boot($argv[1]);

// The save scratch snapshot has only the article type.
if (!NodeType::load('page')) {
  NodeType::create(['type' => 'page', 'name' => 'Basic page', 'new_revision' => FALSE])->save();
}

$reviewer = Role::create(['id' => 'rupal_reviewer', 'label' => 'Reviewer']);
foreach ([
  'access content',
  'access user profiles',
  'view own unpublished content',
  'delete own files',
  'edit own page content',
  'delete own page content',
  'view all revisions',
  'edit terms in tags',
  'view user email addresses',
  'change own username',
] as $p) {
  $reviewer->grantPermission($p);
}
$reviewer->save();

$users = [];
foreach ([
  ['editor', 1, ['content_editor']],
  ['writer', 1, ['rupal_reviewer']],
  ['blocked', 0, ['content_editor']],
  ['plain', 1, []],
] as [$name, $status, $roles]) {
  $u = User::create(['name' => $name, 'mail' => "$name@example.com", 'status' => $status, 'roles' => $roles]);
  $u->save();
  $users[$name] = (int) $u->id();
}

foreach ([
  ['article', 'Editor published', $users['editor'], 1],
  ['article', 'Editor unpublished', $users['editor'], 0],
  ['page', 'Admin page', 1, 1],
  ['page', 'Writer unpublished page', $users['writer'], 0],
  ['article', 'Admin unpublished', 1, 0],
  ['page', 'Writer published page public', $users['writer'], 1],
] as [$type, $title, $uid, $status]) {
  Node::create(['type' => $type, 'title' => $title, 'uid' => $uid, 'status' => $status])->save();
}

Term::create(['vid' => 'tags', 'name' => 'Published tag', 'status' => 1])->save();
Term::create(['vid' => 'tags', 'name' => 'Unpublished tag', 'status' => 0])->save();

File::create(['uri' => 'public://access-editor.txt', 'uid' => $users['editor'], 'status' => 1])->save();
File::create(['uri' => 'temporary://access-writer.txt', 'uid' => $users['writer'], 'status' => 1])->save();

BlockContent::create(['type' => 'basic', 'info' => 'Reusable', 'reusable' => TRUE, 'status' => 1])->save();
BlockContent::create(['type' => 'basic', 'info' => 'Unpublished', 'reusable' => TRUE, 'status' => 0])->save();
BlockContent::create(['type' => 'basic', 'info' => 'Inline', 'reusable' => FALSE, 'status' => 1])->save();

MenuLinkContent::create(['title' => 'External', 'link' => ['uri' => 'https://example.com'], 'menu_name' => 'main'])->save();
MenuLinkContent::create(['title' => 'Internal', 'link' => ['uri' => 'internal:/node/1'], 'menu_name' => 'main'])->save();

PathAlias::create(['path' => '/node/1', 'alias' => '/first'])->save();

echo json_encode($users), "\n";
