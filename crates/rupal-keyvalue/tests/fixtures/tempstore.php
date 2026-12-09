<?php

/**
 * @file
 * Golden fixture for the Rupal TempStore: one operation sequence on
 * PrivateTempStore and SharedTempStore (key_value_expire + semaphore with
 * the prefix "rupal_test_ts_"), the results and the final rows.
 *
 * Run inside a DDEV reference site (see generate-tempstore.sh):
 *   drush php:script tempstore.php -- <out.json> [sqlite:<file>]
 */

use Drupal\Component\Datetime\TimeInterface;
use Drupal\Component\Serialization\PhpSerialize;
use Drupal\Core\Database\Database;
use Drupal\Core\KeyValueStore\KeyValueDatabaseExpirableFactory;
use Drupal\Core\Lock\DatabaseLockBackend;
use Drupal\Core\Session\AccountProxy;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\Core\Session\UserSession;
use Drupal\Core\TempStore\PrivateTempStoreFactory;
use Drupal\Core\TempStore\SharedTempStoreFactory;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\RequestStack;
use Symfony\Component\HttpFoundation\Session\Session;
use Symfony\Component\HttpFoundation\Session\Storage\MockArraySessionStorage;

$args = $extra ?? [];
$out = $args[0] ?? '/tmp/rupal-ts-fixture.json';
$sqlite = NULL;
if (isset($args[1]) && str_starts_with($args[1], 'sqlite:')) {
  $sqlite = substr($args[1], 7);
}
$info = Database::getConnectionInfo('default')['default'];
if ($sqlite !== NULL) {
  @unlink($sqlite);
  @unlink($sqlite . '-rupal_test_ts_');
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
$info['prefix'] = 'rupal_test_ts_';
Database::addConnectionInfo('rupal_ts', 'default', $info);
$db = Database::getConnection('default', 'rupal_ts');
foreach (['key_value_expire', 'semaphore'] as $table) {
  if ($db->schema()->tableExists($table)) {
    $db->schema()->dropTable($table);
  }
}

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

$serializer = new PhpSerialize();
$kv = new KeyValueDatabaseExpirableFactory($serializer, $db, $time);
$lock = new DatabaseLockBackend($db);

// One request; its REQUEST_TIME follows $time.
$request = new Request();
$request->setSession(new Session(new MockArraySessionStorage()));
$stack = new RequestStack();
$stack->push($request);
$at = function (int $t) use ($time, $request) {
  $time->t = $t;
  $request->server->set('REQUEST_TIME', $t);
};
$user = new AccountProxy(new \Symfony\Component\EventDispatcher\EventDispatcher());
$as = function (int $uid) use ($user) {
  $user->setAccount($uid ? new UserSession(['uid' => $uid]) : new AnonymousUserSession());
};

$results = [];
$r = function (string $op, $value) use (&$results) {
  $results[] = [$op, json_decode(json_encode($value))];
};
$meta = fn($lock) => $lock ? [$lock->getOwnerId(), $lock->getUpdated()] : NULL;

$private = new PrivateTempStoreFactory($kv, $lock, $user, $stack, 604800);
$shared = new SharedTempStoreFactory($kv, $lock, $stack, $user, 604800);

// --- private ---------------------------------------------------------------
$at(T0);
$as(1);
$p1 = $private->get('rupal_p');
$p1->set('a', ['x' => 1]);
$r('p1.get(a)', $p1->get('a'));
$r('p1.getMetadata(a)', $meta($p1->getMetadata('a')));
$as(2);
$r('p2.get(a)', $p1->get('a'));
$r('p2.delete(a)', $p1->delete('a'));
$at(T0 + 5);
$p1->set('a', 'two');
$r('p2.get(a) own', $p1->get('a'));
$as(1);
$r('p1.delete(a)', $p1->delete('a'));
$r('p1.get(a) deleted', $p1->get('a'));
$r('p1.getMetadata(a) deleted', $meta($p1->getMetadata('a')));
$p1->set('keep', [TRUE, NULL, 1.5, 'ü']);
// Anonymous: a fixed session owner.
$as(0);
$request->getSession()->set('core.tempstore.private.owner', 'anon-owner-1');
$p1->set('k', 5);
$r('anon.get(k)', $p1->get('k'));
$r('anon.getMetadata(k)', $meta($p1->getMetadata('k')));
$request->getSession()->remove('core.tempstore.private.owner');
$r('anon (no owner).get(k)', $p1->get('k'));
$r('anon (no owner).delete(k)', $p1->delete('k'));

// --- shared ----------------------------------------------------------------
$at(T0);
$as(1);
$s1 = $shared->get('rupal_s');
$r('s1.setIfNotExists(a, v1)', $s1->setIfNotExists('a', 'v1'));
$r('s1.setIfNotExists(a, v2)', $s1->setIfNotExists('a', 'v2'));
$as(2);
$s2 = $shared->get('rupal_s');
$r('s2.get(a)', $s2->get('a'));
$r('s2.getIfOwner(a)', $s2->getIfOwner('a'));
$r('s2.setIfOwner(a, v3)', $s2->setIfOwner('a', 'v3'));
$r('s2.deleteIfOwner(a)', $s2->deleteIfOwner('a'));
$as(1);
$at(T0 + 10);
$r('s1.setIfOwner(a, v4)', $s1->setIfOwner('a', 'v4'));
$r('s1.getMetadata(a)', $meta($s1->getMetadata('a')));
$s1str = $shared->get('rupal_s', '1');
$r('s(owner "1").getIfOwner(a)', $s1str->getIfOwner('a'));
$s1->set('b', [1, 2]);
$r('s1.get(b)', $s1->get('b'));
$s1->delete('b');
$r('s1.get(b) deleted', $s1->get('b'));
$r('s1.deleteIfOwner(zz)', $s1->deleteIfOwner('zz'));
$r('s1.setIfOwner(new)', $s1->setIfOwner('new', ['n' => 1]));
$as(0);
$anon = $shared->get('rupal_s', 'anon-s');
$r('anon.setIfNotExists(c)', $anon->setIfNotExists('c', TRUE));
$r('session shared owner', $request->getSession()->get('core.tempstore.shared.owner'));
$anon->set('d', 'dd');
$r('anon.getIfOwner(d)', $anon->getIfOwner('d'));

// --- expire ----------------------------------------------------------------
$as(1);
$at(T0);
$short = new SharedTempStoreFactory($kv, $lock, $stack, $user, 100);
$x = $short->get('rupal_x');
$x->set('e', 1);
$at(T0 + 50);
$r('x.get(e) before expire', $x->get('e'));
$at(T0 + 200);
$r('x.get(e) after expire', $x->get('e'));
$r('x.setIfNotExists(e) after expire', $x->setIfNotExists('e', 2));

// --- final rows ------------------------------------------------------------
$rows = [];
foreach ($db->query('SELECT [collection], [name], [value], [expire] FROM {key_value_expire} ORDER BY [collection], [name]')->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative) as $row) {
  $rows[] = [$row['collection'], $row['name'], json_decode(json_encode(unserialize($row['value']))), (int) $row['expire']];
}
$semaphore = (int) $db->query('SELECT COUNT(*) FROM {semaphore}')->fetchField();
foreach (['key_value_expire', 'semaphore'] as $table) {
  $db->schema()->dropTable($table);
}
$fixture = ['driver' => $db->driver(), 'results' => $results, 'rows' => $rows, 'semaphore_rows' => $semaphore];
file_put_contents($out, json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION) . "\n");
echo "wrote $out\n";
