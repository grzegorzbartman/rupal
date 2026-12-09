<?php

/**
 * @file
 * Setup of the multi-value widget journey (multiple_journey.py) on a scratch site of `standard` (never rupal-ref):
 * `drush --uri=http://<site> php:script multiple-setup.php`.
 *
 * Drupal 12's `standard` has no content type: this adds `article` with the
 * image field `field_image` (cardinality 3, alt field required, title field
 * off) and the file field `field_files` (unlimited, `txt`), and the form
 * display (title, `image_image`, `file_generic`). Rupal's `standard` has the
 * same fields after `crates/rupal-cli/tests/image_forms.rs`
 * `file_and_image_widgets_with_several_values_like_php` changes them.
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
  'cardinality' => 3,
])->save();
FieldConfig::create([
  'field_name' => 'field_image',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Image',
  'settings' => [
    'file_directory' => '[date:custom:Y]-[date:custom:m]',
    'file_extensions' => 'png gif jpg jpeg webp',
    'alt_field' => TRUE,
    'alt_field_required' => TRUE,
    'title_field' => FALSE,
  ],
])->save();
FieldStorageConfig::create([
  'field_name' => 'field_files',
  'entity_type' => 'node',
  'type' => 'file',
  'cardinality' => -1,
])->save();
FieldConfig::create([
  'field_name' => 'field_files',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Files',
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
    'settings' => ['preview_image_style' => 'thumbnail', 'progress_indicator' => 'throbber'],
  ])
  ->setComponent('field_files', [
    'type' => 'file_generic',
    'weight' => 5,
    'settings' => ['progress_indicator' => 'throbber'],
  ])
  ->save();
echo "article with field_image (3) and field_files (unlimited)\n";
