<?php

/**
 * @file
 * Scratch site only (entity_types_ajax.sh): editorial moderates no node type.
 */

$w = \Drupal\workflows\Entity\Workflow::load('editorial');
foreach (['article', 'page', 'blog'] as $b) {
  $w->getTypePlugin()->removeEntityTypeAndBundle('node', $b);
}
$w->save();
echo "reset\n";
