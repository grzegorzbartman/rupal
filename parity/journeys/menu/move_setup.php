<?php

/**
 * @file
 * Setup of the menu move journey (move.py) on a scratch site, never on
 * rupal-ref: the page display of the `promoted_content`
 * view (enabled) gets a normal menu link in `main` (`views_view:views.promoted_content.page_1`;
 * no `enabled` key, so ViewsMenuLink::updateLink() appends one).
 *   ddev drush --uri=http://<site> php:script move_setup.php && ddev drush --uri=http://<site> cr
 */

use Drupal\views\Entity\View;

$view = View::load('promoted_content');
$display = &$view->getDisplay('page_1');
$display['display_options']['menu'] = [
  'type' => 'normal',
  'title' => 'Promoted',
  'description' => '',
  'weight' => 0,
  'expanded' => FALSE,
  'menu_name' => 'main',
  'parent' => '',
  'context' => '0',
];
$view->setStatus(TRUE);
$view->save();
