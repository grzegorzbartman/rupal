<?php

/**
 * @file
 * Non-interactive Drupal 12 install for the Rupal reference site.
 *
 * Run inside the DDEV web container from the project root:
 *   php /mnt/rupal/reference/install.php <profile> <mysql|mariadb|postgres|sqlite> [site-name]
 *
 * Fallback for scripts/ref-install.sh when Drush is not installed in the
 * project (the normal path is `drush site:install`).
 * This script calls install_drupal() the same way as core's InstallCommand,
 * but it accepts a database driver.
 */

use Drupal\Component\Utility\Crypt;

$profile = $argv[1] ?? 'standard';
$driver = $argv[2] ?? 'mysql';
$site_name = $argv[3] ?? 'RupalRef';
$password = getenv('RUPAL_ADMIN_PASS') ?: 'admin';

chdir(getcwd() . '/web');
$class_loader = require 'autoload.php';
require_once 'core/includes/install.core.inc';

$site_path = 'sites/default';
if (!file_exists("$site_path/settings.php")) {
  copy('sites/default/default.settings.php', "$site_path/settings.php");
}

$drivers = [
  'mysql' => [
    'driver' => 'Drupal\\mysql\\Driver\\Database\\mysql',
    'settings' => [
      'database' => 'db',
      'username' => 'db',
      'password' => 'db',
      'host' => 'db',
      'port' => '3306',
      'prefix' => '',
    ],
  ],
  'postgres' => [
    'driver' => 'Drupal\\pgsql\\Driver\\Database\\pgsql',
    'settings' => [
      'database' => 'db',
      'username' => 'db',
      'password' => 'db',
      'host' => 'db',
      'port' => '5432',
      'prefix' => '',
    ],
  ],
  'mariadb' => [
    'driver' => 'Drupal\\mysql\\Driver\\Database\\mysql',
    'settings' => [
      'database' => 'db',
      'username' => 'db',
      'password' => 'db',
      'host' => 'db',
      'port' => '3306',
      'prefix' => '',
    ],
  ],
  'sqlite' => [
    'driver' => 'Drupal\\sqlite\\Driver\\Database\\sqlite',
    'settings' => ['database' => "$site_path/files/.ht.sqlite"],
  ],
];
if (!isset($drivers[$driver])) {
  fwrite(STDERR, "Unknown driver: $driver\n");
  exit(1);
}
$ns = $drivers[$driver]['driver'];

$parameters = [
  'interactive' => FALSE,
  'site_path' => $site_path,
  'parameters' => ['profile' => $profile, 'langcode' => 'en'],
  'forms' => [
    'install_settings_form' => [
      'driver' => $ns,
      $ns => $drivers[$driver]['settings'],
    ],
    'install_configure_form' => [
      'site_name' => $site_name,
      'site_mail' => 'drupal@example.com',
      'account' => [
        'name' => 'admin',
        'mail' => 'admin@example.com',
        'pass' => ['pass1' => $password, 'pass2' => $password],
      ],
      'enable_update_status_module' => NULL,
      'enable_update_status_emails' => NULL,
    ],
  ],
];

install_drupal($class_loader, $parameters);
echo "Installed profile '$profile' on '$driver'. Login: admin / $password\n";
