<?php

/**
 * @file
 * Enables the rupal_parity module on the reference site.
 *
 * Run inside the DDEV web container: php /mnt/rupal/reference/enable-parity.php
 */

use Drupal\Core\DrupalKernel;
use Symfony\Component\HttpFoundation\Request;

chdir('/var/www/html/web');
$autoloader = require 'autoload.php';
$request = Request::create('/');
$kernel = DrupalKernel::createFromRequest($request, $autoloader, 'prod');
$kernel->boot();
$kernel->preHandle($request);
\Drupal::service('module_installer')->install(['rupal_parity']);
echo "rupal_parity enabled\n";
