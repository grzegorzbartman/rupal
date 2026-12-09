<?php

/**
 * @file
 * Golden fixtures for rupal-password (Drupal 12.0.0-rc1, PHP 8.5).
 *
 * Run with Drush in a DDEV reference site:
 *   ddev drush php:script rupal-spikes/rupal-pw-passwords.php -- <out.json> [verify.json]
 *
 * Without a second argument: writes hashes of many passwords in many formats
 * (argon2id, argon2i, bcrypt $2y$/$2a$/$2b$, phpass $S$/$P$/$H$, U$-prefixed
 * MD5-upgraded hashes, malformed hashes) with the results of
 * PhpassHashedPassword::check() (phpass decorating PhpPassword('argon2id'))
 * and PhpPassword::needsRehash(), plus the real users_field_data.pass rows of
 * the site.
 *
 * With a second argument (a JSON list of {"password_b64", "hash"} made by
 * Rupal): writes password_verify() and needsRehash() of each Rupal hash.
 *
 * Passwords are base64 (they can hold NUL and bytes that are not UTF-8). Nothing on the site is changed.
 */

use Drupal\Core\Password\PhpassHashedPasswordBase;
use Drupal\Core\Password\PhpPassword;
use Drupal\phpass\Password\PhpassHashedPassword;

// The phpass module is not enabled on the reference sites: load its class.
require_once DRUPAL_ROOT . '/core/modules/phpass/src/Password/PhpassHashedPassword.php';

$out = realpath(dirname($extra[0])) . '/' . basename($extra[0]);
$verify_in = isset($extra[1]) ? realpath($extra[1]) : NULL;

// The core password service as core.services.yml configures it.
$core = new PhpPassword('argon2id', []);
// The phpass module decorates it (the module is not enabled on the reference
// site; the class is used directly).
$phpass = new PhpassHashedPassword($core);
$bcrypt12 = new PhpPassword('2y', []);

if ($verify_in) {
  $rows = [];
  foreach (json_decode(file_get_contents($verify_in), TRUE, 512, JSON_THROW_ON_ERROR) as $case) {
    $pw = base64_decode($case['password_b64']);
    $rows[] = [
      'password_b64' => $case['password_b64'],
      'hash' => $case['hash'],
      'password_verify' => password_verify($pw, $case['hash']),
      'check' => $phpass->check($pw, $case['hash']),
      'check_wrong' => $phpass->check($pw . 'x', $case['hash']),
      'needs_rehash' => $core->needsRehash($case['hash']),
      'info' => password_get_info($case['hash']),
    ];
  }
  file_put_contents($out, json_encode($rows, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR) . "\n");
  echo count($rows) . " Rupal hashes checked\n";
  return;
}

/**
 * Exposes the protected phpass crypt() to make legacy hashes.
 */
class RupalPhpassMaker extends PhpassHashedPasswordBase {

  public function make(string $algo, string $password, string $setting) {
    return $this->crypt($algo, $password, $setting);
  }

}

$maker = new RupalPhpassMaker($core);
$itoa = PhpassHashedPasswordBase::$ITOA64;

$passwords = [
  '', 'admin', 'a', 'password', '0', ' ', 'correct horse battery staple',
  ' leading space', 'trailing space ', "tab\tand\nnewline",
  'pässwörd', 'Ünïcödé ✓', '密码', 'пароль', '🔑🔐 emoji', "e\u{0301} combining",
  '$%^&*()\'"\\/<>?', 'P@ssw0rd!',
  str_repeat('a', 71), str_repeat('a', 72), str_repeat('a', 73),
  str_repeat('a', 72) . 'different tail', str_repeat('a', 71) . 'é',
  str_repeat('b', 100), str_repeat('c', 511), str_repeat('c', 512), str_repeat('c', 513),
  str_repeat('ü', 256), str_repeat('ü', 257),
  "nul\0byte", "\xff\xfe not utf-8", "\0",
];

$salt = fn(int $n) => substr(strtr(base64_encode(random_bytes($n)), '+', '.'), 0, $n);
$cases = [];
$add = function (string $label, string $pw, $hash) use (&$cases, $phpass, $core, $bcrypt12) {
  if (!is_string($hash)) {
    $cases[] = ['label' => $label, 'password_b64' => base64_encode($pw), 'hash' => NULL];
    return;
  }
  $cases[] = [
    'label' => $label,
    'password_b64' => base64_encode($pw),
    'hash' => $hash,
    'check' => $phpass->check($pw, $hash),
    'check_wrong' => $phpass->check($pw . 'x', $hash),
    'check_core' => $core->check($pw, $hash),
    'password_verify' => password_verify($pw, $hash),
    'needs_rehash' => $core->needsRehash($hash),
    'needs_rehash_bcrypt' => $bcrypt12->needsRehash($hash),
  ];
};
$try = function (callable $f) {
  try {
    return $f();
  }
  catch (\Throwable $e) {
    return NULL;
  }
};

