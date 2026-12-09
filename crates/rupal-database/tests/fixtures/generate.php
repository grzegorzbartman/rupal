<?php

/**
 * @file
 * Golden fixtures for rupal-database: SQL strings, arguments and DDL that the
 * Drupal 12.0.0-rc1 Database API generates on one driver.
 *
 * Run inside a DDEV reference site (see generate.sh):
 *   drush php:script generate.php -- <out.json> [sqlite:<file>]
 * Without the sqlite argument the script uses the site's own database
 * (MySQL, MariaDB or PostgreSQL). It creates and drops only tables with the
 * prefix "rupal_test_".
 */

use Drupal\Core\Database\Database;
use Drupal\Core\Database\SchemaDefinition\Column;
use Drupal\Core\Database\SchemaDefinition\ColumnSize;
use Drupal\Core\Database\SchemaDefinition\FloatValue;
use Drupal\Core\Database\SchemaDefinition\Index;
use Drupal\Core\Database\SchemaDefinition\IntValue;
use Drupal\Core\Database\SchemaDefinition\PrimaryKey;
use Drupal\Core\Database\SchemaDefinition\StringValue;
use Drupal\Core\Database\SchemaDefinition\Table;
use Drupal\Core\Database\SchemaDefinition\UniqueKey;

$args = $extra ?? [];
$out = $args[0] ?? '/tmp/rupal-db-fixture.json';
$sqlite = NULL;
if (isset($args[1]) && str_starts_with($args[1], 'sqlite:')) {
  $sqlite = substr($args[1], 7);
}

$info = Database::getConnectionInfo('default')['default'];
if ($sqlite !== NULL) {
  @unlink($sqlite);
  // The sqlite module is not enabled on the reference site: its driver
  // namespace is not registered with the class loader.
  spl_autoload_register(function ($class) {
    $ns = 'Drupal\\sqlite\\';
    if (str_starts_with($class, $ns)) {
      $file = DRUPAL_ROOT . '/core/modules/sqlite/src/' . str_replace('\\', '/', substr($class, strlen($ns))) . '.php';
      if (is_file($file)) {
        require $file;
      }
    }
  });
  $info = [
    'driver' => 'sqlite',
    'database' => $sqlite,
    'prefix' => '',
    'namespace' => 'Drupal\\sqlite\\Driver\\Database\\sqlite',
    'autoload' => 'core/modules/sqlite/src/Driver/Database/sqlite/',
  ];
}
$info['prefix'] = '';
Database::addConnectionInfo('rupal', 'default', $info);
$pfx = $info;
$pfx['prefix'] = 'pfx_';
Database::addConnectionInfo('rupal_pfx', 'default', $pfx);

$db = Database::getConnection('default', 'rupal');
$dbp = Database::getConnection('default', 'rupal_pfx');

$preprocess = function (string $sql) {
  return $this->preprocessStatement($sql, []);
};

/**
 * Normalizes a PHP value for JSON (keeps int/float/string/null).
 */
function rupal_norm($v) {
  if (is_array($v)) {
    $o = [];
    foreach ($v as $k => $x) {
      $o[] = [(string) $k, rupal_norm($x)];
    }
    return $o;
  }
  return $v;
}

$fixture = [
  'driver' => $db->driver(),
  'version' => $db->version(),
  'identifier_quotes' => (fn() => $this->identifierQuotes)->call($db),
  'escape' => [],
  'queries' => [],
  'schema' => [],
];

// Identifier escaping and LIKE escaping.
foreach (['node', 'node.nid', 'n.nid', 'my-table!', 'a b.c', 'db.schema.table', '"x"', '`y`'] as $s) {
  $fixture['escape'][] = [
    'input' => $s,
    'escapeTable' => $db->escapeTable($s),
    'escapeField' => $db->escapeField($s),
    'escapeAlias' => $db->escapeAlias($s),
  ];
}
foreach (['50%_off', 'a\\b', 'plain', '%%', '_x_'] as $s) {
  $fixture['like'][] = ['input' => $s, 'escaped' => $db->escapeLike($s)];
}
$fixture['prefix_tables'] = [
  'plain' => $db->prefixTables('SELECT * FROM {node} n JOIN {users} u'),
  'prefixed' => $dbp->prefixTables('SELECT * FROM {node} n JOIN {users} u'),
  'quote_identifiers' => $db->quoteIdentifiers('SELECT [a].[b] FROM [c]'),
];

