<?php

/**
 * @file
 * Prints $databases, $settings and $config of a settings.php file as JSON.
 *
 * Run inside the DDEV web container:
 *   php /mnt/rupal/reference/dump-settings.php web/sites/default/settings.php
 * Golden data for the Rust settings.php reader (rupal-php-compat).
 */

$file = $argv[1] ?? 'web/sites/default/settings.php';
$app_root = getcwd() . '/web';
$site_path = 'sites/default';
$databases = [];
$settings = [];
$config = [];
require $file;
echo json_encode(['databases' => $databases, 'settings' => $settings, 'config' => $config], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n";
