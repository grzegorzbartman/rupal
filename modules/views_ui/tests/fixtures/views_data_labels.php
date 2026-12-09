<?php

/**
 * @file
 * Dumps the labels of the views data that the Views UI shows (table group,
 * field title, title short, help, group, the handler types) and what
 * `ViewsDataHelper::fetchFields()` and `ViewExecutable::addHandler()` read
 * (the tables a table joins to, `skip base`, `no group by`, `sub_type`,
 * `aliases`, `entity type`, `entity field`) as YAML:
 * the stand-in `src/data/views_data_labels.rs` (drafted from this output) until the modules register their
 * full views data.
 *
 *   drush --uri=http://<scratch> php:script views_data_labels.php > views_data_labels.yml
 */

use Drupal\Component\Serialization\Yaml;

$out = [];
// getAll() order: fetchFields() keeps it for options with the same group
// and title.
$all = \Drupal::service('views.views_data')->getAll();
foreach ($all as $table => $data) {
  $t = [];
  if (isset($data['table']['group'])) {
    $t['group'] = (string) $data['table']['group'];
  }
  if (isset($data['table']['base']['title'])) {
    $t['base_title'] = (string) $data['table']['base']['title'];
  }
  if (!empty($data['table']['join'])) {
    $t['join'] = array_keys($data['table']['join']);
  }
  foreach (['entity type', 'help', 'title'] as $k) {
    if (!empty($data['table'][$k])) {
      $t['table ' . $k] = (string) $data['table'][$k];
    }
  }
  $fields = [];
  foreach ($data as $field => $info) {
    if ($field === 'table' || !is_array($info)) {
      continue;
    }
    $f = [];
    foreach (['title', 'title short', 'group', 'help', 'entity field', 'base'] as $k) {
      if (isset($info[$k])) {
        $f[$k] = (string) $info[$k];
      }
    }
    foreach (['skip base', 'aliases'] as $k) {
      if (!empty($info[$k])) {
        $f[$k] = strings($info[$k]);
      }
    }
    $types = [];
    foreach (['field', 'filter', 'sort', 'argument', 'relationship', 'area'] as $type) {
      if (isset($info[$type])) {
        $types[] = $type;
        // A handler type can carry its own title (the "title" of a
        // relationship) and its own help.
        foreach (['title', 'help', 'label', 'type', 'id', 'group', 'title short', 'base'] as $k) {
          if (isset($info[$type][$k])) {
            $f[$type . ' ' . $k] = (string) $info[$type][$k];
          }
        }
        foreach (['skip base', 'sub_type', 'aliases', 'no group by'] as $k) {
          if (!empty($info[$type][$k])) {
            $f[$type . ' ' . $k] = strings($info[$type][$k]);
          }
        }
      }
    }
    $f['types'] = $types;
    $fields[$field] = $f;
  }
  $t['fields'] = $fields;
  $out[$table] = $t;
}
echo Yaml::encode($out);

/**
 * Casts translatable markup in a nested value to strings.
 */
function strings($v) {
  if (is_array($v)) {
    return array_map('strings', $v);
  }
  return is_object($v) ? (string) $v : $v;
}
