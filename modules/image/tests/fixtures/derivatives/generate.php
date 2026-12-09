<?php

/**
 * @file
 * Golden derivatives of the image toolkit.
 *
 * Run by generate.sh with `drush php:script`; the mode is in the environment
 * variable IMG_MODE:
 * - urls: JSON {style: {source: url}} of the site's image styles for each
 *   file in public://img-src (ImageStyle::buildUrl(), with itok).
 * - effects: derivatives of unsaved image styles (the effect cases of
 *   effects.json) in public://img-golden/<case>/<source>[.<ext>].
 * - decode: each .avif below public://img-golden (or public://$IMG_DIR) as
 *   .avif.png (GD decode).
 * - meta: the toolkit facts (GD, libavif, config).
 */

use Drupal\image\Entity\ImageStyle;

$mode = getenv('IMG_MODE');
$fs = \Drupal::service('file_system');
$sources = [];
foreach (is_dir('public://img-src') ? scandir('public://img-src') : [] as $f) {
  if (str_starts_with($f, 'img-')) {
    $sources[] = $f;
  }
}

if ($mode === 'urls') {
  $out = [];
  foreach (ImageStyle::loadMultiple() as $style) {
    foreach ($sources as $f) {
      $out[$style->id()][$f] = $style->buildUrl('public://img-src/' . $f);
    }
  }
  echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
}
elseif ($mode === 'effects') {
  $cases = json_decode(file_get_contents('public://img-src-effects.json'), TRUE);
  $out = [];
  foreach ($cases['cases'] as $name => $effects) {
    $style = ImageStyle::create(['name' => 'img_' . $name, 'label' => $name]);
    foreach ($effects as $effect) {
      $style->addImageEffect($effect + ['weight' => 0]);
    }
    foreach ($cases['sources'] as $f) {
      $derivative = $style->buildUri('public://img-src/' . $f);
      // public://styles/img_<case>/public/img-src/<file>[.ext]
      $target = 'public://img-golden/' . $name . '/' . basename($derivative);
      $ok = $style->createDerivative('public://img-src/' . $f, $target);
      $out[$name][$f] = $ok ? basename($target) : FALSE;
    }
  }
  echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
}
elseif ($mode === 'decode') {
  $it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($fs->realpath('public://' . (getenv('IMG_DIR') ?: 'img-golden'))));
  $n = 0;
  foreach ($it as $file) {
    if (str_ends_with($file->getFilename(), '.avif')) {
      $im = imagecreatefromavif($file->getPathname());
      imagesavealpha($im, TRUE);
      imagepng($im, $file->getPathname() . '.png');
      $n++;
    }
  }
  echo $n, "\n";
}
elseif ($mode === 'meta') {
  $info = gd_info();
  echo json_encode([
    'php' => PHP_VERSION,
    'gd' => $info['GD Version'],
    'avif' => $info['AVIF Support'] ?? FALSE,
    'toolkit' => \Drupal::config('system.image')->get('toolkit'),
    'jpeg_quality' => \Drupal::config('system.image.gd')->get('jpeg_quality'),
    'allow_insecure_derivatives' => \Drupal::config('image.settings')->get('allow_insecure_derivatives'),
    'suppress_itok_output' => \Drupal::config('image.settings')->get('suppress_itok_output'),
  ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES), "\n";
}
