<?php

/**
 * @file
 * Layout Builder UI journey content on the scratch site.
 *
 * Run on the scratch site only (never on rupal-ref), after
 * `drush site:install standard --sites-subdir=lb2-scratch` and
 * `drush --uri=http://lb2-scratch en layout_builder layout_discovery rupal_parity`:
 *   ddev drush --uri=http://lb2-scratch php:script lb-setup-ui.php
 * Creates the article type (body, default display with body and links) and two
 * articles. Layout Builder is NOT enabled here: the journey enables it through the
 * Manage display form. Not idempotent.
 */

use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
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
  ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
  ->save();

foreach ([1 => 'First layout article', 2 => 'Second layout article'] as $i => $title) {
  Node::create([
    'type' => 'article',
    'title' => $title,
    'body' => ['value' => "<p>Article $i body text.</p>", 'format' => 'basic_html'],
    'uid' => 1,
    'status' => 1,
    'promote' => 1,
    'created' => 1767225600 + $i,
    'changed' => 1767225600 + $i,
  ])->save();
}
