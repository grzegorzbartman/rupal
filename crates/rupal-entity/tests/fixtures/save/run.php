<?php

/**
 * @file
 * Runs the save parity scenario (scenario.json) with the PHP Entity API on a
 * scratch site. Prints the IDs of the created entities as JSON.
 *
 * Usage: php run.php sites/rupal-scratch-<driver> /path/scenario.json
 */

use Drupal\Component\Datetime\TimeInterface;

require __DIR__ . '/boot.inc.php';
$scenario_file = realpath($argv[2]);
rupal_boot($argv[1]);

// A settable clock (the scratch site has no rupal_parity, so
// replacing datetime.time works; checked below).
$time = new class implements TimeInterface {
  public int $t = 0;
  public function getRequestTime(): int { return $this->t; }
  public function getRequestMicroTime(): float { return (float) $this->t; }
  public function getCurrentTime(): int { return $this->t; }
  public function getCurrentMicroTime(): float { return (float) $this->t; }
};
$container = \Drupal::getContainer();
$container->set('datetime.time', $time);
if (\Drupal::time() !== $time) {
  throw new \RuntimeException('time service not replaced');
}

$scenario = json_decode(file_get_contents($scenario_file), TRUE);
$ids = [];

function rupal_resolve($v, array $ids) {
  if (is_array($v)) {
    if (array_key_exists('$ref', $v)) {
      return $ids[$v['$ref']];
    }
    if (array_key_exists('$file', $v)) {
      $files = \Drupal::entityTypeManager()->getStorage('file')->loadByProperties(['uri' => $v['$file']]);
      return (int) reset($files)->id();
    }
    return array_map(fn($x) => rupal_resolve($x, $ids), $v);
  }
  return $v;
}

foreach ($scenario['ops'] as $i => $op) {
  $time->t = $op['time'];
  $storage = \Drupal::entityTypeManager()->getStorage($op['entity_type']);
  $values = rupal_resolve($op['values'], $ids);
  if ($op['op'] === 'create') {
    $entity = $storage->create($values);
  }
  else {
    $storage->resetCache();
    $entity = $storage->load($ids[$op['target']]);
    foreach ($values as $k => $v) {
      $entity->set($k, $v);
    }
    if (!empty($op['new_revision'])) {
      $entity->setNewRevision(TRUE);
    }
  }
  $entity->save();
  $ids[$i] = (int) $entity->id();
}
echo json_encode(['ids' => $ids]), "\n";
