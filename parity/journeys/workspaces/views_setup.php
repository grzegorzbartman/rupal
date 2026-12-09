<?php

/**
 * @file
 * Content of the workspaces views parity:
 * three articles in Live and, in the `stage` workspace, an edit of one of
 * them (a pending revision with a new title, unpromoted -> promoted and
 * sticky) and a new article (tracked; its default revision in Live is
 * unpublished). Fixed `created`/`changed` times, so the orders of
 * `content` (changed DESC) and `frontpage` (sticky DESC, created DESC) are
 * deterministic. The `body` and `field_tags` node fields (dedicated tables)
 * for the in-memory `rupal_fields` view of the matrix.
 *
 * Run once with Drush on the scratch site after setup.php (views_parity.sh).
 * Never on the shared `db`.
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

foreach ([
  'body' => ['string_long', [], 1],
  'field_tags' => ['entity_reference', ['target_type' => 'user'], -1],
] as $name => [$type, $settings, $cardinality]) {
  if (!FieldStorageConfig::loadByName('node', $name)) {
    FieldStorageConfig::create([
      'field_name' => $name,
      'entity_type' => 'node',
      'type' => $type,
      'settings' => $settings,
      'cardinality' => $cardinality,
    ])->save();
  }
  if (!FieldConfig::loadByName('node', 'article', $name)) {
    FieldConfig::create([
      'field_name' => $name,
      'entity_type' => 'node',
      'bundle' => 'article',
      'label' => $name,
    ])->save();
  }
}

$make = function (string $title, int $time, bool $promote, bool $status = TRUE, string $body = '') {
  $node = Node::create([
    'type' => 'article',
    'title' => $title,
    'body' => ['value' => $body],
    'uid' => 1,
    'status' => (int) $status,
    'promote' => (int) $promote,
    'sticky' => 0,
    'created' => $time,
    'changed' => $time,
  ]);
  $node->save();
  return $node;
};

$alpha = $make('WSV Alpha', 1767000000, TRUE, TRUE, 'Alpha from PHP');
$beta = $make('WSV Beta', 1767100000, FALSE, TRUE, 'Beta');
$gamma = $make('WSV Gamma', 1767200000, TRUE, TRUE, 'Gamma');

\Drupal::service('workspaces.manager')->executeInWorkspace('stage', function () use ($beta, $make) {
  $beta = Node::load($beta->id());
  $beta->setTitle('WSV Beta in stage');
  $beta->setPromoted(TRUE);
  $beta->setSticky(TRUE);
  $beta->setChangedTime(1767150000);
  $beta->set('body', ['value' => 'Beta from PHP in stage']);
  $beta->save();
  $make('WSV Delta in stage', 1767300000, TRUE, TRUE, 'Delta from PHP');
});

echo implode(' ', [$alpha->id(), $beta->id(), $gamma->id()]) . "\n";
