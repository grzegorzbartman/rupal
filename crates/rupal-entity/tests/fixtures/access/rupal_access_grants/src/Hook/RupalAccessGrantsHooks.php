<?php

declare(strict_types=1);

namespace Drupal\rupal_access_grants\Hook;

use Drupal\Core\Hook\Attribute\Hook;
use Drupal\Core\Session\AccountInterface;
use Drupal\node\NodeInterface;

/**
 * Grants of the access parity test. Rust has the same hooks in
 * crates/rupal-entity/tests/live_access.rs.
 *
 * - realm rupal_author, gid = uid: the owner may view, update and delete
 *   every own node (also unpublished);
 * - realm rupal_role, gid 1: accounts with the content_editor role may view
 *   and update published nodes;
 * - realm all, gid 0: everybody may view published nodes whose title
 *   contains "public".
 */
class RupalAccessGrantsHooks {

  #[Hook('node_grants')]
  public function nodeGrants(AccountInterface $account, string $operation): array {
    $grants = ['rupal_author' => [(int) $account->id()]];
    if (in_array('content_editor', $account->getRoles(), TRUE)) {
      $grants['rupal_role'] = [1];
    }
    return $grants;
  }

  #[Hook('node_access_records')]
  public function nodeAccessRecords(NodeInterface $node): array {
    $grants = [];
    $grants[] = [
      'realm' => 'rupal_author',
      'gid' => (int) $node->getOwnerId(),
      'grant_view' => 1,
      'grant_update' => 1,
      'grant_delete' => 1,
    ];
    if ($node->isPublished()) {
      $grants[] = [
        'realm' => 'rupal_role',
        'gid' => 1,
        'grant_view' => 1,
        'grant_update' => 1,
        'grant_delete' => 0,
      ];
      if (str_contains($node->getTitle(), 'public')) {
        $grants[] = [
          'realm' => 'all',
          'gid' => 0,
          'grant_view' => 1,
          'grant_update' => 0,
          'grant_delete' => 0,
        ];
      }
    }
    return $grants;
  }

}
