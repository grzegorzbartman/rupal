<?php

/**
 * @file
 * Prints PHP's `/admin/reports/fields/views-fields` table
 * (`ViewsUIController::reportFields()`) as "field: view, view" lines, for
 * the comparison with Rupal's page in pages_check12.js. Read-only:
 *
 *   drush --uri=http://<scratch> php:script report_fields.php
 */

$controller = \Drupal::classResolver(\Drupal\views_ui\Controller\ViewsUIController::class);
$table = $controller->reportFields();
foreach ($table['#rows'] as $name => $row) {
  $views = array_map(fn($link) => strip_tags((string) $link), $row['data'][1]['data']['#items']);
  echo $name, ': ', implode(', ', $views), "\n";
}
