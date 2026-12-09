<?php

/**
 * @file
 * Golden data for entity queries: `\Drupal::entityQuery()->accessCheck(FALSE)`
 * of the cases in query_cases.json (read-only). Prints
 * [{name, ids | count, error}].
 *
 * Usage: php query.php <site path, or "default" for the site itself> /path/query_cases.json
 */

require __DIR__ . '/boot.inc.php';
$cases_file = realpath($argv[2]);
if ($argv[1] === 'default') {
  require dirname(__DIR__) . '/bootstrap.inc.php';
}
else {
  rupal_boot($argv[1]);
}

function rupal_apply($query, $group, array $conditions) {
  foreach ($conditions as $c) {
    if (isset($c['or']) || isset($c['and'])) {
      $g = isset($c['or']) ? $query->orConditionGroup() : $query->andConditionGroup();
      rupal_apply($query, $g, $c['or'] ?? $c['and']);
      $group->condition($g);
    }
    elseif (isset($c['exists'])) {
      $group->exists($c['exists']);
    }
    elseif (isset($c['notExists'])) {
      $group->notExists($c['notExists']);
    }
    else {
      $group->condition($c[0], $c[1], $c[2] ?? NULL);
    }
  }
}

$cases = json_decode(file_get_contents($cases_file), TRUE);
$out = [];
foreach ($cases['cases'] as $case) {
  $row = ['name' => $case['name']];
  try {
    $query = \Drupal::entityQuery($case['entity_type'])->accessCheck(FALSE);
    rupal_apply($query, $query, $case['conditions']);
    foreach ($case['sort'] as [$field, $direction]) {
      $query->sort($field, $direction);
    }
    if (isset($case['range'])) {
      $query->range($case['range'][0], $case['range'][1]);
    }
    if (!empty($case['count'])) {
      $row['count'] = (int) $query->count()->execute();
    }
    else {
      $row['ids'] = array_map('intval', array_values($query->execute()));
    }
  }
  catch (\Throwable $e) {
    $row['error'] = get_class($e) . ': ' . $e->getMessage();
  }
  $out[] = $row;
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
