<?php

/**
 * @file
 * Golden fixtures for rupal-file: stream wrapper URI functions, FileSystem
 * name functions (getDestinationFilename, createFilename, dirname, basename),
 * external URLs, upload filename sanitization (FileUploadSanitizeNameEvent
 * with the system and file subscribers), file validation constraints,
 * ByteSizeMarkup and the CSRF token generator.
 *
 * Run inside the DDEV reference site (see generate.sh):
 *   drush php:script generate.php -- <out.json>
 * The script makes a directory public://rupal-fx-<pid> with some files and
 * removes it at the end. It changes file.settings and system.file for some
 * sanitization cases and restores them.
 */

use Drupal\Core\Access\CsrfTokenGenerator;
use Drupal\Core\File\Event\FileUploadSanitizeNameEvent;
use Drupal\Core\File\Exception\FileException;
use Drupal\Core\File\FileExists;
use Drupal\Core\PrivateKey;
use Drupal\Core\Session\MetadataBag;
use Drupal\Core\Site\Settings;
use Drupal\Core\StreamWrapper\PrivateStream;
use Drupal\Core\StreamWrapper\StreamWrapperManager;
use Drupal\Core\StringTranslation\ByteSizeMarkup;
use Drupal\file\Entity\File;

$args = $extra ?? [];
$out = $args[0] ?? '/tmp/rupal-file-fixture.json';

$fs = \Drupal::service('file_system');
$swm = \Drupal::service('stream_wrapper_manager');
$result = [
  'base_url' => $GLOBALS['base_url'],
  'base_path' => base_path(),
  'public_path' => \Drupal\Core\StreamWrapper\PublicStream::basePath(),
  'wrappers' => array_keys($swm->getWrappers()),
  'hash_salt' => Settings::getHashSalt(),
];

/**
 * Runs $f and returns its value, or ['exception' => class, 'message' => msg].
 */
function rupal_try(callable $f) {
  try {
    return $f();
  }
  catch (\Throwable $e) {
    return ['exception' => (new \ReflectionClass($e))->getShortName(), 'message' => $e->getMessage()];
  }
}

// Base64 for strings that are not UTF-8.
function rupal_str($s) {
  if (is_array($s)) {
    return array_map('rupal_str', $s);
  }
  if (is_string($s) && !mb_check_encoding($s, 'UTF-8')) {
    return ['base64' => base64_encode($s)];
  }
  return $s;
}

// 1. URI functions.
$uris = [
  'public://a/b.txt', 'public://', 'public:///a//b/', 'public://a\\b', 'public://../x',
  'temporary://x', 'temporary://', 'assets://css/a.css', 'http://example.com/a',
  'https://example.com/a?b=c#d', 'data:text/plain,abc', 'data://x', 'foo://bar', 'not a uri',
  '/var/www/a.txt', 'a/b.txt', 'C:\\x\\y', 'pub_lic-1://x', 'public:/x', 'PUBLIC://x',
  'ftp://h/p', '://x', 'é://x', 'public:// x ', 'public://a/', 'public://\\a\\', '1://x',
  'a.b://x', 'public://a://b', '', 'public:', 'public//x',
];
foreach ($uris as $uri) {
  $result['uri'][] = [
    'uri' => $uri,
    'scheme' => StreamWrapperManager::getScheme($uri),
    'target' => StreamWrapperManager::getTarget($uri),
    'valid' => $swm->isValidUri($uri),
  ];
}
$normalize = [
  'public://a/../b', 'public://./a//b/', 'public://../../etc/passwd', 'public://a/b/../../..',
  'public://a/b/../../../c', 'temporary://a\\b', 'foo://a/../b', 'http://a/../b', 'public://',
  'public:///', 'assets://a/./b', 'public://a/..', 'data:abc', '/a/../b', 'public://a/../../b/../c',
  'public://..', 'public://.', 'public://a/./../b/', 'temporary://../a', 'assets://x/../../y',
];
foreach ($normalize as $uri) {
  $result['normalize'][] = ['uri' => $uri, 'normalized' => $swm->normalizeUri($uri)];
}
$dirnames = [
  'public://a/b/c.txt', 'public://c.txt', 'public://', 'temporary://a/b/', '/var/x/y', 'x',
  'foo://a/b', 'public://a/b/', 'assets://a', 'public:///a', '/', '/a', 'a/b/', 'public://a\\b\\c',
];
foreach ($dirnames as $uri) {
  $result['dirname'][] = ['uri' => $uri, 'dirname' => $fs->dirname($uri)];
}
$basenames = [
  ['public://a/b.txt', NULL], ['a/b/', NULL], ['/', NULL], ['x.tar.gz', '.gz'], ['x.tar.gz', 'x.tar.gz'],
  ['public://', NULL], ['a//', NULL], ['a/b.txt', '.TXT'], ['a/b.txt', 'b'], ['ünï/çø.txt', '.txt'],
  ['', NULL], ['a/b.t.txt', '.t'],
];
foreach ($basenames as [$uri, $suffix]) {
  $result['basename'][] = ['uri' => $uri, 'suffix' => $suffix, 'basename' => @$fs->basename($uri, $suffix)];
}