foreach ($passwords as $i => $pw) {
  // argon2id as core configures it (PhpPassword::hash(): FALSE above 512 bytes).
  $add('argon2id default', $pw, $core->hash($pw));
  $add('argon2id m=1024,t=2,p=1', $pw, $try(fn() => password_hash($pw, PASSWORD_ARGON2ID, ['memory_cost' => 1024, 'time_cost' => 2, 'threads' => 1])));
  $add('argon2id m=2048,t=1,p=2', $pw, $try(fn() => password_hash($pw, PASSWORD_ARGON2ID, ['memory_cost' => 2048, 'time_cost' => 1, 'threads' => 2])));
  $add('argon2i m=1024,t=2,p=1', $pw, $try(fn() => password_hash($pw, PASSWORD_ARGON2I, ['memory_cost' => 1024, 'time_cost' => 2, 'threads' => 1])));
  $add('bcrypt cost 4', $pw, $try(fn() => password_hash($pw, PASSWORD_BCRYPT, ['cost' => 4])));
  if ($i % 8 === 0) {
    $add('bcrypt default', $pw, $try(fn() => password_hash($pw, PASSWORD_BCRYPT)));
  }
  foreach (['2a', '2b', '2x'] as $v) {
    $h = $try(fn() => crypt($pw, '$' . $v . '$05$' . $salt(22)));
    $add('crypt $' . $v . '$05', $pw, (is_string($h) && strlen($h) === 60) ? $h : NULL);
  }
  $s = $salt(8);
  $add('phpass $S$ 7', $pw, $maker->make('sha512', $pw, '$S$' . $itoa[7] . $s));
  $add('phpass $S$ D', $pw, $maker->make('sha512', $pw, '$S$D' . $s));
  $add('phpass $P$ B', $pw, $maker->make('md5', $pw, '$P$B' . $s));
  $add('phpass $H$ 9', $pw, $maker->make('md5', $pw, '$H$9' . $s));
  $u = $maker->make('sha512', md5($pw), '$S$' . $itoa[8] . $s);
  $add('U$S$ (md5 upgraded)', $pw, is_string($u) ? 'U' . $u : NULL);
  $u = $maker->make('md5', md5($pw), '$P$' . $itoa[9] . $s);
  $add('U$P$ (md5 upgraded)', $pw, is_string($u) ? 'U' . $u : NULL);
}

// Malformed and edge hashes.
$admin_s = $maker->make('sha512', 'admin', '$S$Dabcdefgh');
$admin_a = password_hash('admin', PASSWORD_ARGON2ID, ['memory_cost' => 1024, 'time_cost' => 1, 'threads' => 1]);
$malformed = [
  '$S$', '$S$D', '$S$Dabc', '$S$4abcdefgh' . substr($admin_s, 12), '$S$Zabcdefgh' . substr($admin_s, 12),
  substr($admin_s, 0, 54), $admin_s . 'x', strtolower($admin_s), 'U', 'U$', 'U$S$D',
  '$P$', '$H$', '$X$Dabcdefgh' . substr($admin_s, 12),
  'not a hash', 'admin', md5('admin'), '$1$abcdefgh$xxxxxxxxxxxxxxxxxxxxxx',
  '$argon2id$v=19$m=65536,t=4,p=1$abc', '$argon2id$', substr($admin_a, 0, -1), $admin_a . 'A',
  str_replace('$v=19', '', $admin_a), str_replace('argon2id', 'argon2d', $admin_a),
  '$2y$04$short', '$2y$03$' . str_repeat('a', 53), '$2y$32$' . str_repeat('a', 53),
  crypt('admin', '$5$rounds=5000$abcdefghijklmnop$'), crypt('admin', '$6$abcdefgh$'),
  crypt('admin', '$1$abcdefgh$'), crypt('admin', 'ab'),
];
foreach ($malformed as $h) {
  $add('malformed', 'admin', $h);
}

// The real users of this site (read only).
$users = [];
foreach (\Drupal::database()->query('SELECT [uid], [name], [pass], [status] FROM {users_field_data} ORDER BY [uid]') as $row) {
  $users[] = [
    'uid' => (int) $row->uid,
    'name' => $row->name,
    'pass' => $row->pass,
    'status' => (int) $row->status,
    'check_admin' => $row->pass === NULL ? FALSE : $phpass->check('admin', $row->pass),
    'needs_rehash' => $row->pass === NULL ? NULL : $core->needsRehash($row->pass),
  ];
}

$result = [
  'php_version' => PHP_VERSION,
  'password_algos' => password_algos(),
  'argon2_defaults' => [PASSWORD_ARGON2_DEFAULT_MEMORY_COST, PASSWORD_ARGON2_DEFAULT_TIME_COST, PASSWORD_ARGON2_DEFAULT_THREADS],
  'bcrypt_default_cost' => PASSWORD_BCRYPT_DEFAULT_COST,
  'site' => \Drupal::database()->driver(),
  'cases' => $cases,
  'users' => $users,
];
file_put_contents($out, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n");
echo count($cases) . " cases, " . count($users) . " users\n";