/**
 * Records one query case: string form, arguments and (optionally) the
 * statements that execute() ran.
 */
$record = function (string $name, $query, bool $execute = TRUE, $conn = NULL) use (&$fixture, $db, $preprocess) {
  $conn = $conn ?? $db;
  $case = ['name' => $name];
  try {
    $raw = (string) $query;
    $case['raw'] = $raw;
    $case['sql'] = $preprocess->call($conn, $raw);
  }
  catch (\Throwable $e) {
    $case['raw_error'] = get_class($e) . ': ' . $e->getMessage();
  }
  if (method_exists($query, 'arguments')) {
    try {
      $a = $query->arguments();
      $case['args'] = $a === NULL ? NULL : rupal_norm($a);
    }
    catch (\Throwable $e) {
      // Update::arguments() fails when the query has no condition.
      $case['args_error'] = get_class($e) . ': ' . $e->getMessage();
    }
  }
  if (method_exists($query, 'getTags') || method_exists($query, 'hasTag')) {
    $tags = [];
    foreach (['rupal_tag', 'node_access', 'entity_query'] as $t) {
      if ($query->hasTag($t)) {
        $tags[] = $t;
      }
    }
    $case['tags'] = $tags;
  }
  if ($execute) {
    Database::startLog($name, 'rupal');
    try {
      $result = $query->execute();
      if (is_object($result)) {
        $rows = [];
        foreach ($result->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $row) {
          $rows[] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $row);
        }
        $case['rows'] = $rows;
      }
      else {
        $case['result'] = $result === NULL ? NULL : (string) $result;
      }
    }
    catch (\Throwable $e) {
      $case['exec_error'] = get_class($e) . ': ' . $e->getMessage();
    }
    $log = Database::getLog($name, 'rupal');
    $case['executed'] = array_map(fn($l) => ['sql' => $l['query'], 'args' => rupal_norm($l['args'] ?? [])], $log);
  }
  $fixture['queries'][] = $case;
};

// ---------------------------------------------------------------------------
// Test tables (array schema, like hook_schema()).
// ---------------------------------------------------------------------------
$schema = $db->schema();
foreach (['rupal_test_node', 'rupal_test_users', 'rupal_test_kv', 'rupal_test_copy'] as $t) {
  if ($schema->tableExists($t)) {
    $schema->dropTable($t);
  }
}
$schema->createTable('rupal_test_node', [
  'fields' => [
    'nid' => ['type' => 'serial', 'unsigned' => TRUE, 'not null' => TRUE],
    'type' => ['type' => 'varchar_ascii', 'length' => 32, 'not null' => TRUE, 'default' => ''],
    'title' => ['type' => 'varchar', 'length' => 255, 'not null' => TRUE, 'default' => ''],
    'uid' => ['type' => 'int', 'unsigned' => TRUE, 'not null' => TRUE, 'default' => 0],
    'status' => ['type' => 'int', 'size' => 'tiny', 'not null' => TRUE, 'default' => 1],
    'created' => ['type' => 'int', 'not null' => TRUE, 'default' => 0],
  ],
  'primary key' => ['nid'],
  'indexes' => ['node_type' => ['type']],
]);
$schema->createTable('rupal_test_users', [
  'fields' => [
    'uid' => ['type' => 'int', 'unsigned' => TRUE, 'not null' => TRUE, 'default' => 0],
    'name' => ['type' => 'varchar', 'length' => 60, 'not null' => TRUE, 'default' => ''],
  ],
  'primary key' => ['uid'],
  'unique keys' => ['name' => ['name']],
]);
$schema->createTable('rupal_test_kv', [
  'fields' => [
    'collection' => ['type' => 'varchar_ascii', 'length' => 128, 'not null' => TRUE, 'default' => ''],
    'name' => ['type' => 'varchar_ascii', 'length' => 128, 'not null' => TRUE, 'default' => ''],
    'value' => ['type' => 'blob', 'size' => 'big', 'not null' => TRUE],
  ],
  'primary key' => ['collection', 'name'],
]);
$schema->createTable('rupal_test_copy', [
  'fields' => [
    'nid' => ['type' => 'int', 'unsigned' => TRUE, 'not null' => TRUE, 'default' => 0],
    'title' => ['type' => 'varchar', 'length' => 255, 'not null' => TRUE, 'default' => ''],
  ],
]);

