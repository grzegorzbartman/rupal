<?php

/**
 * @file
 * Golden fixtures for rupal-keyvalue, rupal-cache (storage) and rupal-logger:
 * the schema of the runtime tables (createTableSql() per driver) and the final
 * table rows after one operation sequence per PHP class.
 *
 * Run inside a DDEV reference site (see generate.sh):
 *   drush php:script generate.php -- <out.json> [sqlite:<file>]
 * Without the sqlite argument the script uses the site's own database. All
 * tables get the prefix "rupal_test_" (a prefixed connection); the site's
 * real tables are not touched.
 */

use Drupal\Component\Datetime\TimeInterface;
use Drupal\Component\Serialization\PhpSerialize;
use Drupal\Core\Cache\CacheBackendInterface;
use Drupal\Core\Cache\DatabaseBackend as CacheDatabaseBackend;
use Drupal\Core\Cache\DatabaseCacheTagsChecksum;
use Drupal\Core\Database\Database;
use Drupal\Core\Flood\DatabaseBackend as FloodDatabaseBackend;
use Drupal\Core\KeyValueStore\DatabaseStorage;
use Drupal\Core\KeyValueStore\DatabaseStorageExpirable;
use Drupal\Core\KeyValueStore\KeyValueDatabaseExpirableFactory;
use Drupal\Core\Lock\DatabaseLockBackend;
use Drupal\Core\Logger\LogMessageParser;
use Drupal\Core\Logger\RfcLogLevel;
use Drupal\Core\Queue\DatabaseQueue;
use Drupal\dblog\Logger\DbLog;

$args = $extra ?? [];
$out = $args[0] ?? '/tmp/rupal-kv-fixture.json';
$sqlite = NULL;
if (isset($args[1]) && str_starts_with($args[1], 'sqlite:')) {
  $sqlite = substr($args[1], 7);
}

