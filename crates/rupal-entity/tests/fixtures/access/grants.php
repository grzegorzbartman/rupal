<?php

/**
 * @file
 * Enables the test module rupal_access_grants on the grants scratch site and
 * rebuilds the node_access table (node_access_rebuild()).
 *
 * Usage: php grants.php sites/rupal-scratch-access-grants
 */

require __DIR__ . '/boot.inc.php';
rupal_boot($argv[1]);

\Drupal::service('module_installer')->install(['rupal_access_grants']);
node_access_rebuild();
echo \Drupal::database()->query('SELECT COUNT(*) FROM {node_access}')->fetchField(), " grant rows\n";
