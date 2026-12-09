<?php

declare(strict_types=1);

namespace Drupal\rupal_migrate_test\Hook;

use Drupal\Core\Hook\Attribute\Hook;
use Drupal\migrate\MigrateSkipRowException;
use Drupal\migrate\Plugin\MigrateSourceInterface;
use Drupal\migrate\Plugin\MigrationInterface;
use Drupal\migrate\Row;

/**
 * The migrate hooks of the parity proof.
 */
class RupalMigrateTestHooks {

  /**
   * Implements hook_migration_plugins_alter().
   */
  #[Hook('migration_plugins_alter')]
  public function migrationPluginsAlter(array &$migrations): void {
    if (isset($migrations['rmt_vocabulary'])) {
      $migrations['rmt_vocabulary']['process']['description'] = [
        'plugin' => 'default_value',
        'default_value' => 'Altered by hook_migration_plugins_alter',
      ];
    }
  }

  /**
   * Implements hook_migrate_prepare_row().
   */
  #[Hook('migrate_prepare_row')]
  public function migratePrepareRow(Row $row, MigrateSourceInterface $source, MigrationInterface $migration): bool {
    // FALSE: the row is saved to the map as ignored, without a message.
    return !($migration->id() === 'rmt_sql_pages' && $row->getSourceProperty('title') === 'Fourth page');
  }

  /**
   * Implements hook_migrate_MIGRATION_ID_prepare_row() for rmt_sql_tracked.
   */
  #[Hook('migrate_rmt_sql_tracked_prepare_row')]
  public function rmtSqlTrackedPrepareRow(Row $row, MigrateSourceInterface $source, MigrationInterface $migration): void {
    if ($row->getSourceProperty('title') === 'Tracked three') {
      throw new MigrateSkipRowException('Skipped by hook_migrate_MIGRATION_ID_prepare_row');
    }
  }

}
