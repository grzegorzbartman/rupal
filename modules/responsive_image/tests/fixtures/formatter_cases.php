<?php

/**
 * @file
 * The `#type responsive_image` cases on a
 * Drupal 12.0.0-rc1 scratch site (standard + responsive_image, theme stark installed for its breakpoints): items
 * without width and height (the file's dimensions), a missing style, MIME
 * types outside Rupal's old map. Run by `drush php:script`; prints
 * `formatter_cases.json` (test `formatter_cases` of the crate). Creates three
 * responsive image styles and three files in the scratch site's public
 * directory (the scratch site is dropped afterwards).
 */

use Drupal\responsive_image\Entity\ResponsiveImageStyle;

$styles = [
  'drf_stark' => [
    'label' => 'drf stark',
    'breakpoint_group' => 'stark',
    'fallback_image_style' => 'thumbnail',
    'image_style_mappings' => [
      ['breakpoint_id' => 'stark.wide', 'multiplier' => '1x', 'image_mapping_type' => 'image_style', 'image_mapping' => 'large'],
      ['breakpoint_id' => 'stark.narrow', 'multiplier' => '1x', 'image_mapping_type' => 'image_style', 'image_mapping' => 'medium'],
    ],
  ],
  'drf_original' => [
    'label' => 'drf original',
    'breakpoint_group' => 'stark',
    'fallback_image_style' => '_original image_',
    'image_style_mappings' => [
      ['breakpoint_id' => 'stark.wide', 'multiplier' => '1x', 'image_mapping_type' => 'image_style', 'image_mapping' => '_original image_'],
      ['breakpoint_id' => 'stark.mobile', 'multiplier' => '1x', 'image_mapping_type' => 'image_style', 'image_mapping' => '_empty image_'],
    ],
  ],
  'drf_sizes' => [
    'label' => 'drf sizes',
    'breakpoint_group' => 'responsive_image',
    'fallback_image_style' => 'medium',
    'image_style_mappings' => [
      ['breakpoint_id' => 'responsive_image.viewport_sizing', 'multiplier' => '1x', 'image_mapping_type' => 'sizes', 'image_mapping' => ['sizes' => '(min-width: 500px) 50vw, 100vw', 'sizes_image_styles' => ['medium', 'large']]],
    ],
  ],
];
foreach ($styles as $id => $values) {
  if ($old = ResponsiveImageStyle::load($id)) {
    $old->delete();
  }
  ResponsiveImageStyle::create(['id' => $id] + $values)->save();
}

$dir = 'public://';
$png = imagecreatetruecolor(640, 480);
imagepng($png, \Drupal::service('file_system')->realpath($dir) . '/drf-a.png');
$gif = imagecreatetruecolor(300, 200);
imagegif($gif, \Drupal::service('file_system')->realpath($dir) . '/drf-b.gif');

$cases = [
  ['style' => 'drf_stark', 'uri' => 'public://drf-a.png', 'width' => NULL, 'height' => NULL],
  ['style' => 'drf_sizes', 'uri' => 'public://drf-a.png', 'width' => NULL, 'height' => NULL],
  ['style' => 'drf_sizes', 'uri' => 'public://drf-b.gif', 'width' => 0, 'height' => 0],
  ['style' => 'drf_stark', 'uri' => 'public://drf-missing.png', 'width' => NULL, 'height' => NULL],
  ['style' => 'drf_missing', 'uri' => 'public://drf-a.png', 'width' => 640, 'height' => 480],
  ['style' => 'drf_stark', 'uri' => 'public://drf-c.bmp', 'width' => 640, 'height' => 480],
  ['style' => 'drf_original', 'uri' => 'public://drf-c.bmp', 'width' => 640, 'height' => 480],
  ['style' => 'drf_original', 'uri' => 'public://drf-c.xyz', 'width' => 640, 'height' => 480],
  ['style' => 'drf_original', 'uri' => 'public://drf-c.TIF', 'width' => 1200, 'height' => 900],
  ['style' => 'drf_original', 'uri' => 'public://drf-a.png', 'width' => NULL, 'height' => NULL],
  ['style' => 'drf_sizes', 'uri' => 'public://drf-c.tif', 'width' => 1200, 'height' => 900],
];
$renderer = \Drupal::service('renderer');
$out = ['source' => 'drush php:script formatter_cases.php on a Drupal 12.0.0-rc1 scratch site (standard + responsive_image, theme stark installed for its breakpoints): renderInIsolation() of #type responsive_image', 'config' => [], 'cases' => []];
foreach (['image.style.large', 'image.style.medium', 'image.style.thumbnail', 'responsive_image.styles.drf_stark', 'responsive_image.styles.drf_original', 'responsive_image.styles.drf_sizes'] as $name) {
  $out['config'][$name] = \Drupal::config($name)->getRawData();
}
foreach ($cases as $case) {
  $element = [
    '#type' => 'responsive_image',
    '#responsive_image_style_id' => $case['style'],
    '#uri' => $case['uri'],
    '#width' => $case['width'],
    '#height' => $case['height'],
    '#attributes' => ['alt' => 'A test', 'loading' => 'lazy'],
  ];
  $case['html'] = (string) $renderer->renderInIsolation($element);
  $out['cases'][] = $case;
}

// The formatter's `image_link` (`content`, `file`) on an account with the
// PNG as its picture (the scratch site has no content type): the first item
// of `$account->get('user_picture')->view()` (field template left out).
if ($storage = \Drupal\field\Entity\FieldStorageConfig::loadByName('node', 'field_drf_image')) {
  $storage->delete();
}
$file = \Drupal\file\Entity\File::create(['uri' => 'public://drf-a.png', 'status' => 1]);
$file->save();
$account = \Drupal\user\Entity\User::create(['name' => 'drf-picture', 'status' => 1, 'user_picture' => ['target_id' => $file->id(), 'alt' => 'A test', 'width' => 640, 'height' => 480]]);
$account->save();
$out['links'] = ['uid' => (int) $account->id(), 'cases' => []];
foreach (['drf_stark', 'drf_sizes'] as $style) {
  foreach (['content', 'file'] as $link) {
    $build = $account->get('user_picture')->view(['type' => 'responsive_image', 'label' => 'hidden', 'settings' => ['responsive_image_style' => $style, 'image_link' => $link]]);
    $out['links']['cases'][] = ['style' => $style, 'image_link' => $link, 'html' => (string) $renderer->renderInIsolation($build[0])];
  }
}
$account->delete();
$file->delete();
print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n";
