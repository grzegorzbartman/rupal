<?php

/**
 * @file
 * Golden data for entity access (read-only): for every account (anonymous
 * and each user; on the reference site also a content editor session that is
 * not saved) and every entity of the core content entity types, the access
 * results of $entity->access($op, $account, TRUE), createAccess() per bundle,
 * fieldAccess() of selected fields, and entity query IDs with
 * accessCheck(TRUE). Prints JSON.
 *
 * Usage: php matrix.php <site path, or "default" for the site itself>
 */

use Drupal\Core\Access\AccessResultInterface;
use Drupal\Core\Access\AccessResultReasonInterface;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\Core\Session\UserSession;
use Drupal\user\Entity\User;

require __DIR__ . '/boot.inc.php';
if ($argv[1] === 'default') {
  require dirname(__DIR__) . '/bootstrap.inc.php';
}
else {
  rupal_boot($argv[1]);
}

function rupal_result(AccessResultInterface $r): array {
  $kind = $r->isAllowed() ? 'allowed' : ($r->isForbidden() ? 'forbidden' : 'neutral');
  return [
    'kind' => $kind,
    'reason' => $r instanceof AccessResultReasonInterface ? $r->getReason() : NULL,
    'contexts' => array_values($r->getCacheContexts()),
    'tags' => array_values($r->getCacheTags()),
    'max_age' => $r->getCacheMaxAge(),
  ];
}

function rupal_try(callable $f): array {
  try {
    return rupal_result($f());
  }
  catch (\Throwable $e) {
    return ['kind' => 'exception', 'reason' => get_class($e) . ': ' . $e->getMessage()];
  }
}

$etm = \Drupal::entityTypeManager();
$accounts = [new AnonymousUserSession()];
foreach (User::loadMultiple() as $u) {
  if ((int) $u->id() > 0) {
    $accounts[] = $u;
  }
}
if ($argv[1] === 'default') {
  // Not saved: an editor session (read-only for the site).
  $accounts[] = new UserSession(['uid' => 999, 'name' => 'virtual', 'roles' => ['authenticated', 'content_editor']]);
}

$types = ['node', 'user', 'taxonomy_term', 'file', 'block_content', 'menu_link_content', 'path_alias'];
$types = array_values(array_filter($types, fn($t) => $etm->hasDefinition($t)));
$ops = ['view', 'update', 'delete', 'view label', 'view revision', 'view all revisions', 'delete revision', 'download'];
$fields = [
  'node' => ['nid', 'uuid', 'title', 'status', 'uid', 'created', 'changed', 'promote', 'sticky', 'revision_log', 'revision_timestamp', 'revision_uid', 'path'],
  'user' => ['uid', 'uuid', 'name', 'mail', 'pass', 'status', 'roles', 'timezone', 'created', 'changed', 'init', 'access', 'preferred_langcode'],
  'file' => ['fid', 'uri', 'filename', 'filesize', 'status', 'uid'],
  'taxonomy_term' => ['tid', 'name', 'status', 'revision_log_message', 'changed', 'path'],
];

$out = ['accounts' => [], 'entity' => [], 'create' => [], 'field' => [], 'query' => [], 'node_access' => []];
foreach ($accounts as $a) {
  $out['accounts'][] = ['uid' => (int) $a->id(), 'roles' => array_values($a->getRoles())];
}

$switcher = \Drupal::service('account_switcher');
foreach ($accounts as $account) {
  $uid = (int) $account->id();
  foreach ($types as $t) {
    $handler = $etm->getAccessControlHandler($t);
    foreach ($etm->getStorage($t)->loadMultiple() as $entity) {
      foreach ($ops as $op) {
        if ($op === 'download' && $t !== 'file') {
          continue;
        }
        $handler->resetCache();
        $out['entity'][] = [
          'account' => $uid,
          'type' => $t,
          'id' => (int) $entity->id(),
          'op' => $op,
          'result' => rupal_try(fn() => $entity->access($op, $account, TRUE)),
        ];
      }
      foreach ($fields[$t] ?? [] as $field) {
        foreach (['view', 'edit'] as $op) {
          $handler->resetCache();
          $out['field'][] = [
            'account' => $uid,
            'type' => $t,
            'id' => (int) $entity->id(),
            'field' => $field,
            'op' => $op,
            'result' => rupal_try(fn() => $handler->fieldAccess($op, $entity->getFieldDefinition($field), $account, $entity->get($field), TRUE)),
          ];
        }
      }
    }
    // Field access without items.
    $definitions = \Drupal::service('entity_field.manager')->getBaseFieldDefinitions($t);
    foreach ($fields[$t] ?? [] as $field) {
      foreach (['view', 'edit'] as $op) {
        $handler->resetCache();
        $out['field'][] = [
          'account' => $uid,
          'type' => $t,
          'id' => NULL,
          'field' => $field,
          'op' => $op,
          'result' => rupal_try(fn() => $handler->fieldAccess($op, $definitions[$field], $account, NULL, TRUE)),
        ];
      }
    }
    foreach (array_keys(\Drupal::service('entity_type.bundle.info')->getBundleInfo($t)) as $bundle) {
      $handler->resetCache();
      $out['create'][] = [
        'account' => $uid,
        'type' => $t,
        'bundle' => $bundle,
        'result' => rupal_try(fn() => $handler->createAccess($bundle, $account, [], TRUE)),
      ];
    }
    if (in_array($t, ['node', 'user', 'taxonomy_term'], TRUE)) {
      $switcher->switchTo($account);
      $key = $etm->getDefinition($t)->getKey('id');
      $ids = \Drupal::entityQuery($t)->accessCheck(TRUE)->sort($key)->execute();
      $switcher->switchBack();
      $out['query'][] = ['account' => $uid, 'type' => $t, 'ids' => array_map('intval', array_values($ids))];
    }
  }
}

foreach (\Drupal::database()->query('SELECT * FROM {node_access} ORDER BY nid, realm, gid, langcode')->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $row) {
  $out['node_access'][] = array_map(fn($v) => is_numeric($v) ? (int) $v : $v, $row);
}

echo json_encode($out, JSON_UNESCAPED_SLASHES), "\n";
