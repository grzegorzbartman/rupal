<?php

/**
 * @file
 * PHP's `help.page.<module>` texts of the modules whose `hook_help()` Rupal
 * ports in run by `drush php:script` on a
 * scratch site with the modules enabled (`rest` once off, once on); the
 * output is `help_texts.json` / `help_texts_rest.json` (test
 * `help_texts_golden` of rupal-cli).
 */

$out = [];
$route_match = \Drupal::routeMatch();
foreach (['automated_cron', 'big_pipe', 'basic_auth', 'serialization', 'link'] as $module) {
  $out[$module] = \Drupal::moduleHandler()->invoke($module, 'help', ["help.page.$module", $route_match]);
}
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
