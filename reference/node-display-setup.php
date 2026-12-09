<?php

/**
 * @file
 * M2 node page setup: the view display of the spike S3
 * article type, so that /node/1 shows body, image and tags.
 *
 * Drupal 12 standard makes no node types and spike S3 created the
 * article type without displays: PHP then renders a runtime default display
 * that shows no configurable field. This script creates
 * `core.entity_view_display.node.article.default` with the components of the
 * Drupal 11 standard profile article display (body text_default, field_image
 * image with style "wide", field_tags entity_reference_label with links,
 * links). Idempotent: it does nothing when the display exists.
 *
 * Run: scripts/ref-node-setup.sh (as root). Undo:
 *   drush php:eval "\Drupal\Core\Entity\Entity\EntityViewDisplay::load('node.article.default')->delete();"
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;

if (EntityViewDisplay::load('node.article.default')) {
  echo "core.entity_view_display.node.article.default exists\n";
  return;
}
EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
])
  ->setComponent('body', [
    'type' => 'text_default',
    'label' => 'hidden',
    'settings' => [],
    'weight' => 0,
    'region' => 'content',
  ])
  ->setComponent('field_image', [
    'type' => 'image',
    'label' => 'hidden',
    'settings' => [
      'image_link' => '',
      'image_style' => 'wide',
      'image_loading' => ['attribute' => 'eager'],
    ],
    'weight' => -1,
    'region' => 'content',
  ])
  ->setComponent('field_tags', [
    'type' => 'entity_reference_label',
    'label' => 'above',
    'settings' => ['link' => TRUE],
    'weight' => 10,
    'region' => 'content',
  ])
  ->setComponent('links', [
    'settings' => [],
    'weight' => 100,
    'region' => 'content',
  ])
  ->save();
echo "created core.entity_view_display.node.article.default\n";
