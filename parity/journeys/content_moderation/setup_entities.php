<?php

/**
 * @file
 * Scratch-site setup of the moderated entity forms: a
 * `tags` vocabulary (the Drupal 12 standard profile has none) with default
 * form and view displays, and the `editorial` workflow applied to `tags`,
 * the `basic` block type and the `image` media type (as the entity types
 * form of the workflow does: addEntityTypeAndBundle(), then save).
 * Idempotent. Needs `media` installed (`image` comes from standard's
 * optional config).
 *
 * Run with Drush on the scratch site only: see scratch.sh.
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\taxonomy\Entity\Vocabulary;
use Drupal\workflows\Entity\Workflow;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

if (!Vocabulary::load('tags')) {
  Vocabulary::create(['vid' => 'tags', 'name' => 'Tags'])->save();
}
// The description with `text_textarea` (Rupal has no `text_textfield`
// widget: its form would answer 501).
(EntityFormDisplay::load('taxonomy_term.tags.default') ?? EntityFormDisplay::create([
  'targetEntityType' => 'taxonomy_term',
  'bundle' => 'tags',
  'mode' => 'default',
  'status' => TRUE,
]))->setComponent('description', ['type' => 'text_textarea', 'weight' => 0])->save();
(EntityViewDisplay::load('taxonomy_term.tags.default') ?? EntityViewDisplay::create([
  'targetEntityType' => 'taxonomy_term',
  'bundle' => 'tags',
  'mode' => 'default',
  'status' => TRUE,
]))->save();

$workflow = Workflow::load('editorial');
$plugin = $workflow->getTypePlugin();
foreach ([['taxonomy_term', 'tags'], ['block_content', 'basic'], ['media', 'image']] as [$type, $bundle]) {
  if (!$plugin->appliesToEntityTypeAndBundle($type, $bundle)) {
    $plugin->addEntityTypeAndBundle($type, $bundle);
  }
}
$workflow->save();
echo "tags vocabulary, editorial: taxonomy_term tags, block_content basic, media image\n";
