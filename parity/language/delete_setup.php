<?php

/**
 * @file
 * Data of the language overview and delete parity: run by
 * `drush php:script` on the scratch site after `language:add es nl`.
 *
 * Dutch and Spanish interface translations, a Dutch config override and a
 * Spanish override of the Dutch language entity, a Dutch node revision, two
 * blocks with a Dutch language visibility, translation status sources of
 * the `drupal` project.
 */

use Drupal\block\Entity\Block;
use Drupal\locale\LocaleSource;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;

$storage = \Drupal::service('locale.storage');
foreach (['Home' => 'Thuis', 'Content' => 'Inhoud'] as $source => $target) {
  $string = $storage->findString(['source' => $source, 'context' => '']);
  if (!$string) {
    $string = $storage->createString(['source' => $source, 'context' => ''])->save();
  }
  $storage->createTranslation([
    'lid' => $string->lid,
    'language' => 'nl',
    'translation' => $target,
  ])->save();
  $storage->createTranslation([
    'lid' => $string->lid,
    'language' => 'es',
    'translation' => $target . ' (es)',
  ])->save();
}
\Drupal::languageManager()->getLanguageConfigOverride('nl', 'system.site')
  ->set('name', 'Mijn site')->save();
\Drupal::languageManager()->getLanguageConfigOverride('es', 'language.entity.nl')
  ->set('label', 'Neerlandés')->save();
if (!NodeType::load('page')) {
  NodeType::create(['type' => 'page', 'name' => 'Basic page'])->save();
}
Node::create(['type' => 'page', 'title' => 'Dutch page', 'langcode' => 'nl', 'uid' => 1])->save();
$context = ['language' => '@language.current_language_context:language_interface'];
foreach (['lld_both' => ['es' => 'es', 'nl' => 'nl'], 'lld_dutch' => ['nl' => 'nl']] as $id => $langcodes) {
  Block::create([
    'id' => $id,
    'theme' => 'olivero',
    'region' => 'sidebar',
    'plugin' => 'system_powered_by_block',
    'visibility' => [
      'language' => [
        'id' => 'language',
        'negate' => FALSE,
        'context_mapping' => $context,
        'langcodes' => $langcodes,
      ],
    ],
  ])->save();
}
// LocaleSource: the status of the `drupal` project in each language.
$sources = \Drupal::service(LocaleSource::class)->loadSources(['drupal'], ['es', 'nl']);
\Drupal::keyValue('locale.translation_status')->set('drupal', $sources['drupal']);
