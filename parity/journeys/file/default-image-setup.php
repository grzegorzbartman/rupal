<?php

/**
 * @file
 * Setup of the default image journey (default_image_journey.py) on a `standard` scratch site after
 * settings-setup.php (never rupal-ref):
 * `drush --uri=http://<site> php:script default-image-setup.php`.
 *
 * Two 40x30 PNG files with fixed UUIDs (`fallback.png`, `storage.png` in
 * `public://default_images`), the storage's `default_image` (storage.png,
 * alt "Storage default") and the field's (fallback.png, alt "Field
 * default"): the field's wins. `max_filesize` back to none. The article's
 * view display shows `field_image` with the `image` formatter without a
 * style. Rupal side: `crates/rupal-cli/tests/image_forms.rs`
 * `image_field_default_image_like_php` sets the same config.
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\Core\File\FileSystemInterface;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\file\Entity\File;

$dir = 'public://default_images';
\Drupal::service('file_system')->prepareDirectory($dir, FileSystemInterface::CREATE_DIRECTORY);
$files = [
  'fallback.png' => '3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a01',
  'storage.png' => '3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a02',
];
foreach ($files as $name => $uuid) {
  $image = imagecreatetruecolor(40, 30);
  imagepng($image, \Drupal::service('file_system')->realpath("$dir/$name"));
  File::create([
    'uuid' => $uuid,
    'uri' => "$dir/$name",
    'filename' => $name,
    'status' => 1,
    'uid' => 1,
  ])->save();
}
$default = fn(string $uuid, string $alt) => [
  'uuid' => $uuid,
  'alt' => $alt,
  'title' => '',
  'width' => 40,
  'height' => 30,
];
$storage = FieldStorageConfig::loadByName('node', 'field_image');
$storage->setSetting('default_image', $default($files['storage.png'], 'Storage default'))->save();
$field = FieldConfig::loadByName('node', 'article', 'field_image');
$field->setSetting('default_image', $default($files['fallback.png'], 'Field default'));
$field->setSetting('max_filesize', '');
$field->save();
EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
])
  ->setComponent('field_image', [
    'type' => 'image',
    'label' => 'hidden',
    'weight' => 1,
    'settings' => ['image_style' => '', 'image_link' => ''],
  ])
  ->save();
echo "default images set\n";