// ---------------------------------------------------------------------------
// Insert.
// ---------------------------------------------------------------------------
$record('insert_single', $db->insert('rupal_test_users')->fields(['uid' => 0, 'name' => '']));
$record('insert_fields_values', $db->insert('rupal_test_users')->fields(['uid', 'name'])->values([1, 'admin']));
$q = $db->insert('rupal_test_users')->fields(['uid', 'name']);
$q->values([2, 'editor']);
$q->values(['uid' => 3, 'name' => 'writer']);
$q->values([4, '50%_off']);
$record('insert_multi', $q);
$q = $db->insert('rupal_test_node')->fields(['type', 'title', 'uid', 'status', 'created']);
$rows = [
  ['article', 'First article', 1, 1, 100],
  ['page', 'About us', 1, 1, 200],
  ['article', 'Second article', 2, 0, 300],
  ['article', '50% off sale', 3, 1, 400],
  ['page', 'Contact', 2, 1, 500],
];
foreach ($rows as $r) {
  $q->values($r);
}
$record('insert_multi_serial', $q);
$record('insert_kv', $db->insert('rupal_test_kv')->fields(['collection' => 'state', 'name' => 'system.cron_last', 'value' => 'i:1;']));
$record('insert_default_serial', $db->insert('rupal_test_node')->useDefaults(['nid'])->fields(['type' => 'page', 'title' => 'Defaults']));
$sub = $db->select('rupal_test_node', 'n')->fields('n', ['nid', 'title'])->condition('n.type', 'article');
$record('insert_from_query', $db->insert('rupal_test_copy')->fields(['nid', 'title'])->from($sub));
$record('insert_comment', $db->insert('rupal_test_users')->fields(['uid' => 9, 'name' => 'commented'])->comment('Rupal * test; insert'));

