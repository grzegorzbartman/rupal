<?php

/**
 * @file
 * Load/save parity (Phase 3 exit criterion): one PHP-created entity of each
 * core content entity type, with fixed UUIDs, on the `ls-scratch` site
 * (made by load_save.sh after ../save/setup.php and the comment_base,
 * document_media_type and basic_block_type recipes). Not idempotent: run once
 * on a fresh install.
 *
 * Usage: php content.php sites/ls-scratch
 */

use Drupal\block_content\Entity\BlockContent;
use Drupal\comment\Entity\Comment;
use Drupal\file\Entity\File;
use Drupal\media\Entity\Media;
use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\path_alias\Entity\PathAlias;
use Drupal\taxonomy\Entity\Term;
use Drupal\user\Entity\User;
use Drupal\workflows\Entity\Workflow;
use Drupal\workspaces\Entity\Workspace;

require __DIR__ . '/../save/boot.inc.php';
rupal_boot($argv[1]);

$u = fn(int $n) => sprintf('00000000-0000-4000-8000-%012d', $n);

if (!NodeType::load('page')) {
  NodeType::create(['type' => 'page', 'name' => 'Basic page'])->save();
}
$workflow = Workflow::create(['id' => 'ls_editorial', 'label' => 'LS editorial', 'type' => 'content_moderation']);
$workflow->getTypePlugin()->addEntityTypeAndBundle('node', 'page');
$workflow->save();

$term = Term::create(['vid' => 'tags', 'name' => 'LS term', 'uuid' => $u(1)]);
$term->save();
$user = User::create(['name' => 'ls-user', 'mail' => 'ls-user@example.com', 'status' => 1, 'uuid' => $u(2)]);
$user->save();
$image = \Drupal::entityTypeManager()->getStorage('file')->loadByProperties(['uri' => 'public://rupal-parity.png']);
$image = reset($image);
$article = Node::create([
  'type' => 'article',
  'title' => 'LS article',
  'uid' => 1,
  'body' => ['value' => '<p>LS body</p>', 'format' => 'basic_html'],
  'field_tags' => [['target_id' => $term->id()]],
  'field_image' => [['target_id' => $image->id(), 'alt' => 'LS alt', 'width' => 1, 'height' => 1]],
  'uuid' => $u(3),
]);
$article->save();
$page = Node::create(['type' => 'page', 'title' => 'LS page', 'uid' => 1, 'moderation_state' => 'draft', 'uuid' => $u(4)]);
$page->save();
Comment::create([
  'entity_type' => 'node',
  'entity_id' => $article->id(),
  'field_name' => 'comment',
  'comment_type' => 'comment',
  'subject' => 'LS comment',
  'comment_body' => ['value' => 'LS comment body', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'uuid' => $u(5),
])->save();
$doc = File::create([
  'uri' => 'public://ls-doc.txt',
  'filename' => 'ls-doc.txt',
  'filemime' => 'text/plain',
  'filesize' => 12,
  'status' => 1,
  'uid' => 1,
  'uuid' => $u(6),
]);
$doc->save();
Media::create([
  'bundle' => 'document',
  'name' => 'LS media',
  'uid' => 1,
  'field_media_document' => [['target_id' => $doc->id()]],
  'uuid' => $u(7),
])->save();
BlockContent::create([
  'type' => 'basic',
  'info' => 'LS block',
  'body' => ['value' => '<p>LS block body</p>', 'format' => 'basic_html'],
  'uuid' => $u(8),
])->save();
MenuLinkContent::create([
  'title' => 'LS link',
  'link' => ['uri' => 'internal:/node/' . $article->id()],
  'menu_name' => 'main',
  'uuid' => $u(9),
])->save();
PathAlias::create(['path' => '/node/' . $article->id(), 'alias' => '/ls-article', 'uuid' => $u(10)])->save();
Workspace::create(['id' => 'ls_stage', 'label' => 'LS Stage', 'uuid' => $u(11)])->save();

echo json_encode(['ok' => TRUE, 'article' => (int) $article->id(), 'page' => (int) $page->id()]), "\n";
