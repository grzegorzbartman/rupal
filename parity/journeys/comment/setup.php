<?php

/**
 * @file
 * Comment scratch site setup: after
 * `drush site:install standard --sites-subdir=cmt2-scratch`,
 * `drush pm:install comment rupal_parity` and `drush recipe core/recipes/comment_base`.
 *
 * Adds the `comment` field of the comment_base recipe to articles (the field
 * of Drupal 10's standard profile: open comments, threaded, 50 per page,
 * anonymous MAY leave contact information, preview optional), its form and
 * view display components, and lets anonymous users post comments (with
 * approval). Run: drush --uri=http://cmt2-scratch php:script setup.php
 */

use Drupal\field\Entity\FieldConfig;

if (!FieldConfig::loadByName('node', 'article', 'comment')) {
  FieldConfig::create([
    'field_name' => 'comment',
    'entity_type' => 'node',
    'bundle' => 'article',
    'label' => 'Comments',
    'default_value' => [[
      'status' => 2,
      'cid' => 0,
      'last_comment_timestamp' => 0,
      'last_comment_name' => NULL,
      'last_comment_uid' => 0,
      'comment_count' => 0,
    ]],
    'settings' => [
      'default_mode' => 1,
      'per_page' => 50,
      'anonymous' => 1,
      'form_location' => TRUE,
      'preview' => 1,
    ],
  ])->save();
}
/** @var \Drupal\Core\Entity\EntityDisplayRepositoryInterface $repo */
$repo = \Drupal::service('entity_display.repository');
$repo->getFormDisplay('node', 'article', 'default')
  ->setComponent('comment', ['type' => 'comment_default', 'weight' => 20])
  ->save();
$repo->getViewDisplay('node', 'article', 'default')
  ->setComponent('comment', [
    'type' => 'comment_default',
    'label' => 'above',
    'weight' => 110,
    'settings' => ['view_mode' => 'default', 'pager_id' => 0],
  ])
  ->save();
$repo->getViewDisplay('node', 'article', 'teaser')
  ->removeComponent('comment')
  ->save();
user_role_grant_permissions('anonymous', ['post comments']);
echo "ok\n";
