<?php

/**
 * @file
 * Setup of the widget settings journey (settings_journey.py) on a scratch site of `standard` (never rupal-ref):
 * `drush --uri=http://<site> php:script settings-setup.php`.
 *
 * Drupal 12's `standard` has no content type: this adds `article` with the
 * image field `field_image` (max_filesize 1 KB, alt field required, title
 * field on) and its form display (title, field_image with `image_image`).
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\NodeType;

NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
FieldStorageConfig::create([
  'field_name' => 'field_image',
  'entity_type' => 'node',
  'type' => 'image',
  'cardinality' => 1,
])->save();
FieldConfig::create([
  'field_name' => 'field_image',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Image',
  'settings' => [
    'file_directory' => '[date:custom:Y]-[date:custom:m]',
    'file_extensions' => 'png gif jpg jpeg webp',
    'max_filesize' => '1 KB',
    'alt_field' => TRUE,
    'alt_field_required' => TRUE,
    'title_field' => TRUE,
    'title_field_required' => FALSE,
  ],
])->save();
EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
])
  ->setComponent('title', ['type' => 'string_textfield', 'weight' => -5])
  ->setComponent('field_image', [
    'type' => 'image_image',
    'weight' => 1,
    'settings' => [
      'progress_indicator' => 'throbber',
      'preview_image_style' => 'thumbnail',
    ],
  ])
  ->save();
echo "article with field_image\n";
