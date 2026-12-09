<?php

/**
 * @file
 * Config archive checks with PHP's ArchiveTar.
 *
 * drush php:script archive.php -- make <out.tar.gz>
 *   Writes the archive of ConfigController::downloadExport() (export storage,
 *   Yaml::encode(), collections in subdirectories). Read-only for the site.
 * drush php:script archive.php -- extract <in.tar.gz> <dir>
 *   Lists the archive with ArchiveTar::listContent() and extracts it like
 *   ConfigImportForm (extractList into a directory). Prints the names.
 */

use Drupal\Component\Serialization\Yaml;
use Drupal\Core\Archiver\ArchiveTar;

$args = $extra ?? [];
$mode = $args[0] ?? '';

if ($mode === 'make') {
  $file = $args[1];
  @unlink($file);
  $export = \Drupal::service('config.storage.export');
  $archiver = new ArchiveTar($file, 'gz');
  foreach ($export->listAll() as $name) {
    $archiver->addString("$name.yml", Yaml::encode($export->read($name)));
  }
  foreach ($export->getAllCollectionNames() as $collection) {
    $collection_storage = $export->createCollection($collection);
    foreach ($collection_storage->listAll() as $name) {
      $archiver->addString(str_replace('.', '/', $collection) . "/$name.yml", Yaml::encode($collection_storage->read($name)));
    }
  }
  echo "wrote $file\n";
}
elseif ($mode === 'extract') {
  [$file, $dir] = [$args[1], $args[2]];
  $archiver = new ArchiveTar($file, 'gz');
  $files = [];
  foreach ($archiver->listContent() as $f) {
    $files[] = $f['filename'];
  }
  if (!$archiver->extractList($files, $dir, '', FALSE, FALSE)) {
    fwrite(STDERR, "extract failed\n");
    exit(1);
  }
  echo implode("\n", $files) . "\n";
}
else {
  fwrite(STDERR, "usage: archive.php make <out> | extract <in> <dir>\n");
  exit(1);
}
