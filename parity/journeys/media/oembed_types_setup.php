<?php

/**
 * @file
 * Setup of oembed_types_journey.py's node step on a PHP scratch site (never rupal-ref): after
 * `parity/journeys/file/settings-setup.php` (the `article` type) and
 * `drush en media`, `drush --uri=http://<site> php:script oembed_types_setup.php`
 * adds `field_media` (an entity reference to `remote_video` media items) to
 * `article` with the `entity_reference_entity_view` formatter (view mode
 * `default`). Its config is copied to the Rupal site with
 * `rupal config:import` (the journey's README).
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;

FieldStorageConfig::create([
  'field_name' => 'field_media',
  'entity_type' => 'node',
  'type' => 'entity_reference',
  'cardinality' => -1,
  'settings' => ['target_type' => 'media'],
])->save();
FieldConfig::create([
  'field_name' => 'field_media',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Media',
  'settings' => [
    'handler' => 'default:media',
    'handler_settings' => ['target_bundles' => ['remote_video' => 'remote_video']],
  ],
])->save();
$display = EntityViewDisplay::load('node.article.default')
  ?? EntityViewDisplay::create([
    'targetEntityType' => 'node',
    'bundle' => 'article',
    'mode' => 'default',
    'status' => TRUE,
  ]);
$display->setComponent('field_media', [
  'type' => 'entity_reference_entity_view',
  'label' => 'hidden',
  'settings' => ['view_mode' => 'default', 'link' => FALSE],
  'weight' => 5,
])->save();
