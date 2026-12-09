<?php

/**
 * @file
 * Golden data for entity queries through relationships (`Tables::addField()`
 * with entity reference specifiers):
 * for each case of cases.json, the SQL of the compiled select
 * (`(string) $sqlQuery` after alter/prepare/compile/addSort/finish, as
 * `Query::__toString()` builds it, but with placeholders), its arguments,
 * and the result IDs of `\Drupal::entityQuery()->accessCheck(FALSE)`.
 * Read-only.
 *
 * Run on the JSON:API scratch site (parity/jsonapi/setup.php content), never
 * on rupal-ref:
 *   cp cases.json golden.php ~/rupal-ref/
 *   su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://jsonapi-scratch \
 *     php:script golden.php" > golden.json
 */

function rupal_relq_apply($query, $group, array $conditions) {
  foreach ($conditions as $c) {
    if (isset($c['or']) || isset($c['and'])) {
      $g = isset($c['or']) ? $query->orConditionGroup() : $query->andConditionGroup();
      rupal_relq_apply($query, $g, $c['or'] ?? $c['and']);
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

$cases = json_decode(file_get_contents(__DIR__ . '/cases.json'), TRUE);
$out = [];
foreach ($cases['cases'] as $case) {
  $row = ['name' => $case['name']];
  try {
    $query = \Drupal::entityQuery($case['entity_type'])->accessCheck(FALSE);
    rupal_relq_apply($query, $query, $case['conditions']);
    foreach ($case['sort'] as [$field, $direction]) {
      $query->sort($field, $direction);
    }
    if (isset($case['range'])) {
      $query->range($case['range'][0], $case['range'][1]);
    }
    if (!empty($case['count'])) {
      $query->count();
    }
    $sql = \Closure::bind(function () {
      $clone = clone $this;
      $clone->alter()->prepare()->compile()->addSort()->finish();
      $args = [];
      foreach ($clone->sqlQuery->getArguments() as $k => $v) {
        $args[$k] = (string) $v;
      }
      return [(string) $clone->sqlQuery, $args];
    }, $query, get_class($query))();
    $row['sql'] = $sql[0];
    $row['args'] = (object) $sql[1];
    if (!empty($case['count'])) {
      $row['count'] = (int) $query->execute();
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