// 2. Destination file names with existing files.
$dir = 'public://rupal-fx-' . getmypid();
$fs->prepareDirectory($dir, 1);
$existing = ['a.txt', 'a_0.txt', 'b', 'c.tar.gz', '.hidden', 'x_y.txt', 'ünï.txt', 'd_0', 'd_1', 'e.txt'];
foreach ($existing as $name) {
  file_put_contents("$dir/$name", $name);
}
mkdir($fs->realpath($dir) . '/sub');
$result['existing'] = $existing;
$result['existing_dirs'] = ['sub'];
$names = ['a.txt', 'new.txt', 'b', 'c.tar.gz', '.hidden', 'sub', "x\x01y.txt", 'ünï.txt', 'd', 'e.txt',
  'no_ext', "\x7f.txt", "bad\xff.txt", 'a.txt.', 'A.TXT', 'with space.txt', "x\x1fy.txt"];
foreach (['public://rupal-fx-' . getmypid(), 'public://rupal-fx-' . getmypid() . '/'] as $d) {
  foreach ($names as $name) {
    $result['create_filename'][] = [
      'directory' => $d,
      'basename' => rupal_str($name),
      'result' => rupal_str(rupal_try(fn() => $fs->createFilename($name, $d))),
    ];
  }
}
foreach ([FileExists::Rename, FileExists::Replace, FileExists::Error] as $mode) {
  foreach ($names as $name) {
    $dest = "$dir/$name";
    $result['destination'][] = [
      'destination' => rupal_str($dest),
      'mode' => $mode->name,
      'result' => rupal_str(rupal_try(fn() => $fs->getDestinationFilename($dest, $mode))),
    ];
  }
}
$result['fixture_dir'] = $dir;
$fs->deleteRecursive($dir);

