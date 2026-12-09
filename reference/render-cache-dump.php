<?php

/**
 * @file
 * Dumps the rows of cache_render as JSON.
 *
 * PHP rows (serialized = 1): cid, tags, expire and the #cache of the item or
 * the contexts of a CacheRedirect. With RCACHE_RUPAL=1: Rupal's rows (cid
 * prefix "rupal:", JSON data). Copy into the web container and run with
 * `vendor/bin/drush php:script /tmp/render-cache-dump.php`.
 */

$rupal = (bool) getenv('RCACHE_RUPAL');
$sql = $rupal
  ? "SELECT cid, data, expire, serialized, tags FROM {cache_render} WHERE cid LIKE 'rupal:%' ORDER BY cid"
  : "SELECT cid, data, expire, serialized, tags FROM {cache_render} WHERE cid NOT LIKE 'rupal:%' ORDER BY cid";
$out = [];
foreach (\Drupal::database()->query($sql)->fetchAll() as $r) {
  $item = [
    'cid' => $r->cid,
    'serialized' => (int) $r->serialized,
    'expire' => (int) $r->expire,
    'tags' => $r->tags === '' ? [] : explode(' ', $r->tags),
  ];
  if ($rupal) {
    $data = json_decode($r->data, TRUE);
    if (isset($data['__cache_redirect'])) {
      $item['redirect'] = $data['__cache_redirect']['contexts'];
    }
    elseif (is_array($data)) {
      $item['cache'] = $data['#cache'] ?? NULL;
      $item['keys'] = array_keys($data);
    }
  }
  else {
    $data = $r->serialized == 1 ? @unserialize($r->data) : $r->data;
    if ($data instanceof \Drupal\Core\Cache\CacheRedirect) {
      $item['redirect'] = $data->getCacheContexts();
    }
    elseif (is_array($data)) {
      $item['cache'] = $data['#cache'] ?? NULL;
      $item['keys'] = array_keys($data);
    }
  }
  $out[] = $item;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
