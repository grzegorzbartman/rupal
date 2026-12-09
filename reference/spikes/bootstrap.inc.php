<?php

/**
 * @file
 * Boots the Drupal kernel for CLI spike scripts (spikes S2 and S3).
 *
 * Copy the folder to /home/dev/rupal-ref/rupal-spikes/ and run from the
 * project root in the DDEV web container:
 *   ddev exec php rupal-spikes/<script>.php
 */

use Drupal\Core\DrupalKernel;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;

chdir('/var/www/html/web');
$autoloader = require 'autoload.php';
$request = Request::create('/', 'GET', [], [], [], [
  'SCRIPT_NAME' => '/index.php',
  'SCRIPT_FILENAME' => '/var/www/html/web/index.php',
]);
$kernel = DrupalKernel::createFromRequest($request, $autoloader, 'prod');
$kernel->boot();
$kernel->preHandle($request);
\Drupal::service('request_stack')->push($request);
\Drupal::service('account_switcher')->switchTo(User::load(1));