// ---------------------------------------------------------------------------
// Select.
// ---------------------------------------------------------------------------
$S = fn() => $db->select('rupal_test_node', 'n');
$record('select_fields', $S()->fields('n', ['nid', 'title'])->orderBy('n.nid'));
$record('select_all_fields', $S()->fields('n')->orderBy('n.nid'));
$q = $S();
$q->addField('n', 'title', 't');
$q->addField('n', 'nid');
$record('select_add_field_alias', $q->orderBy('nid'));
$q = $S();
$q->addExpression('COUNT(n.nid)', 'cnt');
$record('select_expression', $q);
$q = $S()->fields('n', ['nid']);
$q->addExpression('n.created + :offset', 'later', [':offset' => 10]);
$record('select_expression_args', $q->orderBy('n.nid'));
$q = $S();
$q->addExpression('MAX(n.created)');
$q->addExpression('MIN(n.created)');
$record('select_expression_default_alias', $q);
$q = $S()->fields('n', ['nid', 'uid']);
$q->join('rupal_test_users', 'u', '[u].[uid] = [n].[uid]');
$q->fields('u', ['uid', 'name']);
$record('select_join_alias_clash', $q->orderBy('n.nid'));
$q = $S()->fields('n', ['nid']);
$q->leftJoin('rupal_test_users', 'u', '[u].[uid] = [n].[uid] AND [u].[name] = :name', [':name' => 'admin']);
$q->addField('u', 'name');
$record('select_left_join_args', $q->orderBy('n.nid'));
$q = $S()->fields('n', ['nid']);
$alias = $q->innerJoin('rupal_test_users', 'n', '%alias.uid = n.uid');
$q->addField($alias, 'name');
$record('select_join_alias_dedupe', $q->orderBy('n.nid'));
$record('select_eq', $S()->fields('n', ['nid'])->condition('n.status', 1)->orderBy('n.nid'));
$record('select_ne', $S()->fields('n', ['nid'])->condition('n.type', 'page', '<>')->orderBy('n.nid'));
$record('select_gt_lt', $S()->fields('n', ['nid'])->condition('n.created', 100, '>')->condition('n.created', 500, '<=')->orderBy('n.nid'));
$record('select_in', $S()->fields('n', ['nid'])->condition('n.nid', [1, 2, 3], 'IN')->orderBy('n.nid'));
$record('select_not_in', $S()->fields('n', ['nid'])->condition('n.nid', [1, 2], 'NOT IN')->orderBy('n.nid'));
$record('select_between', $S()->fields('n', ['nid'])->condition('n.created', [150, 450], 'BETWEEN')->orderBy('n.nid'));
$record('select_not_between', $S()->fields('n', ['nid'])->condition('n.created', [150, 450], 'NOT BETWEEN')->orderBy('n.nid'));
$record('select_like', $S()->fields('n', ['nid'])->condition('n.title', '%' . $db->escapeLike('50%') . '%', 'LIKE')->orderBy('n.nid'));
$record('select_like_case', $S()->fields('n', ['nid'])->condition('n.title', 'first%', 'LIKE')->orderBy('n.nid'));
$record('select_not_like', $S()->fields('n', ['nid'])->condition('n.title', '%article%', 'NOT LIKE')->orderBy('n.nid'));
$record('select_like_lowercase_op', $S()->fields('n', ['nid'])->condition('n.title', 'About%', 'like')->orderBy('n.nid'));
$record('select_is_null', $S()->fields('n', ['nid'])->isNull('n.title')->isNotNull('n.uid')->orderBy('n.nid'));
$q = $S()->fields('n', ['nid']);
$q->condition($q->orConditionGroup()
  ->condition('n.status', 0)
  ->condition($q->andConditionGroup()->condition('n.uid', 1, '>')->condition('n.type', 'page')));
