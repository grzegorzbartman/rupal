<?php

/**
 * @file
 * Golden of update_resolve_dependencies() with hook_update_dependencies(),
 * a system update that depends on a non-system update, and a missing update.
 *
 * Run on the scratch site upd-php (minimal install, nothing written):
 * docker cp resolve.php ddev-rupal-ref-web:/tmp/upd-resolve.php
 * drush --uri=http://upd-php php:script /tmp/upd-resolve.php > resolve.json
 * The update functions are defined here (eval-free plain functions); the
 * modules are installed ones without real updates in these number ranges.
 */

require_once DRUPAL_ROOT . '/core/includes/install.inc';
require_once DRUPAL_ROOT . '/core/includes/update.inc';

function dblog_update_10200() {}
function dblog_update_10201() {}
function page_cache_update_8001() {}
function page_cache_update_8002() {}
function dynamic_page_cache_update_8001() {}
function dynamic_page_cache_update_8002() {}
function system_update_12003() {}
function system_update_12004() {}

function dblog_update_dependencies() {
  return [
    'dblog' => [10201 => ['page_cache' => 8002]],
    'system' => [12004 => ['dynamic_page_cache' => 8001]],
    'page_cache' => [8001 => ['update' => 8005]],
  ];
}

$start = [
  'system' => 12003,
  'dblog' => 10200,
  'page_cache' => 8001,
  'dynamic_page_cache' => 8001,
];
$out = [];
foreach (update_resolve_dependencies($start) as $function => $data) {
  $out[] = [
    'function' => $function,
    'allowed' => $data['allowed'],
    'missing_dependencies' => $data['missing_dependencies'] ?? [],
    'depends_on' => array_keys($data['reverse_paths'] ?? []),
  ];
}
echo json_encode($out, JSON_PRETTY_PRINT) . "\n";
