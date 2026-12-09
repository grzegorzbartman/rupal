<?php

/**
 * @file
 * Golden data for the JS optimizer: Peast's compact rendering of core JS
 * files, as JsOptimizer::optimize() does it (no BOM in core files).
 *
 * Run: drush php:script <this file> -- <out.json> <path>...
 * Paths are relative to the web root.
 */

use Peast\Formatter\Compact;
use Peast\Peast;
use Peast\Renderer;

$out_file = $extra[0];
$paths = array_slice($extra, 1);
$out = [];
foreach ($paths as $path) {
  $data = file_get_contents(DRUPAL_ROOT . '/' . $path);
  try {
    $ast = Peast::latest($data)->parse();
    $renderer = new Renderer();
    $renderer->setFormatter(new Compact());
    $min = $renderer->render($ast);
  }
  catch (\Exception $e) {
    $min = NULL;
  }
  $out[] = ['path' => $path, 'source' => $data, 'min' => $min];
}
file_put_contents($out_file, json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE));