$record('select_nested_groups', $q->orderBy('n.nid'));
$q = $S()->fields('n', ['nid']);
$q->condition($q->orConditionGroup()->condition('n.nid', 1));
$record('select_single_or_group', $q->orderBy('n.nid'));
$record('select_where', $S()->fields('n', ['nid'])->where('[n].[created] > :ts', [':ts' => 250])->orderBy('n.nid'));
$record('select_field_without_table', $S()->fields('n', ['nid'])->condition('nid', 2)->orderBy('nid'));
$q = $S()->fields('n', ['type']);
$q->addExpression('COUNT(*)', 'cnt');
$q->groupBy('n.type');
$q->having('COUNT(*) > :min', [':min' => 1]);
$record('select_group_having', $q->orderBy('n.type'));
$q = $S()->fields('n', ['type']);
$q->addExpression('COUNT(n.nid)', 'cnt');
$q->groupBy('n.type')->havingCondition('n.type', 'article');
$record('select_having_condition', $q);
$record('select_order_desc', $S()->fields('n', ['nid', 'created'])->orderBy('n.created', 'DESC')->orderBy('n.nid'));
$record('select_order_invalid_direction', $S()->fields('n', ['nid'])->orderBy('n.nid', 'sideways'));
$record('select_range', $S()->fields('n', ['nid'])->orderBy('n.nid')->range(1, 2));
$record('select_range_zero', $S()->fields('n', ['nid'])->orderBy('n.nid')->range(0, 3));
$record('select_distinct', $S()->fields('n', ['type'])->distinct()->orderBy('n.type'));
$q1 = $db->select('rupal_test_node', 'n')->fields('n', ['nid'])->condition('n.type', 'page');
$q2 = $db->select('rupal_test_node', 'm')->fields('m', ['nid'])->condition('m.status', 0);
$record('select_union', $q1->union($q2));
$q1 = $db->select('rupal_test_node', 'n')->fields('n', ['uid']);
$q2 = $db->select('rupal_test_users', 'u')->fields('u', ['uid']);
$record('select_union_all', $q1->union($q2, 'ALL'));
$record('select_count_query', $S()->fields('n', ['nid', 'title'])->condition('n.type', 'article')->orderBy('n.nid')->countQuery());
$record('select_count_query_distinct', $S()->fields('n', ['type'])->distinct()->countQuery());
$q = $S()->fields('n', ['nid'])->addTag('rupal_tag')->addTag('node_access')->addMetaData('base_table', 'rupal_test_node');
$record('select_tags', $q->orderBy('n.nid'));
$record('select_comment', $S()->fields('n', ['nid'])->comment('Rupal */ comment;')->orderBy('n.nid'));
$sub = $db->select('rupal_test_users', 'u')->fields('u', ['uid'])->condition('u.name', 'admin');
$record('select_in_subquery', $S()->fields('n', ['nid'])->condition('n.uid', $sub, 'IN')->orderBy('n.nid'));
$sub = $db->select('rupal_test_users', 'u')->fields('u', ['uid'])->where('[u].[uid] = [n].[uid]')->condition('u.name', 'editor');
$record('select_exists', $S()->fields('n', ['nid'])->exists($sub)->orderBy('n.nid'));
$sub = $db->select('rupal_test_users', 'u')->fields('u', ['uid'])->where('[u].[uid] = [n].[uid]');
$record('select_not_exists', $S()->fields('n', ['nid'])->notExists($sub)->orderBy('n.nid'));
$sub = $db->select('rupal_test_node', 'n')->fields('n', ['nid', 'type'])->condition('n.status', 1);
$q = $db->select($sub, 's')->fields('s', ['type']);
$q->addExpression('COUNT(*)', 'cnt');
$record('select_from_subquery', $q->groupBy('s.type')->orderBy('s.type'));
$record('select_for_update', $S()->fields('n', ['nid'])->condition('n.nid', 1)->forUpdate());
$q = $S()->fields('n', ['nid']);
$q->addExpression('n.uid', 'nid');
$record('select_expression_alias_like_field', $q->orderBy('n.nid'));
$q = $S()->fields('n', ['nid'])->condition('n.type', ['article'], 'IN')->condition('n.uid', 1, '>=');
$q->condition($q->orConditionGroup()->isNull('n.title')->condition('n.title', '', '<>'));
$record('select_mixed_placeholders', $q->orderBy('n.nid'));
$record('select_prefixed', $dbp->select('rupal_test_node', 'n')->fields('n', ['nid'])->condition('n.nid', 1), FALSE, $dbp);
$q = $dbp->select('rupal_test_node', 'n')->fields('n', ['nid']);
$q->join('rupal_test_users', 'u', '[u].[uid] = [n].[uid]');
$record('select_prefixed_join', $q, FALSE, $dbp);

// ---------------------------------------------------------------------------
// Update.
// ---------------------------------------------------------------------------
$record('update_simple', $db->update('rupal_test_node')->fields(['status' => 0])->condition('nid', 1));
$record('update_multi_fields', $db->update('rupal_test_node')->fields(['title' => 'Renamed', 'uid' => 2])->condition('nid', [2, 3], 'IN'));
$record('update_expression', $db->update('rupal_test_node')->expression('created', '[created] + :inc', [':inc' => 5])->condition('type', 'page'));
$record('update_expression_and_field', $db->update('rupal_test_node')->fields(['status' => 1, 'title' => 'X'])->expression('created', '[created] * 2')->condition('nid', 4));
$record('update_no_condition', $db->update('rupal_test_copy')->fields(['title' => 'all']));
$sub = $db->select('rupal_test_users', 'u');
$sub->addExpression('MAX([u].[uid])');
$record('update_expression_subquery', $db->update('rupal_test_node')->expression('uid', $sub)->condition('nid', 5));

