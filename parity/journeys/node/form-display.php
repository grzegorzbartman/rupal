<?php
// Temporary article form display (Drupal 11 standard, without the image widget)
// for the body/tags journey. Argument: create | delete.
use Drupal\Core\Entity\Entity\EntityFormDisplay;

$op = $extra[0] ?? 'create';
$id = 'node.article.default';
if ($op === 'delete') {
  if ($d = EntityFormDisplay::load($id)) {
    $d->delete();
    echo "deleted\n";
  }
  return;
}
if (EntityFormDisplay::load($id)) {
  echo "exists\n";
  return;
}
$d = EntityFormDisplay::create([
  'targetEntityType' => 'node',
  'bundle' => 'article',
  'mode' => 'default',
  'status' => TRUE,
]);
$d->setComponent('body', ['type' => 'text_textarea', 'weight' => 1, 'settings' => ['rows' => 9, 'placeholder' => '']]);
$d->setComponent('created', ['type' => 'datetime_timestamp', 'weight' => 10]);
$d->setComponent('field_tags', ['type' => 'entity_reference_autocomplete_tags', 'weight' => 3, 'settings' => ['match_operator' => 'CONTAINS', 'match_limit' => 10, 'size' => 60, 'placeholder' => '']]);
$d->setComponent('path', ['type' => 'path', 'weight' => 30]);
$d->setComponent('promote', ['type' => 'boolean_checkbox', 'weight' => 15, 'settings' => ['display_label' => TRUE]]);
$d->setComponent('status', ['type' => 'boolean_checkbox', 'weight' => 120, 'settings' => ['display_label' => TRUE]]);
$d->setComponent('sticky', ['type' => 'boolean_checkbox', 'weight' => 16, 'settings' => ['display_label' => TRUE]]);
$d->setComponent('title', ['type' => 'string_textfield', 'weight' => -5, 'settings' => ['size' => 60, 'placeholder' => '']]);
$d->setComponent('uid', ['type' => 'entity_reference_autocomplete', 'weight' => 5, 'settings' => ['match_operator' => 'CONTAINS', 'match_limit' => 10, 'size' => 60, 'placeholder' => '']]);
$d->removeComponent('field_image');
$d->save();
echo "created\n";
