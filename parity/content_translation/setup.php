<?php

/**
 * @file
 * Content translation scratch content.
 *
 * Run on the scratch site only (never on rupal-ref), after
 * `drush site:install standard --sites-subdir=ct-scratch` and
 * `drush en language content_translation rupal_parity`
 * (parity/content_translation/site.sh). Adds German (URL prefix `de`), the
 * article type (body, default form and view displays), enables translation
 * for articles the way the content language settings form does
 * (ContentLanguageSettings with the content_translation third party setting,
 * which installs the content_translation_source/_outdated fields) and
 * creates one English article. Not idempotent.
 */

use Drupal\Core\Entity\Entity\EntityFormDisplay;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\language\Entity\ConfigurableLanguage;
use Drupal\language\Entity\ContentLanguageSettings;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

ConfigurableLanguage::createFromLangcode('de')->save();

NodeType::create(['type' => 'article', 'name' => 'Article', 'new_revision' => TRUE])->save();
FieldStorageConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'type' => 'text_long',
])->save();
FieldConfig::create([
  'field_name' => 'body',
  'entity_type' => 'node',
  'bundle' => 'article',
  'label' => 'Body',
])->save();
EntityViewDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
])
  ->setComponent('body', [
    'type' => 'text_default',
    'label' => 'hidden',
    'settings' => [],
    'weight' => 0,
    'region' => 'content',
  ])
  ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
  ->save();
EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
])
  ->setComponent('body', [
    'type' => 'text_textarea',
    'weight' => 1,
    'region' => 'content',
    'settings' => ['rows' => 5, 'placeholder' => ''],
    'third_party_settings' => [],
  ])
  ->save();

$settings = ContentLanguageSettings::loadByEntityTypeBundle('node', 'article');
$settings->setDefaultLangcode('site_default')->setLanguageAlterable(TRUE);
$settings->setThirdPartySetting('content_translation', 'enabled', TRUE);
$settings->save();

Node::create([
  'type' => 'article',
  'title' => 'Hello translation world',
  'body' => ['value' => '<p>English body text.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 1,
  'created' => 1767225600,
  'changed' => 1767225600,
  'langcode' => 'en',
])->save();
