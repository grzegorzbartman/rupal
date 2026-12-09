<?php

/**
 * @file
 * Scratch-site setup of the content moderation parity: an `article`
 * type (the Drupal 12 standard profile has no node types) with default
 * form and view displays, and the standard `editorial` workflow applied to
 * it (as the workflow type form does: addEntityTypeAndBundle(), then save,
 * which adds the `node.type.article` config dependency). Idempotent.
 *
 * Run with Drush on the scratch site only: see scratch.sh.
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\node\Entity\NodeType;
use Drupal\workflows\Entity\Workflow;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

if (!NodeType::load('article')) {
  NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
}
(EntityFormDisplay::load('node.article.default') ?? EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]))->save();
(EntityViewDisplay::load('node.article.default') ?? EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]))->save();

$workflow = Workflow::load('editorial');
if (!$workflow->getTypePlugin()->appliesToEntityTypeAndBundle('node', 'article')) {
  $workflow->getTypePlugin()->addEntityTypeAndBundle('node', 'article');
  $workflow->save();
}
echo "article type, editorial: node article\n";
