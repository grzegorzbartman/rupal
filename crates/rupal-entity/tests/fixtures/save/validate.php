<?php

/**
 * @file
 * Golden data for entity validation: `$entity->validate()` of the cases in
 * validation_cases.json on a scratch site after run.php (read-only: nothing
 * is saved). Prints [{name, violations: [[path, message]], error}].
 *
 * Usage: php validate.php sites/rupal-scratch-<driver> /path/validation_cases.json
 */

require __DIR__ . '/boot.inc.php';
$cases_file = realpath($argv[2]);
rupal_boot($argv[1]);

$cases = json_decode(file_get_contents($cases_file), TRUE);
$out = [];
foreach ($cases['cases'] as $case) {
  $storage = \Drupal::entityTypeManager()->getStorage($case['entity_type']);
  $row = ['name' => $case['name'], 'violations' => [], 'error' => NULL];
  try {
    if (isset($case['load'])) {
      $storage->resetCache();
      $entity = $storage->load($case['load']);
      foreach ($case['values'] as $k => $v) {
        $entity->set($k, $v);
      }
    }
    else {
      $entity = $storage->create($case['values']);
    }
    foreach ($entity->validate() as $violation) {
      $row['violations'][] = [$violation->getPropertyPath(), (string) $violation->getMessage()];
    }
  }
  catch (\Throwable $e) {
    $row['error'] = get_class($e) . ': ' . $e->getMessage();
  }
  $out[] = $row;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