// ---------------------------------------------------------------------------
// Merge and Upsert.
// ---------------------------------------------------------------------------
$record('merge_insert', $db->merge('rupal_test_kv')->keys(['collection' => 'state', 'name' => 'merge.new'])->fields(['value' => 's:3:"new";']));
$record('merge_update', $db->merge('rupal_test_kv')->keys(['collection' => 'state', 'name' => 'merge.new'])->fields(['value' => 's:3:"upd";']));
$record('merge_insert_update_fields', $db->merge('rupal_test_users')->key('uid', 20)->insertFields(['uid' => 20, 'name' => 'merged'])->updateFields(['name' => 'merged2']));
$record('merge_expression', $db->merge('rupal_test_node')->key('nid', 1)->fields(['title' => 'Merged'])->expression('created', '[created] + :d', [':d' => 1]));
$q = $db->upsert('rupal_test_kv')->key('name')->fields(['collection', 'name', 'value']);
$q->values(['state', 'upsert.a', 'A']);
$q->values(['collection' => 'state', 'name' => 'upsert.b', 'value' => 'B']);
$record('upsert_multi', $q, FALSE);
$q = $db->upsert('rupal_test_users')->key('uid')->fields(['uid', 'name']);
$q->values([30, 'u30']);
$q->values([1, 'admin2']);
$record('upsert_users', $q);
$q = $db->upsert('rupal_test_users')->key('uid')->fields(['uid']);
$q->values([31]);
$record('upsert_key_only', $q);

// ---------------------------------------------------------------------------
// Delete and truncate.
// ---------------------------------------------------------------------------
$record('delete_condition', $db->delete('rupal_test_node')->condition('nid', 6));
$record('delete_in', $db->delete('rupal_test_users')->condition('uid', [30, 31], 'IN'));
$record('delete_all', $db->delete('rupal_test_kv'));
$record('truncate', $db->truncate('rupal_test_copy'));
$record('delete_prefixed', $dbp->delete('rupal_test_node')->condition('nid', 1), FALSE, $dbp);
$record('truncate_prefixed', $dbp->truncate('rupal_test_node'), FALSE, $dbp);
$record('update_prefixed', $dbp->update('rupal_test_node')->fields(['status' => 1])->condition('nid', 1), FALSE, $dbp);
$record('insert_prefixed', $dbp->insert('rupal_test_node')->fields(['title' => 'x']), FALSE, $dbp);

// Final table contents (for live result checks).
foreach (['rupal_test_node', 'rupal_test_users', 'rupal_test_kv', 'rupal_test_copy'] as $t) {
  $rows = [];
  $order = match ($t) {
    'rupal_test_node' => 'nid', 'rupal_test_users' => 'uid', default => 'name',
  };
  if ($t === 'rupal_test_copy') {
    $order = 'nid';
  }
  foreach ($db->query("SELECT * FROM {" . $t . "} ORDER BY [$order]")->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $row) {
    $rows[] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $row);
  }
  $fixture['final_rows'][$t] = $rows;
  $schema->dropTable($t);
}

