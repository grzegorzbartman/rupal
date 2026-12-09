<?php
$out = [];
foreach (\Drupal::entityTypeManager()->getDefinitions() as $id => $def) {
  $storage = \Drupal::entityTypeManager()->getStorage($id);
  $q = $storage->getQuery()->accessCheck(FALSE)->range(0, 50);
  if ($def->hasKey('id')) { $q->sort($def->getKey('id')); }
  try { $ids = array_values($q->execute()); } catch (\Throwable $e) { $ids = ['ERR ' . $e->getMessage()]; }
  $out[$id] = $ids;
}
$out['_revisions'] = [
  'node' => \Drupal::database()->query('SELECT nid, vid FROM {node_revision} ORDER BY vid LIMIT 5')->fetchAll(),
  'taxonomy_term' => \Drupal::database()->query('SELECT tid, revision_id FROM {taxonomy_term_revision} ORDER BY revision_id LIMIT 5')->fetchAll(),
  'block_content' => \Drupal::database()->query('SELECT id, revision_id FROM {block_content_revision} ORDER BY revision_id LIMIT 5')->fetchAll(),
];
$out['_watchdog'] = \Drupal::database()->query('SELECT MIN(wid) FROM {watchdog}')->fetchField();
$out['_themes'] = array_keys(\Drupal::service('theme_handler')->listInfo());
echo json_encode($out, JSON_UNESCAPED_SLASHES);
