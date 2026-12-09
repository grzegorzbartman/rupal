<?php

/**
 * @file
 * Spike S3: load nodes with PHP Node::load() and print their field values.
 *
 * Run: ddev exec php rupal-spikes/s3-verify.php <nid> [<nid> ...]
 * Prints one JSON object for each node, with entity validation errors, and
 * the result of an entity query on field_tags (it must find the nodes).
 */

use Drupal\node\Entity\Node;

require __DIR__ . '/bootstrap.inc.php';

$storage = \Drupal::entityTypeManager()->getStorage('node');
foreach (array_slice($argv, 1) as $nid) {
  $storage->resetCache([$nid]);
  $node = Node::load($nid);
  if (!$node) {
    echo json_encode(['nid' => (int) $nid, 'error' => 'not found']), "\n";
    continue;
  }
  $violations = [];
  foreach ($node->validate() as $v) {
    $violations[] = $v->getPropertyPath() . ': ' . strip_tags((string) $v->getMessage());
  }
  echo json_encode([
    'nid' => (int) $node->id(),
    'vid' => (int) $node->getRevisionId(),
    'uuid' => $node->uuid(),
    'bundle' => $node->bundle(),
    'title' => $node->label(),
    'status' => $node->isPublished(),
    'uid' => (int) $node->getOwnerId(),
    'created' => (int) $node->getCreatedTime(),
    'revision_log' => $node->getRevisionLogMessage(),
    'body' => $node->get('body')->getValue(),
    'field_tags' => array_map(fn($t) => $t->label(), $node->get('field_tags')->referencedEntities()),
    'field_image' => $node->get('field_image')->getValue(),
    'image_uri' => $node->get('field_image')->entity?->getFileUri(),
    'revisions' => $storage->revisionIds($node),
    'violations' => $violations,
  ], JSON_UNESCAPED_SLASHES), "\n";
}

$tid = $node?->get('field_tags')->target_id;
$found = \Drupal::entityQuery('node')->accessCheck(FALSE)->condition('field_tags', $tid)->condition('nid', array_slice($argv, 1), 'IN')->execute();
echo json_encode(['entity_query_field_tags' => (int) $tid, 'nids' => array_values($found)]), "\n";
