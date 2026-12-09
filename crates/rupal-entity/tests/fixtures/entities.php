<?php

/**
 * @file
 * Golden data: toArray() of PHP-created entities (read-only), with the PHP
 * types of the values: node 1 (spike S3: body, field_tags, field_image),
 * user 1 and taxonomy term 1. Values are tagged so Rust can compare types:
 * ints stay ints, strings stay strings.
 */

$out = [];
foreach ([['node', 1], ['user', 1], ['taxonomy_term', 1]] as [$type, $id]) {
  \Drupal::entityTypeManager()->getStorage($type)->resetCache();
  $entity = \Drupal::entityTypeManager()->getStorage($type)->load($id);
  $out[] = ['entity_type' => $type, 'id' => $id, 'bundle' => $entity->bundle(), 'values' => $entity->toArray()];
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
