<?php

/**
 * @file
 * Golden fixtures for rupal-cache: Cache::merge*, buildTags, CacheableMetadata.
 *
 * Run: su - dev -c "cd ~/rupal-ref && ddev drush php:script /mnt/rupal/reference/fixtures/cache-metadata.php" > out.json
 */

use Drupal\Core\Cache\Cache;
use Drupal\Core\Cache\CacheableMetadata;

mt_srand(20261202);
$tags_pool = ['node:1', 'node:2', 'node_list', 'config:system.site', 'user:1', 'rendered', 'block_view', 'taxonomy_term:3', 'node:10', 'x'];
$ctx_pool = ['url', 'url.path', 'url.query_args', 'user', 'user.roles', 'user.permissions', 'languages:language_interface', 'theme', 'route', 'session'];
$ages = [Cache::PERMANENT, 0, 1, 60, 300, 3600, 86400];
$pick = function (array $pool, int $max) {
  $n = mt_rand(0, $max);
  $out = [];
  for ($i = 0; $i < $n; $i++) {
    $out[] = $pool[mt_rand(0, count($pool) - 1)];
  }
  return $out;
};

$cases = ['merge_tags' => [], 'merge_contexts' => [], 'merge_max_ages' => [], 'build_tags' => [], 'metadata_merge' => [], 'metadata_add' => []];
for ($i = 0; $i < 200; $i++) {
  $lists = [];
  for ($j = 0, $n = mt_rand(0, 4); $j < $n; $j++) {
    $lists[] = $pick($tags_pool, 5);
  }
  $cases['merge_tags'][] = ['input' => $lists, 'output' => Cache::mergeTags(...$lists)];
  $clists = [];
  for ($j = 0, $n = mt_rand(0, 4); $j < $n; $j++) {
    $clists[] = $pick($ctx_pool, 5);
  }
  $cases['merge_contexts'][] = ['input' => $clists, 'output' => Cache::mergeContexts(...$clists)];
  $a = [];
  for ($j = 0, $n = mt_rand(0, 5); $j < $n; $j++) {
    $a[] = $ages[mt_rand(0, count($ages) - 1)];
  }
  $cases['merge_max_ages'][] = ['input' => $a, 'output' => Cache::mergeMaxAges(...$a)];

  $m1 = (new CacheableMetadata())->setCacheTags($pick($tags_pool, 4))->setCacheContexts($pick($ctx_pool, 4))->setCacheMaxAge($ages[mt_rand(0, 6)]);
  $m2 = (new CacheableMetadata())->setCacheTags($pick($tags_pool, 4))->setCacheContexts($pick($ctx_pool, 4))->setCacheMaxAge($ages[mt_rand(0, 6)]);
  $r = $m1->merge($m2);
  $dump = fn(CacheableMetadata $m) => ['tags' => $m->getCacheTags(), 'contexts' => $m->getCacheContexts(), 'max_age' => $m->getCacheMaxAge()];
  $cases['metadata_merge'][] = ['a' => $dump($m1), 'b' => $dump($m2), 'output' => $dump($r)];

  $m3 = clone $m1;
  $t = $pick($tags_pool, 3);
  $c = $pick($ctx_pool, 3);
  $age = $ages[mt_rand(0, 6)];
  $m3->addCacheTags($t)->addCacheContexts($c)->mergeCacheMaxAge($age);
  $cases['metadata_add'][] = ['start' => $dump($m1), 'add_tags' => $t, 'add_contexts' => $c, 'merge_max_age' => $age, 'output' => $dump($m3)];
}
foreach ([['node', [1, 2, 3], ':'], ['config', ['system.site', 'a.b'], ':'], ['x', [], '-'], ['taxonomy_term', [7], '_']] as [$p, $s, $g]) {
  $cases['build_tags'][] = ['prefix' => $p, 'suffixes' => $s, 'glue' => $g, 'output' => Cache::buildTags($p, $s, $g)];
}
echo json_encode($cases, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
