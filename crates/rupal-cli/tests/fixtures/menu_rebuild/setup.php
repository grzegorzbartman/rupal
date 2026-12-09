<?php

/**
 * @file
 * The menu_link_content links of the menu rebuild golden (scratch site only,
 * run by `menu_rebuild.sh`): links that `MenuLinkContentDeriver` rediscovers
 * (`internal:` URIs) and links that it does not (`entity:`, `route:`,
 * external), parents in and out of the rediscovered set, an orphan, link
 * options, a disabled link and a link under a static link.
 */

use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\node\Entity\Node;

$node = Node::create(['type' => 'page', 'title' => 'Menu rebuild page', 'uid' => 1]);
$node->save();

$make = function (array $values) {
  $link = MenuLinkContent::create($values + ['menu_name' => 'main']);
  $link->save();
  return $link;
};

// Rediscovered (internal:), top level.
$add = $make(['title' => 'Add content', 'link' => ['uri' => 'internal:/node/add'], 'weight' => 3]);
// Not rediscovered (entity:), top level.
$page = $make(['title' => 'The page', 'link' => ['uri' => 'entity:node/' . $node->id()], 'weight' => -2]);
// Rediscovered child of a link that is not rediscovered.
$make([
  'title' => 'Content admin',
  'link' => ['uri' => 'internal:/admin/content'],
  'parent' => $page->getPluginId(),
]);
// Rediscovered child of a rediscovered link, with link options.
$make([
  'title' => 'Log in',
  'link' => ['uri' => 'internal:/user/login', 'options' => ['attributes' => ['target' => '_blank']]],
  'parent' => $add->getPluginId(),
  'description' => 'The login form',
]);
// Not rediscovered: <nolink> and an external link (disabled).
$make(['title' => 'No link', 'link' => ['uri' => 'route:<nolink>'], 'menu_name' => 'footer']);
$make(['title' => 'Example', 'link' => ['uri' => 'https://example.com/x'], 'menu_name' => 'footer', 'enabled' => 0]);
// Rediscovered: a query, a path without a route, the front page.
$make(['title' => 'Articles', 'link' => ['uri' => 'internal:/node?type=article'], 'expanded' => 1]);
$make(['title' => 'Nowhere', 'link' => ['uri' => 'internal:/does-not-exist'], 'menu_name' => 'footer']);
$make(['title' => 'Front', 'link' => ['uri' => 'internal:/'], 'weight' => -10]);
// Rediscovered child of a static link (admin menu).
$make([
  'title' => 'Content again',
  'link' => ['uri' => 'internal:/admin/content'],
  'menu_name' => 'admin',
  'parent' => 'system.admin_content',
]);
// Rediscovered orphan: its parent does not exist.
$make([
  'title' => 'Orphan',
  'link' => ['uri' => 'internal:/node/' . $node->id()],
  'parent' => 'menu_link_content:00000000-0000-0000-0000-000000000000',
]);
