<?php

/**
 * @file
 * JSON:API write parity baseline.
 *
 * Run once on the scratch site after setup.php (never on rupal-ref):
 *   ddev drush --uri=http://jsonapi-scratch php:script jsonapi-write-setup.php
 * then dump the database (`parity/jsonapi/writes.sh dump`). Each write
 * capture restores that dump, so both sides start from the same rows.
 * Adds the role `writer` (create/edit own/delete own article content) and
 * the user `writer` (password `writer`) and turns `read_only` off.
 */

use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;

\Drupal::configFactory()->getEditable('jsonapi.settings')->set('read_only', FALSE)->save();

Role::create(['id' => 'writer', 'label' => 'Writer', 'uuid' => '0c000000-0000-4000-8000-000000000002'])
  ->grantPermission('access content')
  ->grantPermission('create article content')
  ->grantPermission('edit own article content')
  ->grantPermission('delete own article content')
  ->grantPermission('access user profiles')
  ->save();

User::create([
  'uuid' => '0d000000-0000-4000-8000-000000000004',
  'name' => 'writer',
  'mail' => 'writer@example.com',
  'pass' => 'writer',
  'status' => 1,
  'roles' => ['writer'],
  'created' => 1767000100,
])->save();
echo "ok\n";
