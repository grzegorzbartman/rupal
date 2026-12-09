<?php

/**
 * @file
 * PHP's `help.page.datetime` and `help.page.datetime_range` texts: run by `drush php:script` on a scratch site with
 * datetime_range enabled; the output is `help_texts_datetime.json` (test
 * `help_texts_golden` of rupal-cli).
 */

$out = [];
$route_match = \Drupal::routeMatch();
foreach (['datetime', 'datetime_range'] as $module) {
  $out[$module] = \Drupal::moduleHandler()->invoke($module, 'help', ["help.page.$module", $route_match]);
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
