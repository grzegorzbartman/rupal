<?php

/**
 * @file
 * The user picture of the image journey.
 *
 * `drush php:script` with IMG_MODE=setup (copies /var/www/html/img-picture.png
 * to public://pictures/2026-01/img-picture.png, a permanent File, user 1's
 * user_picture) or IMG_MODE=remove (user 1 without a picture, the File and its
 * derivatives deleted through the entity API). Prints the fid.
 */

use Drupal\Core\File\FileExists;
use Drupal\file\Entity\File;
use Drupal\user\Entity\User;

$uri = 'public://pictures/2026-01/img-picture.png';
$mode = getenv('IMG_MODE');
if ($mode === 'setup') {
  $dir = 'public://pictures/2026-01';
  \Drupal::service('file_system')->prepareDirectory($dir, 1);
  \Drupal::service('file_system')->copy('/var/www/html/img-picture.png', $uri, FileExists::Error);
  $file = File::create(['uri' => $uri, 'uid' => 1, 'status' => 1, 'filename' => 'img-picture.png']);
  $file->save();
  $user = User::load(1);
  $user->set('user_picture', ['target_id' => $file->id()]);
  $user->save();
  echo $file->id(), "\n";
}
elseif ($mode === 'urls') {
  // The thumbnail URLs (root-relative) of the picture and of a missing source.
  $style = \Drupal\image\Entity\ImageStyle::load('thumbnail');
  $rel = fn($u) => preg_replace('|^https?://[^/]+|', '', $u);
  echo json_encode([
    'valid' => $rel($style->buildUrl($uri)),
    'missing' => $rel($style->buildUrl('public://pictures/2026-01/img-missing.png')),
    'derivative' => $style->buildUri($uri),
  ], JSON_UNESCAPED_SLASHES), "\n";
}
elseif ($mode === 'remove') {
  $user = User::load(1);
  $user->set('user_picture', []);
  $user->save();
  foreach (\Drupal::entityTypeManager()->getStorage('file')->loadByProperties(['uri' => $uri]) as $file) {
    echo $file->id(), "\n";
    $file->delete();
  }
}
