<?php

/**
 * @file
 * Boots a scratch site of the save parity test (no sites.php needed).
 *
 * Usage from a script: `require __DIR__ . '/boot.inc.php'; rupal_boot($site);`
 * with `$site` = `sites/rupal-scratch-<driver>` (made by save_parity.sh with
 * `drush site:install --sites-subdir`). The site path is set on the kernel,
 * so the reference site's own settings.php and tables are never used.
 */

use Drupal\Core\DrupalKernel;
use Drupal\Core\Site\Settings;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;

function rupal_boot(string $site): void {
  chdir('/var/www/html/web');
  $autoloader = require 'autoload.php';
  if (!is_file("$site/settings.php")) {
    throw new \RuntimeException("no $site/settings.php");
  }
  $request = Request::create('/', 'GET', [], [], [], [
    'SCRIPT_NAME' => '/index.php',
    'SCRIPT_FILENAME' => '/var/www/html/web/index.php',
  ]);
  DrupalKernel::bootEnvironment('/var/www/html/web');
  $kernel = new DrupalKernel('prod', $autoloader);
  $kernel->setSitePath($site);
  Settings::initialize('/var/www/html/web', $site, $autoloader);
  $kernel->boot();
  $kernel->preHandle($request);
  \Drupal::service('request_stack')->push($request);
  \Drupal::service('account_switcher')->switchTo(User::load(1));
  if (\Drupal::getContainer()->getParameter('site.path') !== $site) {
    throw new \RuntimeException('wrong site path');
  }
}
