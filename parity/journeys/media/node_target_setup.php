<?php

/**
 * @file
 * Setup of the node target check of `entity_reference_entity_view`
 * (node_target_check.py) on a `standard`
 * scratch site after parity/journeys/file/settings-setup.php (never
 * rupal-ref): `drush --uri=http://<site> php:script node_target_setup.php`.
 *
 * `article` gets `field_related` (a node reference, cardinality 1) shown
 * with `entity_reference_entity_view` (view mode `teaser`, no link, label
 * above) on its default view display, and two published articles: "Target
 * page" and "Host page" that references it. Prints the two node IDs.
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;

FieldStorageConfig::create([
  'field_name' => 'field_related',
  'entity_type' => 'node',
  'type' => 'entity_reference',
  'settings' => ['target_type' => 'node'],
  'cardinality' => 1,
])->save();
FieldConfig::create([
  'field_name' => 'field_related',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Related',
])->save();
$display = EntityViewDisplay::load('node.article.default') ?? EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]);
$display->setComponent('field_related', [
  'type' => 'entity_reference_entity_view',
  'label' => 'above',
  'weight' => 102,
  'settings' => ['view_mode' => 'teaser', 'link' => FALSE],
])->save();
$target = Node::create(['type' => 'article', 'title' => 'Target page', 'uid' => 1, 'status' => 1]);
$target->save();
$host = Node::create([
  'type' => 'article',
  'title' => 'Host page',
  'uid' => 1,
  'status' => 1,
  'field_related' => ['target_id' => $target->id()],
]);
$host->save();
echo $target->id() . ' ' . $host->id() . "\n";
