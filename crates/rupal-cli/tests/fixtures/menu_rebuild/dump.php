<?php

/**
 * @file
 * Prints the rows of `menu_tree`, `menu_link_content` and
 * `menu_link_content_data` as JSON: every value as the database returns it
 * (a string or NULL; the serialized columns as their PHP strings). Read-only.
 */

$db = \Drupal::database();
$out = [];
foreach (['menu_tree' => 'mlid', 'menu_link_content' => 'id', 'menu_link_content_data' => 'id'] as $table => $key) {
  $out[$table] = $db->select($table, 't')->fields('t')->orderBy($key)->execute()
    ->fetchAll(\Drupal\Core\Database\Statement\FetchAs::Associative);
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";
