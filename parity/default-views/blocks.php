<?php

/**
 * @file
 * Content blocks of the default views scratch site: rows for the
 * `block_content` view (page_1, /admin/content/block;
 * parity/scenarios-html-views-default/060-admin-lists.yml). Two reusable
 * `basic` blocks with fixed changed times, one non-reusable (not listed).
 * Idempotent. Run with Drush on the scratch site only: see scratch.sh.
 */

use Drupal\block_content\Entity\BlockContent;

$t0 = 1796100000;
$blocks = [
  ['Opening hours', TRUE, 100],
  ['Contact box', TRUE, 200],
  ['Inline only', FALSE, 300],
];
$storage = \Drupal::entityTypeManager()->getStorage('block_content');
foreach ($blocks as [$info, $reusable, $offset]) {
  if ($storage->loadByProperties(['info' => $info])) {
    continue;
  }
  BlockContent::create([
    'type' => 'basic',
    'info' => $info,
    'reusable' => $reusable,
    'body' => ['value' => "<p>$info</p>", 'format' => 'basic_html'],
    'changed' => $t0 + $offset,
  ])->save();
}
echo "content blocks\n";