// 2b. File operations: one sequence, results or exceptions. Real paths and
// temporary file names are replaced by placeholders.
$ops_dir = 'public://rupal-ops-' . getmypid();
$tmp_dir = 'temporary://rupal-ops-' . getmypid();
$public_real = $fs->realpath('public://');
$placeholders = function ($v) use ($public_real) {
  if (is_string($v)) {
    $v = str_replace($public_real, '{public}', $v);
    // PHP 8.5 tempnam(): prefix + 19 random characters.
    $v = preg_replace('@(temporary://|/)file[A-Za-z0-9]{19}\b@', '$1fileXXXXXX', $v);
  }
  return $v;
};
$ops = [];
$op = function (string $name, callable $f) use (&$ops, $placeholders) {
  $result = rupal_try($f);
  $ops[] = [$name, is_array($result) ? array_map($placeholders, $result) : $placeholders($result)];
};
$listing = function () use ($fs, $ops_dir) {
  $base = $fs->realpath($ops_dir);
  $files = [];
  if (is_dir($base)) {
    $it = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($base, \FilesystemIterator::SKIP_DOTS), \RecursiveIteratorIterator::SELF_FIRST);
    foreach ($it as $path => $info) {
      $files[] = substr($path, strlen($base) + 1) . ($info->isDir() ? '/' : '=' . file_get_contents($path));
    }
  }
  sort($files);
  return $files;
};
$op('prepareDirectory(ops, 0)', function () use ($fs, $ops_dir) {
  $d = $ops_dir;
  return $fs->prepareDirectory($d, 0);
});
$op('prepareDirectory(ops, CREATE)', function () use ($fs, $ops_dir) {
  $d = $ops_dir;
  return $fs->prepareDirectory($d, 1);
});
$op('prepareDirectory(ops/a/b, CREATE|MODIFY)', function () use ($fs, $ops_dir) {
  $d = "$ops_dir/a/b";
  return $fs->prepareDirectory($d, 3);
});
$op('prepareDirectory(tmp, CREATE)', function () use ($fs, $tmp_dir) {
  $d = $tmp_dir;
  return $fs->prepareDirectory($d, 1);
});
$op('saveData(f.txt, Rename)', fn() => $fs->saveData('one', "$ops_dir/f.txt", FileExists::Rename));
$op('saveData(f.txt, Rename) again', fn() => $fs->saveData('two', "$ops_dir/f.txt", FileExists::Rename));
$op('saveData(f.txt, Error)', fn() => $fs->saveData('x', "$ops_dir/f.txt", FileExists::Error));
$op('saveData(f.txt, Replace)', fn() => $fs->saveData('three', "$ops_dir/f.txt", FileExists::Replace));
$op('saveData(dir a)', fn() => $fs->saveData('four', "$ops_dir/a", FileExists::Rename));
$op('copy(f.txt, a)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/a"));
$op('copy(f.txt, a/)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/a/"));
$op('copy(f.txt, a/g.txt, Error)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/a/g.txt", FileExists::Error));
$op('copy(f.txt, a/g.txt, Error) again', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/a/g.txt", FileExists::Error));
$op('copy(f.txt, itself, Replace)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/f.txt", FileExists::Replace));
$op('copy(f.txt, itself, Rename)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/f.txt", FileExists::Rename));
$op('copy(missing)', fn() => $fs->copy("$ops_dir/missing.txt", "$ops_dir/x.txt"));
$op('copy(no dir)', fn() => $fs->copy("$ops_dir/f.txt", "$ops_dir/nodir/x.txt"));
$op('copy(../escape)', fn() => $fs->copy("$ops_dir/f.txt", "public://../escape.txt"));
$op('move(f_0.txt, tmp)', fn() => $fs->move("$ops_dir/f_0.txt", $tmp_dir));
$op('move(a/f.txt, itself, Rename)', fn() => $fs->move("$ops_dir/a/f.txt", "$ops_dir/a/f.txt", FileExists::Rename));
$op('move(tmp/f_0.txt, ops/a/b/m.txt)', fn() => $fs->move("$tmp_dir/f_0.txt", "$ops_dir/a/b/m.txt"));
$op('listing', $listing);
$op('delete(a)', fn() => $fs->delete("$ops_dir/a"));
$op('delete(missing)', fn() => $fs->delete("$ops_dir/zzz"));
$op('delete(a/g.txt)', fn() => $fs->delete("$ops_dir/a/g.txt"));
$op('createFilename(f.txt) after ops', fn() => $fs->createFilename('f.txt', $ops_dir));
$op('listing after delete', $listing);
$op('deleteRecursive(ops)', fn() => $fs->deleteRecursive($ops_dir));
$op('deleteRecursive(tmp)', fn() => $fs->deleteRecursive($tmp_dir));
$op('deleteRecursive(missing)', fn() => $fs->deleteRecursive("$ops_dir/none"));
$op('listing after deleteRecursive', $listing);
$result['ops'] = $ops;
$result['ops_dir'] = $ops_dir;
$result['ops_tmp_dir'] = $tmp_dir;

// 3. External URLs.
$url_uris = [
  'public://a/b.txt', 'public://a b/ç%.txt', 'public://', 'public://a\\b.txt', 'public://a?b#c',
  'temporary://x/y.txt', 'temporary://a b', 'assets://css/css_x.css', 'assets://js/a b.js',
  'private://a/b.txt', 'private://a b/c?.txt',
];
$generator = \Drupal::service('file_url_generator');
foreach ($url_uris as $uri) {
  $scheme = StreamWrapperManager::getScheme($uri);
  if ($scheme === 'private') {
    $wrapper = new PrivateStream();
    $wrapper->setUri($uri);
  }
  else {
    $wrapper = $swm->getViaUri($uri);
  }
  $row = ['uri' => $uri, 'external' => $wrapper->getExternalUrl()];
  if ($scheme !== 'private') {
    $row['relative'] = $generator->generateString($uri);
    $row['absolute'] = $generator->generateAbsoluteString($uri);
  }
  $result['url'][] = $row;
}
foreach (['core/misc/druplicon.png', '/core/a b.png', 'a b/c.png?x=1#f', 'http://example.com/a b',
  'https://rupal-ref.ddev.site/x', 'http://rupal-ref.ddev.site/sites/x.png', 'data:image/png;base64,AA',
  '//cdn.example.com/a.js'] as $uri) {
  $result['url'][] = [
    'uri' => $uri,
    'relative' => rupal_try(fn() => $generator->generateString($uri)),
    'absolute' => rupal_try(fn() => $generator->generateAbsoluteString($uri)),
  ];
}

// 4. Upload filename sanitization.
$file_config = \Drupal::configFactory()->getEditable('file.settings');
$system_config = \Drupal::configFactory()->getEditable('system.file');
$saved_file = $file_config->get('filename_sanitization');
$saved_insecure = $system_config->get('allow_insecure_uploads');
$filenames = [
  'example.txt', 'example.php', 'example.php.txt', 'example.php.png', 'example.html.foo',
  'example.foo.png', 'example.phtml', 'example.PHP', 'example.php.', '.htaccess', '..htaccess',
  'example', 'example.', '.', '..', 'image.tar.gz', 'my file (1).png', 'a;b|c&d.txt', "line\nbreak.txt",
  "nul\0byte.txt", '-rf.txt', '--.txt', "bidi\u{202E}gpj.exe", "zero\u{200B}width.png", 'what?.png',
  'C:evil.png', 'a#b%c.png', 'ünïcødé fïlé.JPG', '  spaced  .txt', 'many___under---dash...dot.txt',
  'UPPER.Txt', 'a.js', 'a.JS.txt', 'archive.tar.bz2', 'x.pl', 'x.py.jpg', 'x.cgi.y', 'x.asp',
  '~tilde^caret.txt', "quote's\".txt", '[brackets]{braces}.txt', '$var`cmd`.txt', 'ab.c1.png',
  'ab.cdefg1.png', 'ab.cdefgh.png', 'ab.c.png', 'ab.1cd.png', '-', '.txt', '._x.txt',
];
$extension_lists = ['', 'txt', 'png', 'jpg jpeg gif png txt doc xls pdf ppt pps odt ods odp', 'txt php', 'PNG Txt', 'gz', 'foo png'];
$variants = [
  'default' => [$saved_file, FALSE],
  'insecure' => [$saved_file, TRUE],
  'all' => [[
    'transliterate' => TRUE,
    'replace_whitespace' => TRUE,
    'replace_non_alphanumeric' => TRUE,
    'deduplicate_separators' => TRUE,
    'lowercase' => TRUE,
    'replacement_character' => '_',
  ], FALSE],
  'whitespace_dash' => [[
    'transliterate' => FALSE,
    'replace_whitespace' => TRUE,
    'replace_non_alphanumeric' => TRUE,
    'deduplicate_separators' => TRUE,
    'lowercase' => FALSE,
    'replacement_character' => '-',
  ], FALSE],
];
$dispatcher = \Drupal::service('event_dispatcher');
try {
  foreach ($variants as $variant => [$sanitization, $insecure]) {
    $file_config->set('filename_sanitization', $sanitization)->save();
    $system_config->set('allow_insecure_uploads', $insecure)->save();
    $result['sanitize_settings'][$variant] = ['filename_sanitization' => $sanitization, 'allow_insecure_uploads' => $insecure];
    foreach ($filenames as $name) {
      foreach ($extension_lists as $extensions) {
        $row = rupal_try(function () use ($name, $extensions, $dispatcher) {
          $event = new FileUploadSanitizeNameEvent($name, $extensions);
          $dispatcher->dispatch($event);
          return ['filename' => $event->getFilename(), 'security_rename' => $event->isSecurityRename()];
        });
        $result['sanitize'][] = ['variant' => $variant, 'input' => $name, 'extensions' => $extensions] + (isset($row['exception']) ? ['error' => $row] : $row);
      }
    }
  }
}
finally {
  $file_config->set('filename_sanitization', $saved_file)->save();
  $system_config->set('allow_insecure_uploads', $saved_insecure)->save();
}

// 4b. Names that are not UTF-8 (FileEventSubscriber::ensureValidUtf8Filename()
// with the default replacement character '-').
foreach (["bad\xff.txt", "\xc3\x28.png", "a\xe2\x82.txt", "\xf0\x9f\x98.jpg", "\xed\xa0\x80.txt",
  "\xc0\xaf.txt", "\xf8\x88\x80\x80\x80.txt", "ok\xe2\x82\xac.txt", "\x80\x80\x80.php", "\xf4\x90\x80\x80.txt"] as $name) {
  $row = rupal_try(function () use ($name, $dispatcher) {
    $event = new FileUploadSanitizeNameEvent($name, '');
    $dispatcher->dispatch($event);
    return ['filename' => $event->getFilename(), 'security_rename' => $event->isSecurityRename()];
  });
  $result['sanitize_bytes'][] = ['input' => base64_encode($name)] + $row;
}

// 5. Validation constraints and ByteSizeMarkup.
$validator = \Drupal::service('file.validator');
$validation = [
  ['a.txt', 10, ['FileExtension' => ['extensions' => 'txt png']]],
  ['a.TXT', 10, ['FileExtension' => ['extensions' => 'txt png']]],
  ['a.txt.php', 10, ['FileExtension' => ['extensions' => 'txt png']]],
  ['a.png.', 10, ['FileExtension' => ['extensions' => 'png']]],
  ['a', 10, ['FileExtension' => ['extensions' => 'png']]],
  ['a.jpeg', 10, ['FileExtension' => ['extensions' => 'jpg  jpeg']]],
  ['a.c++', 10, ['FileExtension' => ['extensions' => 'c++ h']]],
  ['a.x', 10, ['FileExtension' => ['extensions' => '']]],
  ['a.txt', 2048, ['FileSizeLimit' => ['fileLimit' => 1024]]],
  ['a.txt', 1024, ['FileSizeLimit' => ['fileLimit' => 1024]]],
  ['a.txt', 1536000, ['FileSizeLimit' => ['fileLimit' => 1048576]]],
  ['a.txt', 5, ['FileSizeLimit' => ['fileLimit' => 0]]],
  [str_repeat('a', 237) . '.txt', 5, ['FileNameLength' => []]],
  [str_repeat('a', 236) . '.txt', 5, ['FileNameLength' => []]],
  [str_repeat('ü', 236) . '.txt', 5, ['FileNameLength' => []]],
  ['', 5, ['FileNameLength' => []]],
  [str_repeat('a', 20) . '.png', 5, ['FileNameLength' => ['maxLength' => 10], 'FileExtension' => ['extensions' => 'txt']]],
];
foreach ($validation as [$name, $size, $validators]) {
  $file = File::create(['uri' => 'temporary://' . $name, 'filename' => $name, 'filesize' => $size, 'status' => 0, 'uid' => 0]);
  $messages = [];
  foreach ($validator->validate($file, $validators) as $violation) {
    $messages[] = (string) $violation->getMessage();
  }
  $result['validate'][] = ['filename' => $name, 'size' => $size, 'validators' => $validators, 'messages' => $messages];
}
foreach ([0, 1, 2, 1023, 1024, 1025, 1536, 10240, 1048575, 1048576, 1572864, 999999, 123456789, 1073741824,
  1099511627776, 1125899906842624, 1152921504606846976, -1, -2048, 1048064, 1047552, 1030, 1034, 1029, 1290, 5285] as $n) {
  $result['format_size'][] = ['size' => $n, 'text' => (string) ByteSizeMarkup::create($n)];
}
foreach ([1.5, 1500.5, 2.4e30] as $n) {
  $result['format_size'][] = ['size' => $n, 'text' => (string) ByteSizeMarkup::create($n)];
}

// 6. CSRF tokens with a fixed private key, seed and hash salt.
// A PrivateKey with a fixed key; it never writes to the site's State.
$fixed_key = 'rupal-fixed-private-key-0123456789abcdefghijklmnopqrstuvwxyzABCDEFG';
$private_key = new class(\Drupal::state(), $fixed_key) extends PrivateKey {

  public function __construct($state, private string $fixed) {
    parent::__construct($state);
  }

  public function get() {
    return $this->fixed;
  }

  public function newKey() {
    return $this->create();
  }

};
$bag = new MetadataBag(Settings::getInstance());
$session_storage = [];
$bag->initialize($session_storage);
$seed = 'rupal-fixed-seed-AbCdEf0123456789-_';
$bag->setCsrfTokenSeed($seed);
$csrf = new CsrfTokenGenerator($private_key, $bag);
$result['csrf'] = ['private_key' => $fixed_key, 'seed' => $seed, 'hash_salt' => Settings::getHashSalt(), 'tokens' => []];
foreach (['', 'rest', 'node/1/edit', 'contextual/render', 'ünï', '0', 'a b&c=d'] as $value) {
  $token = $csrf->get($value);
  $result['csrf']['tokens'][] = [
    'value' => $value,
    'token' => $token,
    'valid' => $csrf->validate($token, $value),
    'valid_other' => $csrf->validate($token, $value . 'x'),
  ];
}
// PrivateKey::create(): 55 random bytes, URL-safe base64.
$result['private_key_length'] = strlen($private_key->newKey());

foreach ($result as $k => $v) {
  if (json_encode($v) === FALSE) {
    throw new \RuntimeException("Not UTF-8 in $k: " . json_last_error_msg() . ' ' . var_export($v, TRUE));
  }
}
file_put_contents($out, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n");
echo "wrote $out\n";
