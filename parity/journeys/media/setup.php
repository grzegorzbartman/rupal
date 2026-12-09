<?php

/**
 * @file
 * Media scratch site setup: an article type with a media reference
 * field `field_media` (image and document media, media library widget,
 * rendered entity formatter), two image media, one document media and a
 * node that references them. Idempotent. Run on the scratch site only:
 * drush --uri=http://media-scratch php:script setup.php
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;
use Drupal\media\Entity\Media;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

if (!NodeType::load('article')) {
  NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
}
if (!FieldStorageConfig::loadByName('node', 'field_media')) {
  FieldStorageConfig::create([
    'field_name' => 'field_media',
    'entity_type' => 'node',
    'type' => 'entity_reference',
    'cardinality' => -1,
    'settings' => ['target_type' => 'media'],
  ])->save();
}
if (!FieldConfig::loadByName('node', 'article', 'field_media')) {
  FieldConfig::create([
    'field_name' => 'field_media',
    'entity_type' => 'node',
    'bundle' => 'article',
    'label' => 'Media',
    'settings' => [
      'handler' => 'default:media',
      'handler_settings' => [
        'target_bundles' => ['image' => 'image', 'document' => 'document'],
        'sort' => ['field' => '_none', 'direction' => 'ASC'],
        'auto_create' => FALSE,
        'auto_create_bundle' => 'image',
      ],
    ],
  ])->save();
}
$form = EntityFormDisplay::load('node.article.default') ?? EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]);
$form->setComponent('title', ['type' => 'string_textfield', 'weight' => -5])
  ->setComponent('field_media', ['type' => 'media_library_widget', 'weight' => 1, 'settings' => ['media_types' => []]])
  ->save();
$view = EntityViewDisplay::load('node.article.default') ?? EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]);
$view->setComponent('field_media', [
  'type' => 'entity_reference_entity_view',
  'label' => 'above',
  'weight' => 1,
  'settings' => ['view_mode' => 'default', 'link' => FALSE],
])->setComponent('links', ['weight' => 100])->save();

$dir = 'public://media-scratch';
\Drupal::service('file_system')->prepareDirectory($dir, 1);
$png = file_get_contents(DRUPAL_ROOT . '/core/tests/fixtures/files/image-test.png');
$made = [];
foreach (['one' => 'Red pixel', 'two' => 'Blue pixel'] as $key => $name) {
  $existing = \Drupal::entityTypeManager()->getStorage('media')->loadByProperties(['name' => $name]);
  if ($existing) {
    $made[$key] = reset($existing);
    continue;
  }
  $uri = "$dir/$key.png";
  file_put_contents($uri, $png);
  $file = File::create(['uri' => $uri, 'filename' => "$key.png", 'status' => 1, 'uid' => 1]);
  $file->save();
  $media = Media::create([
    'bundle' => 'image',
    'name' => $name,
    'uid' => 1,
    'field_media_image' => ['target_id' => $file->id(), 'alt' => "$name alt"],
  ]);
  $media->save();
  $made[$key] = $media;
}
$existing = \Drupal::entityTypeManager()->getStorage('media')->loadByProperties(['name' => 'Notes']);
if ($existing) {
  $made['doc'] = reset($existing);
}
else {
  $uri = "$dir/notes.txt";
  file_put_contents($uri, "Media scratch notes.\n");
  $file = File::create(['uri' => $uri, 'filename' => 'notes.txt', 'status' => 1, 'uid' => 1]);
  $file->save();
  $media = Media::create([
    'bundle' => 'document',
    'name' => 'Notes',
    'uid' => 1,
    'field_media_document' => ['target_id' => $file->id(), 'display' => 1, 'description' => ''],
  ]);
  $media->save();
  $made['doc'] = $media;
}
$nodes = \Drupal::entityTypeManager()->getStorage('node')->loadByProperties(['title' => 'Media node']);
if (!$nodes) {
  Node::create([
    'type' => 'article',
    'title' => 'Media node',
    'uid' => 1,
    'status' => 1,
    'field_media' => [
      ['target_id' => $made['one']->id()],
      ['target_id' => $made['doc']->id()],
      ['target_id' => $made['two']->id()],
    ],
  ])->save();
}
$out = [];
foreach ($made as $k => $m) {
  $out[$k] = (int) $m->id();
}
$out['node'] = (int) array_key_first(\Drupal::entityTypeManager()->getStorage('node')->loadByProperties(['title' => 'Media node']));
echo json_encode($out), "\n";