// ---------------------------------------------------------------------------
// Schema API with value objects (SchemaDefinition).
// ---------------------------------------------------------------------------
$tables = [
  new Table(
    name: 'rupal_test_schema_types',
    description: 'Rupal schema type test; all types',
    columns: [
      Column::serial('id', description: 'Primary ID'),
      Column::int('i_tiny', size: ColumnSize::Tiny, notNull: TRUE, default: new IntValue(0)),
      Column::int('i_small', size: ColumnSize::Small, unsigned: TRUE),
      Column::int('i_medium', size: ColumnSize::Medium, notNull: FALSE),
      Column::int('i_normal', unsigned: TRUE, notNull: TRUE, default: new IntValue(7)),
      Column::int('i_big', size: ColumnSize::Big, notNull: TRUE, default: new IntValue(0)),
      Column::varchar('v', length: 255, notNull: TRUE, default: new StringValue('')),
      Column::varcharAscii('va', length: 64),
      Column::varchar('vb', length: 32, binary: TRUE),
      Column::char('c', length: 2, notNull: TRUE, default: new StringValue("en")),
      Column::text('t_tiny', size: ColumnSize::Tiny),
      Column::text('t_medium', size: ColumnSize::Medium),
      Column::text('t_big', size: ColumnSize::Big, notNull: TRUE),
      Column::text('t', description: "It's text"),
      Column::blob('b'),
      Column::blob('b_big', size: ColumnSize::Big, notNull: TRUE),
      Column::numeric('n', precision: 10, scale: 2, notNull: TRUE, default: new FloatValue(0.5)),
      Column::float('f'),
      Column::float('f_big', size: ColumnSize::Big, unsigned: TRUE),
    ],
    primaryKey: new PrimaryKey(['id']),
  ),
  new Table(
    name: 'rupal_test_schema_keys',
    columns: [
      Column::varchar('a', length: 255, notNull: TRUE, default: new StringValue('')),
      Column::varcharAscii('b', length: 255, notNull: TRUE, default: new StringValue('')),
      Column::int('c', notNull: TRUE, default: new IntValue(0)),
      Column::text('d'),
      Column::varchar('e', length: 100),
    ],
    primaryKey: new PrimaryKey(['a', 'c']),
    uniqueKeys: [new UniqueKey('b_c', ['b', 'c'])],
    indexes: [
      new Index('a_idx', ['a']),
      new Index('d_prefix', [['d', 30]]),
      new Index('multi', ['c', ['a', 100], 'e']),
    ],
  ),
  new Table(
    name: 'rupal_test_schema_big',
    columns: [
      Column::serial('id', size: ColumnSize::Big),
      Column::varchar('name', length: 32, binary: FALSE, notNull: TRUE, default: new StringValue("it's")),
    ],
    primaryKey: new PrimaryKey(['id']),
    uniqueKeys: [new UniqueKey('name', ['name'])],
  ),
];

