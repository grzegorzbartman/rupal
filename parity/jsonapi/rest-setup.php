<?php

/**
 * @file
 * REST + basic_auth parity baseline.
 *
 * Run once on the scratch site after write-setup.php (never on rupal-ref):
 *   ddev drush --uri=http://jsonapi-scratch en -y rest basic_auth
 *   ddev drush --uri=http://jsonapi-scratch php:script jsonapi-rest-setup.php
 * then dump the database (`parity/jsonapi/writes.sh dump`).
 * Exposes nodes over REST (`rest.resource.entity.node`, granularity
 * `resource`: GET, POST, PATCH, DELETE in `json`, `basic_auth` and `cookie`).
 * Entity resources have no `restful *` permissions: entity access decides.
 */

use Drupal\rest\Entity\RestResourceConfig;

// rest installs `rest.resource.entity.node` (GET, json, cookie) from its
// optional config: widen it.
$config = RestResourceConfig::load('entity.node') ?? RestResourceConfig::create([
  'id' => 'entity.node',
  'plugin_id' => 'entity:node',
]);
$config->set('granularity', RestResourceConfig::RESOURCE_GRANULARITY);
$config->set('configuration', [
  'methods' => ['GET', 'POST', 'PATCH', 'DELETE'],
  'formats' => ['json'],
  'authentication' => ['basic_auth', 'cookie'],
]);
$config->save();
echo "ok\n";
