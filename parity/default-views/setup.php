<?php

/**
 * @file
 * Scratch-site data of the default views parity (Phase 6.4):
 * an `article` type with an image field, the `editorial` workflow on it,
 * 12 articles (published, unpublished, drafts of published ones, promoted
 * and sticky), 13 files with file usage (one used 3 times, temporary
 * files), and the `promoted_content` view enabled (the front page `/node`
 * and `/rss.xml`). Fixed times (the `rupal_parity` clock does not reach
 * `created` of entities saved here). Idempotent: does nothing when the
 * first article exists.
 *
 * Run with Drush on the scratch site only: see scratch.sh.
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\views\Entity\View;
use Drupal\workflows\Entity\Workflow;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

if (!NodeType::load('article')) {
  NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
}
if (!FieldStorageConfig::loadByName('node', 'field_image')) {
  FieldStorageConfig::create(['field_name' => 'field_image', 'entity_type' => 'node', 'type' => 'image'])->save();
}
if (!FieldConfig::loadByName('node', 'article', 'field_image')) {
  FieldConfig::create(['field_name' => 'field_image', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Image'])->save();
}
(EntityFormDisplay::load('node.article.default') ?? EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]))->save();
(EntityViewDisplay::load('node.article.default') ?? EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]))->save();
(EntityViewDisplay::load('node.article.teaser') ?? EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'teaser',
  'status' => TRUE,
]))->save();

$workflow = Workflow::load('editorial');
if (!$workflow->getTypePlugin()->appliesToEntityTypeAndBundle('node', 'article')) {
  $workflow->getTypePlugin()->addEntityTypeAndBundle('node', 'article');
  $workflow->save();
}

$view = View::load('promoted_content');
if (!$view->status()) {
  $view->enable()->save();
}

if (Node::load(1)) {
  echo "data exists\n";
  return;
}

$t0 = 1796100000;
$dir = 'public://dv';
\Drupal::service('file_system')->prepareDirectory($dir, 1);
$files = [];
foreach (range(1, 13) as $i) {
  $ext = $i % 3 === 0 ? 'txt' : 'png';
  $uri = "$dir/file-$i.$ext";
  file_put_contents($uri, str_repeat('x', 100 * $i * $i));
  $file = File::create([
    'uri' => $uri,
    'filename' => $i === 5 ? 'Report <b>5</b> & more.png' : "file-$i.$ext",
    'filemime' => $ext === 'png' ? 'image/png' : 'text/plain',
    'status' => $i % 4 === 0 ? 0 : 1,
    'uid' => 1,
    'created' => $t0 + 100 * $i,
    'changed' => $t0 + 100 * $i + ($i % 5) * 7,
  ]);
  $file->save();
  // File::preSave() sets the size from the file.
  $files[$i] = $file;
}

$states = ['published', 'draft', 'published', 'archived', 'published', 'draft', 'published', 'published', 'draft', 'published', 'published', 'published'];
foreach (range(1, 12) as $i) {
  $node = Node::create([
    'type' => 'article',
    'title' => $i === 7 ? 'Café & <em>tea</em> article 7' : "Article $i",
    'uid' => 1,
    'created' => $t0 + 1000 * $i,
    'changed' => $t0 + 1000 * $i,
    'promote' => $i % 3 !== 0 ? 1 : 0,
    'sticky' => $i === 4 ? 1 : 0,
    'moderation_state' => $states[$i - 1],
  ]);
  if ($i <= 6) {
    $node->set('field_image', ['target_id' => $files[$i]->id(), 'alt' => "Alt $i"]);
  }
  $node->save();
  // Files 1 and 2 also on nodes 7 and 8 (usage count 2 and 3).
  if ($i === 7 || $i === 8) {
    \Drupal::service('file.usage')->add($files[1], 'file', 'node', $node->id());
  }
  if ($i === 8) {
    \Drupal::service('file.usage')->add($files[2], 'file', 'node', $node->id(), 2);
  }
}
// A pending draft of the published article 3 (the latest revision is a
// draft) and of article 5 in review.
foreach ([3 => 'draft', 5 => 'draft'] as $nid => $state) {
  $node = Node::load($nid);
  $node->setNewRevision(TRUE);
  $node->set('title', "Article $nid (new draft)");
  $node->set('moderation_state', $state);
  $node->setChangedTime($t0 + 50000 + $nid);
  $node->save();
}
echo "articles, files, usage, promoted_content enabled\n";
