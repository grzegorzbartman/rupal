<?php

declare(strict_types=1);

namespace Drupal\rupal_migrate_test\Plugin\migrate\source;

use Drupal\migrate\Attribute\MigrateSource;
use Drupal\migrate\Plugin\migrate\source\SqlBase;
use Drupal\migrate\Row;

/**
 * The rows of the table `rmt_source` of one `kind` (SqlBase test source).
 */
#[MigrateSource('rmt_sql')]
class RmtSql extends SqlBase {

  /**
   * {@inheritdoc}
   */
  public function query() {
    $query = $this->select('rmt_source', 's')
      ->fields('s', ['id', 'kind', 'title', 'body', 'changed']);
    if (!empty($this->configuration['kind'])) {
      $query->condition('s.kind', $this->configuration['kind']);
    }
    $query->orderBy('s.id');
    return $query;
  }

  /**
   * {@inheritdoc}
   */
  public function prepareRow(Row $row) {
    $row->setSourceProperty('title_length', mb_strlen((string) $row->getSourceProperty('title')));
    return parent::prepareRow($row);
  }

  /**
   * {@inheritdoc}
   */
  public function fields() {
    return [
      'id' => 'ID',
      'kind' => 'Kind',
      'title' => 'Title',
      'body' => 'Body',
      'changed' => 'Changed',
      'title_length' => 'Title length',
    ];
  }

  /**
   * {@inheritdoc}
   */
  public function getIds() {
    return [
      'id' => [
        'type' => 'integer',
        'alias' => 's',
      ],
    ];
  }

}
