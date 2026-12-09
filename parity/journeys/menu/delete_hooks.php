<?php

/**
 * @file
 * PHP golden of the menu delete's hooks:
 * a menu with a `system_menu_block` block and a content type that offers the
 * menu, then the menu's delete. Run on a SCRATCH site only,
 * e.g.:
 *   su - dev -c "cd ~/rupal-ref && ddev drush --uri=http://<scratch> php:script delete_hooks.php"
 * Result on 2026-12-07 (muc-scratch):
 *   block deps: {"config":["system.menu.muc-menu"],"module":["system"],"theme":["olivero"]}
 *   block after: true
 *   page menu_ui: {"available_menus":{"1":"main"},"parent":""}
 *   article unchanged: true
 * Rupal's side: crates/rupal-cli/tests/block_visibility_menu_move.rs.
 */

use Drupal\block\Entity\Block;
use Drupal\node\Entity\NodeType;
use Drupal\system\Entity\Menu;

$menu = Menu::create(['id' => 'muc-menu', 'label' => 'MUC menu', 'description' => '']);
$menu->save();
\Drupal::service('plugin.manager.block')->clearCachedDefinitions();
Block::create([
  'id' => 'muc_menu_block',
  'theme' => 'olivero',
  'region' => 'footer_top',
  'plugin' => 'system_menu_block:muc-menu',
  'settings' => ['label' => 'MUC menu', 'label_display' => 'visible'],
])->save();
$type = NodeType::load('page');
$type->setThirdPartySetting('menu_ui', 'available_menus', ['muc-menu', 'main']);
$type->setThirdPartySetting('menu_ui', 'parent', 'muc-menu:');
$type->save();
$article = \Drupal::config('node.type.article')->getRawData();
print 'block deps: ' . json_encode(\Drupal::config('block.block.muc_menu_block')->get('dependencies')) . "\n";
Menu::load('muc-menu')->delete();
print 'block after: ' . json_encode(\Drupal::config('block.block.muc_menu_block')->isNew()) . "\n";
print 'page menu_ui: ' . json_encode(\Drupal::config('node.type.page')->get('third_party_settings.menu_ui')) . "\n";
print 'article unchanged: ' . json_encode(\Drupal::config('node.type.article')->getRawData() == $article) . "\n";
