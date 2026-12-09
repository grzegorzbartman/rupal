<?php

/**
 * @file
 * JSON:API file upload and user DELETE parity baseline.
 *
 * Run once on the scratch site after setup.php, write-setup.php and
 * rest-setup.php (never on rupal-ref):
 *   ddev drush --uri=http://<site> php:script jsonapi-upload-setup.php
 * then dump the database (`parity/jsonapi/writes.sh dump`). Adds:
 * - the image field `field_small` on article (unlimited, `png`, at most
 *   1 KB, directory `small`): the size violation and the append of an
 *   existing resource's multi-value field;
 * - an article of `writer` (the existing resource of the uploads);
 * - the users carol, dave, erin, frank, gina (each with one article) and
 *   hank (role `canceller`: `cancel account`), the victims of the DELETEs;
 * - `rest.resource.entity.user` (GET, DELETE; json; basic_auth, cookie).
 */

use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\node\Entity\Node;
use Drupal\rest\Entity\RestResourceConfig;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

FieldStorageConfig::create([
  'field_name' => 'field_small',
  'entity_type' => 'node',
  'type' => 'image',
  'cardinality' => -1,
])->save();
FieldConfig::create([
  'field_name' => 'field_small',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Small',
  'settings' => [
    'file_extensions' => 'png',
    'max_filesize' => '1 KB',
    'file_directory' => 'small',
  ],
])->save();

Role::create(['id' => 'canceller', 'label' => 'Canceller', 'uuid' => '0c000000-0000-4000-8000-000000000003'])
  ->grantPermission('access content')
  ->grantPermission('cancel account')
  ->save();

$writer = user_load_by_name('writer');
Node::create([
  'uuid' => '03000000-0000-4000-8000-000000000001',
  'type' => 'article',
  'title' => 'Writer article',
  'uid' => $writer->id(),
  'status' => 1,
  'created' => 1767110000,
  'changed' => 1767110060,
])->save();

foreach (['carol', 'dave', 'erin', 'frank', 'gina', 'hank'] as $i => $name) {
  $user = User::create([
    'uuid' => sprintf('04000000-0000-4000-8000-%012d', $i + 1),
    'name' => $name,
    'mail' => "$name@example.com",
    'pass' => $name,
    'status' => 1,
    'roles' => $name === 'hank' ? ['canceller'] : [],
    'created' => 1767000200 + $i,
  ]);
  $user->save();
  Node::create([
    'uuid' => sprintf('05000000-0000-4000-8000-%012d', $i + 1),
    'type' => 'article',
    'title' => ucfirst($name) . ' article',
    'uid' => $user->id(),
    'status' => 1,
    'created' => 1767120000 + $i,
    'changed' => 1767120060 + $i,
  ])->save();
}

$config = RestResourceConfig::create([
  'id' => 'entity.user',
  'plugin_id' => 'entity:user',
  'granularity' => RestResourceConfig::RESOURCE_GRANULARITY,
  'configuration' => [
    'methods' => ['GET', 'DELETE'],
    'formats' => ['json'],
    'authentication' => ['basic_auth', 'cookie'],
  ],
]);
$config->save();
echo "ok\n";
