<?php

/**
 * @file
 * Private files attached to nodes, for the parity of `/system/files/...`:
 * run after import_setup.php on a scratch site with
 * `file_private_path` (never on rupal-ref):
 *   drush --uri=http://<site> php:script import_setup_private.php
 *
 * Adds a private file field `field_attachment` to articles (not shown in the
 * view display, so the node pages do not change), attaches
 * `private://imp/attachment.txt` to node 1 (published) and
 * `private://imp/draft.txt` to node 3 (unpublished), and adds a private PNG
 * `private://imp/pixel.png` attached to node 1 too (image style derivatives
 * under `/system/files/styles/...`). Not idempotent.
 */

use Drupal\Core\File\FileSystemInterface;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\node\Entity\Node;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

FieldStorageConfig::create([
  'field_name' => 'field_attachment',
  'entity_type' => 'node',
  'type' => 'file',
  'cardinality' => -1,
  'settings' => ['uri_scheme' => 'private'],
])->save();
FieldConfig::create([
  'field_name' => 'field_attachment',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Attachment',
  'settings' => ['file_extensions' => 'txt png'],
])->save();

$fs = \Drupal::service('file_system');
$private = 'private://imp';
$fs->prepareDirectory($private, FileSystemInterface::CREATE_DIRECTORY);
$files = [];
foreach ([
  'attachment.txt' => "Attached to a published node: Été.\n",
  'draft.txt' => "Attached to an unpublished node.\n",
  'pixel.png' => base64_decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='),
] as $name => $bytes) {
  file_put_contents("$private/$name", $bytes);
  $file = File::create(['uri' => "$private/$name", 'uid' => 1, 'status' => 1]);
  $file->save();
  $files[$name] = $file->id();
}

$node = Node::load(1);
$node->set('field_attachment', [['target_id' => $files['attachment.txt']], ['target_id' => $files['pixel.png']]]);
$node->save();
$draft = Node::load(3);
$draft->set('field_attachment', [['target_id' => $files['draft.txt']]]);
$draft->save();
echo "private attachments created\n";