$info = Database::getConnectionInfo('default')['default'];
if ($sqlite !== NULL) {
  @unlink($sqlite);
  @unlink($sqlite . '-rupal_test_');
  // The sqlite module is not enabled on the reference site.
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
// dblog classes are not autoloaded when dblog is not enabled.
spl_autoload_register(function ($class) {
  $ns = 'Drupal\\dblog\\';
  if (str_starts_with($class, $ns)) {
    $file = DRUPAL_ROOT . '/core/modules/dblog/src/' . str_replace('\\', '/', substr($class, strlen($ns))) . '.php';
    if (is_file($file)) {
      require $file;
    }
  }
});
require_once DRUPAL_ROOT . '/core/modules/dblog/dblog.install';

$info['prefix'] = 'rupal_test_';
Database::addConnectionInfo('rupal_kv', 'default', $info);
$db = Database::getConnection('default', 'rupal_kv');
$schema = $db->schema();

const T0 = 1767225600;

$time = new class implements TimeInterface {
  public float $t = T0;

  public function getRequestTime() {
    return (int) floor($this->t);
  }

  public function getRequestMicroTime() {
    return $this->t;
  }

  public function getCurrentTime() {
    return (int) floor($this->t);
  }

  public function getCurrentMicroTime() {
    return $this->t;
  }

};
// DatabaseQueue reads \Drupal::time().
// With the rupal_parity module, datetime.time is an alias of the decorator
// rupal_parity.time: set() on the alias does not change what get() returns.
\Drupal::getContainer()->set('datetime.time', $time);
if (\Drupal::getContainer()->has('rupal_parity.time')) {
  \Drupal::getContainer()->set('rupal_parity.time', $time);
}
if (\Drupal::time() !== $time) {
  throw new \RuntimeException('Cannot replace the datetime.time service.');
}

$serializer = new PhpSerialize();
$checksum = new DatabaseCacheTagsChecksum($db);
$cache = new CacheDatabaseBackend($db, $checksum, 'rupal', $serializer, $time);

$definitions = [
  'cache_rupal' => $cache->schemaDefinition(),
  'cachetags' => $checksum->schemaDefinition(),
  'key_value' => DatabaseStorage::schemaDefinition(),
  'key_value_expire' => DatabaseStorageExpirable::schemaDefinition(),
  'semaphore' => (new DatabaseLockBackend($db))->schemaDefinition(),
  'queue' => (new DatabaseQueue('x', $db))->schemaDefinition(),
  'flood' => (new FloodDatabaseBackend($db, \Drupal::requestStack(), $time))->schemaDefinition(),
  'watchdog' => dblog_schema()['watchdog'],
];

$preprocess = function (string $sql) {
  return $this->preprocessStatement($sql, []);
};
$createTableSql = new \ReflectionMethod($schema, 'createTableSql');

$fixture = ['driver' => $db->driver(), 'tables' => [], 'results' => [], 'rows' => []];

// Remove tables of an earlier run.
foreach (array_keys($definitions) as $name) {
  if ($schema->tableExists($name)) {
    $schema->dropTable($name);
  }
}

foreach ($definitions as $name => $spec) {
  $statements = $createTableSql->invoke($schema, $name, $spec);
  $fixture['tables'][$name] = [
    'spec' => json_decode(json_encode($spec), TRUE),
    'statements' => $statements,
    'statements_sql' => array_map(fn($s) => $preprocess->call($db, $s), $statements),
  ];
}

/**
 * A PHP value as JSON data (booleans, null, ints, floats, strings, arrays).
 */
function rupal_kv_json($v) {
  return json_decode(json_encode($v));
}

$results = [];
$r = function (string $op, $value) use (&$results) {
  $results[] = [$op, rupal_kv_json($value)];
};

// --- key_value -------------------------------------------------------------
$kv = new DatabaseStorage('rupal_c1', $serializer, $db);
$kv->set('a', 1);
$kv->set('b', ['x' => 'y', 'n' => [1, 2]]);
$kv->setMultiple(['c' => 'str', 'd' => TRUE]);
$r('kv.setIfNotExists(a)', $kv->setIfNotExists('a', 5));
$r('kv.setIfNotExists(e)', $kv->setIfNotExists('e', NULL));
$kv->rename('b', 'b2');
$kv->delete('c');
$r('kv.has(a)', $kv->has('a'));
$r('kv.has(c)', $kv->has('c'));
$r('kv.get(a)', $kv->get('a'));
$r('kv.get(zz, default)', $kv->get('zz', 'dflt'));
$r('kv.getMultiple', $kv->getMultiple(['a', 'b2', 'zz', 'e']));
$all = $kv->getAll();
ksort($all);
$r('kv.getAll', $all);
$keys = iterator_to_array($kv->getAllKeys());
sort($keys);
$r('kv.getAllKeys', $keys);
$kv2 = new DatabaseStorage('rupal_c2', $serializer, $db);
$kv2->set('a', 'other');
$kv2->set('q', 'gone');
$kv2->deleteMultiple(['q']);
$kv3 = new DatabaseStorage('rupal_c3', $serializer, $db);
$kv3->setMultiple(['x' => 1, 'y' => 2]);
$kv3->deleteAll();
$r('kv3.getAll', $kv3->getAll());

// --- key_value_expire ------------------------------------------------------
$time->t = T0;
$kve = new DatabaseStorageExpirable('rupal_e', $serializer, $db, $time);
$kve->setWithExpire('a', 'v', 100);
$kve->setWithExpire('b', 'w', 10);
$r('kve.setWithExpireIfNotExists(a)', $kve->setWithExpireIfNotExists('a', 'z', 100));
$kve->setMultipleWithExpire(['c' => 1, 'd' => 2], 50);
$time->t = T0 + 20;
$r('kve.has(b)', $kve->has('b'));
$r('kve.has(a)', $kve->has('a'));
$all = $kve->getAll();
ksort($all);
$r('kve.getAll', $all);
$r('kve.getMultiple', $kve->getMultiple(['a', 'b', 'c']));
$r('kve.setWithExpireIfNotExists(b)', $kve->setWithExpireIfNotExists('b', 'new', 5));
$time->t = T0 + 60;
$keys = iterator_to_array($kve->getAllKeys());
sort($keys);
$r('kve.getAllKeys', $keys);
(new KeyValueDatabaseExpirableFactory($serializer, $db, $time))->garbageCollection();

// --- semaphore -------------------------------------------------------------
$lock1 = new DatabaseLockBackend($db);
$lock2 = new DatabaseLockBackend($db);
$owners = [$lock1->getLockId() => 'lock1', $lock2->getLockId() => 'lock2'];
$r('lock1.acquire(a)', $lock1->acquire('a', 30));
$r('lock1.acquire(a) again', $lock1->acquire('a', 60));
$r('lock2.acquire(a)', $lock2->acquire('a'));
$r('lock2.lockMayBeAvailable(a)', $lock2->lockMayBeAvailable('a'));
$r('lock1.acquire(b, 0)', $lock1->acquire('b', 0.0));
// The lock of b expires after 1 ms (DatabaseLockBackend uses microtime()).
usleep(20000);
$r('lock2.lockMayBeAvailable(b)', $lock2->lockMayBeAvailable('b'));
$r('lock2.acquire(b)', $lock2->acquire('b'));
$lock1->release('a');
$r('lock2.acquire(a)', $lock2->acquire('a'));
$long = str_repeat('long-lock-name-', 20);
$r('lock1.acquire(long)', $lock1->acquire($long));
$r('lock1.acquire(non-ascii)', $lock1->acquire('lock-ü'));
$r('lock1.acquire(c)', $lock1->acquire('c'));
$lock2->releaseAll();

// --- queue -----------------------------------------------------------------
$time->t = T0;
$q = new DatabaseQueue('rupal_q', $db);
$i1 = $q->createItem(['a' => 1]);
$i2 = $q->createItem('s');
$i3 = $q->createItem(3);
$b = new DatabaseQueue('drupal_batch:7', $db);
$b->createItem(['batch' => TRUE]);
$r('queue.ids', [$i1, $i2, $i3]);
$r('queue.numberOfItems', $q->numberOfItems());
$c1 = $q->claimItem(30);
$r('queue.claim1', [$c1->item_id, $c1->data, $c1->created]);
$c2 = $q->claimItem(60);
$r('queue.claim2', [$c2->item_id, $c2->data, $c2->created]);
$r('queue.releaseItem', $q->releaseItem($c1));
$c3 = $q->claimItem(10);
$r('queue.claim3', [$c3->item_id, $c3->data]);
$q->deleteItem($c2);
$time->t = T0 + 20;
$q->garbageCollection();
$item3 = (object) ['item_id' => $i3];
$r('queue.delayItem', $q->delayItem($item3, 500));
$r('queue.numberOfItems after', $q->numberOfItems());
$q2 = new DatabaseQueue('rupal_q2', $db);
$q2->createItem('x');
$q2->deleteQueue();
$r('queue2.numberOfItems', $q2->numberOfItems());
$time->t = T0 + 864001 + 10;
$q->garbageCollection();
$c4 = $q->claimItem(30);
$r('queue.claim4', [$c4->item_id, $c4->data]);

// --- flood -----------------------------------------------------------------
$time->t = T0;
$flood = new FloodDatabaseBackend($db, \Drupal::requestStack(), $time);
$flood->register('ev', 3600, 'id1');
$flood->register('ev', 3600, 'id1');
$flood->register('ev', 3600, 'id1');
$flood->register('ev', 60, 'id2');
$flood->register('other', 3600, 'pfx-1');
$flood->register('other', 3600, 'pfx-2');
$flood->register('other', 3600, 'pfxno');
$r('flood.isAllowed(ev, 3)', $flood->isAllowed('ev', 3, 3600, 'id1'));
$r('flood.isAllowed(ev, 4)', $flood->isAllowed('ev', 4, 3600, 'id1'));
$time->t = T0 + 120;
$r('flood.isAllowed(ev, 1, 60, id2)', $flood->isAllowed('ev', 1, 60, 'id2'));
$r('flood.isAllowed(ev, 1, 3600, id2)', $flood->isAllowed('ev', 1, 3600, 'id2'));
$flood->clear('ev', 'id1');
$flood->clearByPrefix('other', 'pfx');
$flood->register('ev', 10, 'id3');
$time->t = T0 + 3000;
$flood->garbageCollection();

// --- cache -----------------------------------------------------------------
$time->t = T0;
$long_cid = str_repeat('cid-', 80);
$cache->set('a', 'string data');
$cache->set('b', ['x' => 1], T0 + 100, ['tag2', 'tag1', 'tag1']);
$cache->set('c', 5, CacheBackendInterface::CACHE_PERMANENT, ['tag1']);
$cache->set($long_cid, 'long');
$cache->set('cid-ü', 'unicode');
$cache->set('sp ', 'space');
$cache->setMultiple([
  'm1' => ['data' => 'one', 'tags' => ['tag3']],
  'm2' => ['data' => 'two', 'expire' => T0 + 5],
]);
$get = function ($cid, $allow_invalid = FALSE) use ($cache) {
  $item = $cache->get($cid, $allow_invalid);
  return $item ? ['cid' => $item->cid, 'data' => $item->data, 'expire' => (int) $item->expire, 'tags' => $item->tags, 'valid' => $item->valid, 'checksum' => $item->checksum] : FALSE;
};
$r('cache.get(a)', $get('a'));
$r('cache.get(b)', $get('b'));
$r('cache.get(long)', $get($long_cid));
$r('cache.get(unicode)', $get('cid-ü'));
$r('cache.get(sp )', $get('sp '));
$checksum->invalidateTags(['tag1']);
$checksum->invalidateTags(['tag1']);
$checksum->reset();
$checksum->invalidateTags(['tag1', 'tag3']);
$r('cache.get(c)', $get('c'));
$r('cache.get(c, allow_invalid)', $get('c', TRUE));
$cache->set('d', 'after', CacheBackendInterface::CACHE_PERMANENT, ['tag1']);
$r('cache.get(d)', $get('d'));
$cache->invalidate('a');
$r('cache.get(a) invalidated', $get('a'));
$cids = ['a', 'b', 'zz', 'm1'];
$found = $cache->getMultiple($cids);
$r('cache.getMultiple found', array_keys($found));
$r('cache.getMultiple misses', array_values($cids));
$time->t = T0 + 200;
$r('cache.get(b) expired', $get('b'));
$cache->garbageCollection();
$cache->delete('sp ');
$cache->deleteMultiple(['m1']);

// --- watchdog --------------------------------------------------------------
$schema->createTable('watchdog', $definitions['watchdog']);
$dblog = new DbLog($db, new LogMessageParser());
$base = [
  'uid' => 3,
  'channel' => 'rupal_test',
  'link' => '',
  'request_uri' => 'http://example.com/x?y=1',
  'referer' => '',
  'ip' => '127.0.0.1',
  'timestamp' => T0,
];
$dblog->log(RfcLogLevel::ERROR, 'User {name} did %thing with @x and :url', [
  'name' => 'bob',
  '%thing' => 'stuff',
  '@x' => 5,
  'not' => 'ignored',
  ':url' => 'http://x.example/',
  '@b' => TRUE,
  '@n' => NULL,
  '@f' => 1.5,
  '@arr' => [1],
] + $base);
$dblog->log(RfcLogLevel::NOTICE, 'Plain @a message', ['@a' => 'ü'] + ['channel' => str_repeat('c', 70), 'link' => '<a href="/x">view</a>'] + $base);
$dblog->log(RfcLogLevel::DEBUG, 'No placeholders {a', ['a' => 'x', 'uid' => 0] + $base);

$fixture['results'] = $results;

// --- final rows ------------------------------------------------------------
$fetch = function (string $sql) use ($db) {
  return $db->query($sql)->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative);
};
$rows = [];
foreach ($fetch('SELECT [collection], [name], [value] FROM {key_value} ORDER BY [collection], [name]') as $row) {
  $rows['key_value'][] = [$row['collection'], $row['name'], rupal_kv_json(unserialize($row['value']))];
}
foreach ($fetch('SELECT [collection], [name], [value], [expire] FROM {key_value_expire} ORDER BY [collection], [name]') as $row) {
  $rows['key_value_expire'][] = [$row['collection'], $row['name'], rupal_kv_json(unserialize($row['value'])), (int) $row['expire']];
}
foreach ($fetch('SELECT [name], [value] FROM {semaphore} ORDER BY [name]') as $row) {
  $rows['semaphore'][] = [$row['name'], $owners[$row['value']] ?? $row['value']];
}
foreach ($fetch('SELECT [item_id], [name], [data], [expire], [created] FROM {queue} ORDER BY [item_id]') as $row) {
  $rows['queue'][] = [(int) $row['item_id'], $row['name'], rupal_kv_json(unserialize($row['data'])), (int) $row['expire'], (int) $row['created']];
}
foreach ($fetch('SELECT [fid], [event], [identifier], [timestamp], [expiration] FROM {flood} ORDER BY [fid]') as $row) {
  $rows['flood'][] = [(int) $row['fid'], $row['event'], $row['identifier'], (int) $row['timestamp'], (int) $row['expiration']];
}
foreach ($fetch('SELECT [cid], [data], [expire], [serialized], [tags], [checksum] FROM {cache_rupal} ORDER BY [cid]') as $row) {
  // Data of serialized rows is PHP format here and Rust format in Rupal.
  $data = $row['serialized'] ? NULL : $row['data'];
  $rows['cache_rupal'][] = [$row['cid'], $data, (int) $row['expire'], (int) $row['serialized'], $row['tags'], $row['checksum']];
}
foreach ($fetch('SELECT [tag], [invalidations] FROM {cachetags} ORDER BY [tag]') as $row) {
  $rows['cachetags'][] = [$row['tag'], (int) $row['invalidations']];
}
foreach ($fetch('SELECT * FROM {watchdog} ORDER BY [wid]') as $row) {
  $rows['watchdog'][] = [
    (int) $row['wid'], (int) $row['uid'], $row['type'], $row['message'], base64_encode($row['variables']),
    (int) $row['severity'], $row['link'], $row['location'], $row['referer'], $row['hostname'], (int) $row['timestamp'],
  ];
}
$fixture['rows'] = $rows;

foreach (array_keys($definitions) as $name) {
  if ($schema->tableExists($name)) {
    $schema->dropTable($name);
  }
}

file_put_contents($out, json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
echo "wrote $out\n";
