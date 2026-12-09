<?php

/**
 * @file
 * The article form of scripts/rupal-ui/ajax-rebuild-check.js on a PHP
 * scratch site (the legacy Drupal-theme path): the `image_image`
 * widget of `field_image` (setup.php creates the field without a widget)
 * and an unlimited `field_notes` string field with `string_textfield`
 * ("Add another item"), the field of Rupal's `standard`. Idempotent. Run
 * after scratch.sh up, on the scratch site only:
 *   drush --uri=http://<site> php:script rupal-spikes/default_views/ajax_fields.php
 * It changes what the default views show only by the nodes the check saves.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;

if (!FieldStorageConfig::loadByName('node', 'field_notes')) {
  FieldStorageConfig::create([
    'field_name' => 'field_notes',
    'entity_type' => 'node',
    'type' => 'string',
    'cardinality' => -1,
  ])->save();
}
if (!FieldConfig::loadByName('node', 'article', 'field_notes')) {
  FieldConfig::create([
    'field_name' => 'field_notes',
    'entity_type' => 'node',
    'bundle' => 'article',
    'label' => 'Notes',
  ])->save();
}
$display = \Drupal::service('entity_display.repository')->getFormDisplay('node', 'article', 'default');
$display->setComponent('field_image', ['type' => 'image_image', 'weight' => 5])
  ->setComponent('field_notes', ['type' => 'string_textfield', 'weight' => 6])
  ->save();
// The article page shows the image (the check looks for its alt text).
\Drupal::service('entity_display.repository')->getViewDisplay('node', 'article', 'default')
  ->setComponent('field_image', ['type' => 'image', 'weight' => -1])
  ->save();
echo "field_image and field_notes widgets\n";
