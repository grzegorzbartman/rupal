<?php

/**
 * @file
 * Saves the views of the page check
 * (`views.view.rupal_v11.yml`, `views.view.rupal_v11_users.yml`, copied to
 * /tmp first) on the views plugins scratch site and rebuilds the router.
 * Scratch sites only: see pages.sh.
 */

use Drupal\Core\Serialization\Yaml;
use Drupal\views\Entity\View;

foreach (['rupal_v11', 'rupal_v11_users'] as $id) {
  if ($existing = View::load($id)) {
    $existing->delete();
  }
  View::create(Yaml::decode(file_get_contents("/tmp/views.view.$id.yml")))->save();
}
\Drupal::service('router.builder')->rebuild();
echo "saved\n";
