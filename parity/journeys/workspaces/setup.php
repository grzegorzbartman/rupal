<?php

/**
 * @file
 * Scratch-site setup of the workspaces parity: an `article` type (the
 * Drupal 12 standard profile has no node types) with default form and view
 * displays, and a `stage` workspace. Idempotent.
 *
 * Run with Drush on the scratch site only: see scratch.sh.
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\node\Entity\NodeType;
use Drupal\workspaces\Entity\Workspace;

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
// A workspace for the page checks (parity/scenarios-html-workspaces).
if (!Workspace::load('stage')) {
  Workspace::create(['id' => 'stage', 'label' => 'Stage', 'uid' => 1])->save();
}
echo "article type, stage workspace\n";
