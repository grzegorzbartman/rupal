<?php

/**
 * @file
 * Dumps `View::addCacheMetadata()` of every display of every view (the
 * values PHP writes on save; contexts unsorted, the save sorts them) as JSON
 * (the view configs: ../../views/tests/fixtures/site_views): the golden of
 * `tests/cache_metadata_golden.rs`.
 *
 *   drush --uri=http://<scratch> php:script cache_metadata.php > cache_metadata.json
 */

use Drupal\Core\Cache\Cache;
use Drupal\Core\Language\LanguageInterface;
use Drupal\views\Views;

$out = [];
foreach (\Drupal::entityTypeManager()->getStorage('view')->loadMultiple() as $id => $view) {
  $executable = Views::executableFactory()->get($view);
  $metadata = [];
  foreach (array_keys($view->get('display')) as $display_id) {
    $executable->setDisplay($display_id);
    $m = $executable->getDisplay()->calculateCacheMetadata();
    $contexts = Cache::mergeContexts($m->getCacheContexts(), ['languages:' . LanguageInterface::TYPE_INTERFACE]);
    $tags = $m->getCacheTags();
    sort($tags);
    $metadata[$display_id] = [
      'max-age' => $m->getCacheMaxAge(),
      'contexts' => $contexts,
      'tags' => $tags,
    ];
  }
  $out[$id] = $metadata;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
