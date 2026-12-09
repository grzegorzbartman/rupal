<?php

/**
 * @file
 * REST `xml` + `PUT` parity baseline.
 *
 * Run once on a scratch site restored from the dump made after
 * rest-setup.php (never on rupal-ref):
 *   ddev drush --uri=http://<scratch> php:script rest-xml-setup.php
 * then dump the database (`parity/jsonapi/writes.sh dump`). Adds the `xml`
 * format to `rest.resource.entity.node` (GET, POST, PATCH, DELETE).
 */

use Drupal\rest\Entity\RestResourceConfig;

$config = RestResourceConfig::load('entity.node');
$config->set('configuration', [
  'methods' => ['GET', 'POST', 'PATCH', 'DELETE'],
  'formats' => ['json', 'xml'],
  'authentication' => ['basic_auth', 'cookie'],
]);
$config->save();
echo "ok\n";
