<?php

/**
 * @file
 * Runs the load/save scenario (scenario.json) with the PHP Entity API on the
 * `ls-scratch` site: each op loads an entity by UUID, sets the values and
 * saves it at the op's time. `content_moderation_state` ops name the UUID of
 * the moderated node: ContentModerationState::loadFromModeratedEntity(), set
 * `moderation_state` (the current one when the op has no value) and
 * ContentModerationState::save() (which saves the node revision).
 *
 * Usage: php load_save.php sites/ls-scratch /path/scenario.json
 */

use Drupal\Component\Datetime\TimeInterface;
use Drupal\content_moderation\Entity\ContentModerationState;

require __DIR__ . '/../save/boot.inc.php';
$scenario_file = realpath($argv[2]);
rupal_boot($argv[1]);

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
$etm = \Drupal::entityTypeManager();
$done = [];
foreach ($scenario['ops'] as $op) {
  $time->t = $op['time'];
  $type = $op['entity_type'] === 'content_moderation_state' ? 'node' : $op['entity_type'];
  $storage = $etm->getStorage($type);
  $storage->resetCache();
  $found = $storage->loadByProperties(['uuid' => $op['uuid']]);
  $entity = reset($found);
  if (!$entity) {
    throw new \RuntimeException("no $type {$op['uuid']}");
  }
  if ($op['entity_type'] === 'content_moderation_state') {
    $etm->getStorage('content_moderation_state')->resetCache();
    $entity = ContentModerationState::loadFromModeratedEntity($entity);
    $entity->set('moderation_state', $op['values']['moderation_state'] ?? $entity->get('moderation_state')->value);
  }
  else {
    foreach ($op['values'] as $k => $v) {
      $entity->set($k, $v);
    }
  }
  $entity->save();
  $done[] = [$op['entity_type'], $entity->id()];
}
echo json_encode(['saved' => $done]), "\n";
