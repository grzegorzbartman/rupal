<?php

/**
 * @file
 * Media journey helper: creates one image media item with its own
 * file (`journey-<tag>.png`) and prints `{"mid": .., "fid": ..}`. Run on the
 * media scratch site: drush --uri=http://media-scratch php:script create.php -- <tag>
 */

use Drupal\file\Entity\File;
use Drupal\media\Entity\Media;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));
$tag = $extra[0] ?? 'x';
$dir = 'public://media-scratch';
\Drupal::service('file_system')->prepareDirectory($dir, 1);
$uri = "$dir/journey-$tag.png";
file_put_contents($uri, file_get_contents(DRUPAL_ROOT . '/core/tests/fixtures/files/image-test.png'));
$file = File::create(['uri' => $uri, 'filename' => "journey-$tag.png", 'status' => 1, 'uid' => 1]);
$file->save();
$media = Media::create([
  'bundle' => 'image',
  'name' => "Journey $tag",
  'uid' => 1,
  'field_media_image' => ['target_id' => $file->id(), 'alt' => "Journey $tag alt"],
]);
$media->save();
echo json_encode(['mid' => (int) $media->id(), 'fid' => (int) $file->id()]), "\n";
