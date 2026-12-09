<?php

/**
 * @file
 * Multilingual parity content on the scratch site.
 *
 * Run on the scratch site only (never on rupal-ref), after
 * `drush site:install standard --sites-subdir=lang-scratch` and
 * `drush --uri=http://lang-scratch en language rupal_parity`:
 *   ddev drush --uri=http://lang-scratch php:script lang-setup.php
 * Adds German and Polish (URL prefix negotiation, the prefixes `de` and `pl`
 * that ConfigurableLanguage::postSave() sets), translates `system.site:name`
 * for German (language.de collection), places the language switcher block
 * and creates the article type (body, default display), an English and a
 * German article. Drupal 12 standard makes no node types and its
 * default theme is default_admin. Not idempotent.
 */

use Drupal\block\Entity\Block;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\language\Entity\ConfigurableLanguage;
use Drupal\node\Entity\Node;
use Drupal\node\Entity\NodeType;
use Drupal\user\Entity\User;

\Drupal::service('account_switcher')->switchTo(User::load(1));

ConfigurableLanguage::createFromLangcode('de')->save();
ConfigurableLanguage::createFromLangcode('pl')->save();

\Drupal::languageManager()->getLanguageConfigOverride('de', 'system.site')
  ->set('name', 'Rupal Sprache')
  ->set('slogan', 'Ein Slogan')
  ->save();

Block::create([
  'id' => 'default_admin_languageswitcher',
  'theme' => 'default_admin',
  'region' => 'content',
  'weight' => 10,
  'plugin' => 'language_block:language_interface',
  'settings' => [
    'id' => 'language_block:language_interface',
    'label' => 'Language switcher',
    'label_display' => 'visible',
    'provider' => 'language',
  ],
  'visibility' => [],
])->save();

// lang-setup-types: the part that a first version of this script missed.
NodeType::create(['type' => 'article', 'name' => 'Article'])->save();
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
// lang-setup-types-end

Node::create([
  'type' => 'article',
  'title' => 'Hello multilingual world',
  'body' => ['value' => '<p>English body text.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 1,
  'created' => 1767225600,
  'changed' => 1767225600,
  'langcode' => 'en',
])->save();

Node::create([
  'type' => 'article',
  'title' => 'Hallo Welt',
  'body' => ['value' => '<p>Deutscher Text.</p>', 'format' => 'basic_html'],
  'uid' => 1,
  'status' => 1,
  'promote' => 1,
  'created' => 1767225700,
  'changed' => 1767225700,
  'langcode' => 'de',
])->save();
