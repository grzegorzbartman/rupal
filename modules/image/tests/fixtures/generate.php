<?php

/**
 * @file
 * Golden data for image styles: buildUri(), buildUrl() with
 * the itok token, transformDimensions(), getDerivativeExtension() of the
 * styles of the reference site. Read-only. The private key and the hash
 * salt are replaced in this PHP process by fixed test values (the site's
 * secrets must not be stored in the repository).
 *
 * Run: modules/image/tests/fixtures/generate.sh (as root).
 */

use Drupal\Core\Site\Settings;
use Drupal\image\Entity\ImageStyle;

const RUPAL_TEST_KEY = 'rupal-test-private-key';
const RUPAL_TEST_SALT = 'rupal-test-hash-salt';

new Settings(['hash_salt' => RUPAL_TEST_SALT] + Settings::getAll());
$state = \Drupal::state();
$key = new class(RUPAL_TEST_KEY) extends \Drupal\Core\PrivateKey {
  public function __construct(private string $fixed) {}
  public function get() { return $this->fixed; }
};
\Drupal::getContainer()->set('private_key', $key);

$uris = [
  'public://s3/s3-spike.png',
  'public://a b/ü.jpg',
  'public://x.gif',
  'public://dir/file.webp',
  'public://noext',
  'private://secret/p.png',
];
$dimensions = [[1, 1], [2000, 1000], [100, 300], [1090, 400], [NULL, NULL]];
$out = ['private_key' => RUPAL_TEST_KEY, 'hash_salt' => RUPAL_TEST_SALT, 'styles' => [], 'cases' => []];
foreach (ImageStyle::loadMultiple() as $style) {
  $out['styles'][$style->id()] = \Drupal::config('image.style.' . $style->id())->getRawData();
  foreach ($uris as $uri) {
    $url = $style->buildUrl($uri);
    $out['cases'][] = [
      'style' => $style->id(),
      'uri' => $uri,
      'derivative_uri' => $style->buildUri($uri),
      'url_path' => parse_url($url, PHP_URL_PATH) . '?' . parse_url($url, PHP_URL_QUERY),
      'token' => $style->getPathToken($uri),
    ];
  }
  foreach ($dimensions as [$w, $h]) {
    $d = ['width' => $w, 'height' => $h];
    $style->transformDimensions($d, 'public://x.png');
    $out['dimensions'][] = ['style' => $style->id(), 'in' => [$w, $h], 'out' => [$d['width'], $d['height']]];
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
