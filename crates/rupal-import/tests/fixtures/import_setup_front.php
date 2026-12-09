<?php

/**
 * @file
 * Front-end content for the theme mapping of an import: run on
 * a standard scratch site only (never on rupal-ref), after import_setup.php:
 *   drush --uri=http://<site> php:script import_setup_front.php
 *
 * Installs comment, adds a comment type and a comment field to articles and a
 * published comment on node 1 (anonymous may read comments), a main menu
 * link and a footer link, a content block type with one block placed in the
 * site's default theme (`highlighted`), a custom logo in the default theme's
 * settings (`public://imp-logo.svg`), a path alias `/first-article` of node 1
 * (phase 10 exit check), and makes `/node` the front page.
 * Not idempotent.
 */

use Drupal\block\Entity\Block;
use Drupal\block_content\Entity\BlockContent;
use Drupal\block_content\Entity\BlockContentType;
use Drupal\comment\Entity\Comment;
use Drupal\comment\Entity\CommentType;
use Drupal\Core\Entity\Entity\EntityViewDisplay;
use Drupal\field\Entity\FieldConfig;
use Drupal\field\Entity\FieldStorageConfig;
use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\path_alias\Entity\PathAlias;
use Drupal\user\Entity\Role;
use Drupal\user\Entity\User;
use Drupal\views\Entity\View;

\Drupal::service('account_switcher')->switchTo(User::load(1));

\Drupal::service('module_installer')->install(['comment']);
// Drupal 12 has no CommentManager::addDefaultField(): the type, the field
// and the display components by hand (what the comment_base recipe adds).
// The module ships `comment.type.comment` and the `comment_body` storage.
CommentType::load('comment') ?? CommentType::create(['id' => 'comment', 'label' => 'Default comments', 'target_entity_type_id' => 'node'])->save();
FieldStorageConfig::loadByName('comment', 'comment_body') ?? FieldStorageConfig::create(['field_name' => 'comment_body', 'entity_type' => 'comment', 'type' => 'text_long'])->save();
FieldConfig::loadByName('comment', 'comment', 'comment_body') ?? FieldConfig::create(['field_name' => 'comment_body', 'entity_type' => 'comment', 'bundle' => 'comment', 'label' => 'Comment', 'required' => TRUE])->save();
FieldStorageConfig::create(['field_name' => 'comment', 'entity_type' => 'node', 'type' => 'comment', 'settings' => ['comment_type' => 'comment']])->save();
FieldConfig::create(['field_name' => 'comment', 'entity_type' => 'node', 'bundle' => 'article', 'label' => 'Comments', 'default_value' => [['status' => 2]]])->save();
EntityViewDisplay::load('node.article.default')
  ->setComponent('comment', ['type' => 'comment_default', 'label' => 'above', 'settings' => ['view_mode' => 'default', 'pager_id' => 0], 'weight' => 110, 'region' => 'content'])
  ->save();
(EntityViewDisplay::load('comment.comment.default') ?? EntityViewDisplay::create(['targetEntityType' => 'comment', 'bundle' => 'comment', 'mode' => 'default', 'status' => TRUE]))
  ->setComponent('comment_body', ['type' => 'text_default', 'label' => 'hidden', 'settings' => [], 'weight' => 0, 'region' => 'content'])
  ->setComponent('links', ['settings' => [], 'weight' => 100, 'region' => 'content'])
  ->save();
Role::load('anonymous')->grantPermission('access comments')->save();
Role::load('authenticated')->grantPermission('access comments')->grantPermission('post comments')->save();
Comment::create([
  'entity_type' => 'node',
  'entity_id' => 1,
  'field_name' => 'comment',
  'comment_type' => 'comment',
  'uid' => 1,
  'subject' => 'Imported comment',
  'comment_body' => ['value' => 'A comment that survives the import.', 'format' => 'basic_html'],
  'status' => 1,
])->save();

MenuLinkContent::create(['title' => 'Articles', 'link' => ['uri' => 'internal:/node'], 'menu_name' => 'main', 'weight' => 0])->save();
MenuLinkContent::create(['title' => 'First article', 'link' => ['uri' => 'entity:node/1'], 'menu_name' => 'footer', 'weight' => 0])->save();

$theme = \Drupal::config('system.theme')->get('default');
BlockContentType::load('basic') ?? BlockContentType::create(['id' => 'basic', 'label' => 'Basic block'])->save();
$content = BlockContent::create(['type' => 'basic', 'info' => 'Imported notice']);
$content->save();
Block::create([
  'id' => "{$theme}_imported_notice",
  'theme' => $theme,
  'region' => 'highlighted',
  'weight' => 5,
  'plugin' => 'block_content:' . $content->uuid(),
  'settings' => ['label' => 'Imported notice', 'label_display' => 'visible'],
  'visibility' => [],
])->save();

file_put_contents('public://imp-logo.svg', '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="18" fill="#2a6"/></svg>');
\Drupal::configFactory()->getEditable("$theme.settings")
  ->set('logo.use_default', FALSE)
  ->set('logo.path', 'public://imp-logo.svg')
  ->save();

PathAlias::create(['path' => '/node/1', 'alias' => '/first-article', 'langcode' => 'en'])->save();

// Drupal 12's standard ships the front page view disabled (`/node`, `/rss.xml`).
View::load('promoted_content')->enable()->save();
\Drupal::configFactory()->getEditable('system.site')->set('page.front', '/node')->save();
echo "front-end content created (theme $theme)\n";