$introspect = function (string $table) use ($db) {
  $driver = $db->driver();
  $out = [];
  if ($driver === 'mysql') {
    foreach ($db->query("SELECT column_name AS name, column_type AS type, is_nullable AS nullable, column_default AS dflt, extra AS extra, collation_name AS coll, column_comment AS comment FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = :t ORDER BY ordinal_position", [':t' => $table])->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['columns'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
    foreach ($db->query("SELECT index_name AS name, column_name AS col, sub_part AS sub, non_unique AS non_unique FROM information_schema.statistics WHERE table_schema = DATABASE() AND table_name = :t ORDER BY index_name, seq_in_index", [':t' => $table])->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['indexes'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
  }
  elseif ($driver === 'pgsql') {
    foreach ($db->query("SELECT column_name AS name, data_type AS type, character_maximum_length AS len, numeric_precision AS prec, numeric_scale AS scale, is_nullable AS nullable, column_default AS dflt FROM information_schema.columns WHERE table_schema = 'public' AND table_name = :t ORDER BY ordinal_position", [':t' => $table])->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['columns'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
    foreach ($db->query("SELECT indexname AS name, indexdef AS def FROM pg_indexes WHERE schemaname = 'public' AND tablename = :t ORDER BY indexname", [':t' => $table])->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['indexes'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
  }
  else {
    foreach ($db->query("PRAGMA table_info([" . $table . "])")->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['columns'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
    foreach ($db->query("SELECT name, sql FROM sqlite_master WHERE tbl_name = :t AND type = 'index' ORDER BY name", [':t' => $table])->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $r) {
      $out['indexes'][] = array_map(fn($v) => $v === NULL ? NULL : (string) $v, $r);
    }
  }
  return $out;
};

$createTableSql = new \ReflectionMethod($schema, 'createTableSql');
foreach ($tables as $table) {
  if ($schema->tableExists($table->name)) {
    $schema->dropTable($table->name);
  }
  $spec = $table->toArray();
  $statements = $createTableSql->invoke($schema, $table->name, $spec);
  $pstatements = $createTableSql->invoke($dbp->schema(), $table->name, $spec);
  Database::startLog('create', 'rupal');
  $schema->createTableFromDefinition(\Drupal\Core\Database\SchemaDefinition\SchemaDefinitionType::Test, 'rupal', $table);
  $log = Database::getLog('create', 'rupal');
  $fixture['schema'][] = [
    'table' => $table->name,
    'spec' => json_decode(json_encode($spec), TRUE),
    'statements' => $statements,
    'statements_sql' => array_map(fn($s) => $preprocess->call($db, $s), $statements),
    'statements_prefixed_sql' => array_map(fn($s) => $preprocess->call($dbp, $s), $pstatements),
    'executed' => array_map(fn($l) => ['sql' => $l['query'], 'args' => rupal_norm($l['args'] ?? [])], $log),
    'introspection' => $introspect($table->name),
  ];
}

// Schema operations on rupal_test_schema_keys.
$ops = [];
$op = function (string $name, callable $fn) use (&$ops) {
  Database::startLog($name, 'rupal');
  try {
    $r = $fn();
    $result = is_bool($r) ? $r : ($r === NULL ? NULL : (string) $r);
    $err = NULL;
  }
  catch (\Throwable $e) {
    $result = NULL;
    $err = get_class($e) . ': ' . $e->getMessage();
  }
  $log = Database::getLog($name, 'rupal');
  $ops[] = [
    'name' => $name,
    'result' => $result,
    'error' => $err,
    'executed' => array_map(fn($l) => ['sql' => $l['query'], 'args' => rupal_norm($l['args'] ?? [])], $log),
  ];
};
$t = 'rupal_test_schema_keys';
$op('table_exists_true', fn() => $schema->tableExists($t));
$op('table_exists_false', fn() => $schema->tableExists('rupal_test_missing'));
$op('field_exists_true', fn() => $schema->fieldExists($t, 'c'));
$op('field_exists_false', fn() => $schema->fieldExists($t, 'zz'));
$op('index_exists_true', fn() => $schema->indexExists($t, 'a_idx'));
$op('index_exists_false', fn() => $schema->indexExists($t, 'nope'));
$op('add_field', fn() => $schema->addField($t, 'f_new', ['type' => 'int', 'not null' => FALSE, 'default' => 5]));
$op('add_field_varchar', fn() => $schema->addField($t, 'g_new', ['type' => 'varchar', 'length' => 20, 'not null' => TRUE, 'default' => 'x']));
$op('add_index', fn() => $schema->addIndex($t, 'f_new_idx', ['f_new'], ['fields' => ['f_new' => ['type' => 'int']]]));
$op('add_index_prefix', fn() => $schema->addIndex($t, 'e_prefix', [['e', 10]], ['fields' => ['e' => ['type' => 'varchar', 'length' => 100]]]));
$op('drop_index', fn() => $schema->dropIndex($t, 'f_new_idx'));
$op('drop_index_missing', fn() => $schema->dropIndex($t, 'f_new_idx'));
$op('drop_field', fn() => $schema->dropField($t, 'g_new'));
$op('drop_field_missing', fn() => $schema->dropField($t, 'g_new'));
$op('introspect_after', fn() => json_encode($introspect($t)));
$op('drop_table', fn() => $schema->dropTable($t));
$op('drop_table_missing', fn() => $schema->dropTable($t));
$fixture['schema_ops'] = $ops;

foreach ($tables as $table) {
  if ($schema->tableExists($table->name)) {
    $schema->dropTable($table->name);
  }
}

file_put_contents($out, json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n");
echo "wrote $out: " . count($fixture['queries']) . " queries, " . count($fixture['schema']) . " tables, " . count($ops) . " schema ops\n";
