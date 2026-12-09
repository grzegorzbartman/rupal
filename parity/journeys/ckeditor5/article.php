<?php
// The content type of the image upload steps (README): Drupal 12's
// standard profile has no content types. `article` with a formatted
// `body` (text_long), on the scratch site before the `ck5_base` snapshot.
// Usage: drush --uri=http://ck5-php php:script article.php

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\NodeType;

NodeType::create(['type' => 'article', 'name' => 'Article', 'new_revision' => TRUE])->save();
FieldStorageConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'type' => 'text_long',
])->save();
FieldConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Body',
])->save();
$repository = \Drupal::service('entity_display.repository');
$repository->getFormDisplay('node', 'article')
  ->setComponent('body', ['type' => 'text_textarea', 'weight' => 1])
  ->save();
$repository->getViewDisplay('node', 'article')
  ->setComponent('body', ['type' => 'text_default', 'label' => 'hidden', 'weight' => 0])
  ->save();
echo "article created\n";
