<?php

/**
 * @file
 * Golden data of the views plugins on the views plugins
 * scratch site (parity/views-plugins/scratch.sh, `vp-scratch`): each case
 * builds the in-memory view `plugins/views.view.rupal_plugins.yml` with
 * the case's display options (`options`, replacing the default display's)
 * and optionally another base table (`base`), runs it as the case's user
 * on the case's request (path, query, route parameters `node`/`user`) and
 * prints the SQL, the arguments after the default arguments, the title,
 * the rows and the flags (`abort`, `fail`, `denied`, `empty`, `access`).
 *
 * Read-only: every case runs in a transaction that is rolled back; the
 * cache plugin is `none` unless the case sets one. Usage:
 *   docker cp plugins_matrix.php ddev-rupal-ref-web:/tmp/views-plugins-matrix.php
 *   docker cp plugins/views.view.rupal_plugins.yml ddev-rupal-ref-web:/tmp/views.view.rupal_plugins.yml
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://vp-scratch php:script /tmp/views-plugins-matrix.php > plugins_matrix.json
 */

use Drupal\Core\Form\FormState;
use Drupal\Core\Serialization\Yaml;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\node\Entity\Node;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\Routing\Route;

/**
 * One handler item: `[$id => [...]]`.
 */
function h(string $id, string $table, string $field, string $plugin, array $extra = []): array {
  return [$id => $extra + ['id' => $id, 'table' => $table, 'field' => $field, 'relationship' => 'none', 'plugin_id' => $plugin]];
}

/**
 * A filter item.
 */
function flt(string $id, string $table, string $field, string $plugin, string $operator, $value, array $extra = []): array {
  return h($id, $table, $field, $plugin, $extra + ['operator' => $operator, 'value' => $value, 'group' => 1, 'exposed' => FALSE]);
}

/**
 * The `expose` options of an exposed filter.
 */
function expose(string $identifier, array $extra = []): array {
  return [
    'exposed' => TRUE,
    'expose' => $extra + [
      'operator_id' => $identifier . '_op',
      'label' => ucfirst($identifier),
      'identifier' => $identifier,
      'use_operator' => FALSE,
      'required' => FALSE,
      'remember' => FALSE,
      'multiple' => FALSE,
    ],
  ];
}

/**
 * An argument item.
 */
function arg(string $id, string $table, string $field, string $plugin, array $extra = []): array {
  return h($id, $table, $field, $plugin, $extra + [
    'default_action' => 'ignore',
    'exception' => ['value' => 'all', 'title_enable' => FALSE, 'title' => 'All'],
    'title_enable' => FALSE,
    'title' => '',
    'default_argument_type' => 'fixed',
    'default_argument_options' => [],
    'summary_options' => [],
    'summary' => ['sort_order' => 'asc', 'number_of_records' => 0, 'format' => 'default_summary'],
    'specify_validation' => FALSE,
    'validate' => ['type' => 'none', 'fail' => 'not found'],
    'validate_options' => [],
    'break_phrase' => FALSE,
    'not' => FALSE,
  ]);
}

/**
 * An argument with a default argument plugin.
 */
function arg_default(string $id, string $table, string $field, string $plugin, string $type, array $options, array $extra = []): array {
  return arg($id, $table, $field, $plugin, $extra + [
    'default_action' => 'default',
    'default_argument_type' => $type,
    'default_argument_options' => $options,
  ]);
}

$created = 'node_field_data';
$cases = [];
$add = function (string $name, array $options, array $case = []) use (&$cases) {
  $cases[] = $case + ['name' => $name, 'options' => $options, 'uid' => 1, 'path' => '/', 'query' => [], 'args' => [], 'route' => []];
};

// Filters: numeric operators.
foreach ([
  'between' => ['min' => '3', 'max' => '8', 'value' => ''],
  'not between' => ['min' => '3', 'max' => '8', 'value' => ''],
  'empty' => ['min' => '', 'max' => '', 'value' => ''],
  'not empty' => ['min' => '', 'max' => '', 'value' => ''],
  'regular_expression' => ['min' => '', 'max' => '', 'value' => '^1'],
  'not_regular_expression' => ['min' => '', 'max' => '', 'value' => '^1'],
  '<=' => ['min' => '', 'max' => '', 'value' => '4'],
] as $op => $value) {
  $add('filter-numeric-' . str_replace([' ', '_', '<='], ['-', '-', 'le'], $op), ['filters' => flt('nid', $created, 'nid', 'numeric', $op, $value)]);
}
$add('filter-numeric-between-min-only', ['filters' => flt('nid', $created, 'nid', 'numeric', 'between', ['min' => '10', 'max' => '', 'value' => ''])]);
// Filters: string operators.
foreach (['shorterthan' => '8', 'longerthan' => '8', 'regular_expression' => '^Art', 'not_regular_expression' => '^Art', 'empty' => '', 'not empty' => ''] as $op => $value) {
  $add('filter-string-' . str_replace([' ', '_'], '-', $op), ['filters' => flt('title', $created, 'title', 'string', $op, $value)]);
}
// Filters: date.
$add('filter-date-gt-date', ['filters' => flt('created', $created, 'created', 'date', '>', ['min' => '', 'max' => '', 'value' => '2026-03-01', 'type' => 'date'])]);
$add('filter-date-ge-offset', ['filters' => flt('created', $created, 'created', 'date', '>=', ['min' => '', 'max' => '', 'value' => '-30 days', 'type' => 'offset'])]);
$add('filter-date-lt-offset-weeks', ['filters' => flt('created', $created, 'created', 'date', '<', ['min' => '', 'max' => '', 'value' => '-2 weeks', 'type' => 'offset'])]);
$add('filter-date-between-date', ['filters' => flt('created', $created, 'created', 'date', 'between', ['min' => '2026-01-01', 'max' => '2026-02-01 12:00:00', 'value' => '', 'type' => 'date'])]);
$add('filter-date-not-between-offset', ['filters' => flt('created', $created, 'created', 'date', 'not between', ['min' => '-1 year', 'max' => '+1 day', 'value' => '', 'type' => 'offset'])]);
$add('filter-date-eq-month-offset', ['filters' => flt('changed', $created, 'changed', 'date', '<=', ['min' => '', 'max' => '', 'value' => '+1 month -3 days', 'type' => 'offset'])]);
$add('filter-date-empty', ['filters' => flt('created', $created, 'created', 'date', 'not empty', ['min' => '', 'max' => '', 'value' => '', 'type' => 'date'])]);
$add('filter-date-exposed', ['filters' => flt('created', $created, 'created', 'date', '<', ['min' => '', 'max' => '', 'value' => '', 'type' => 'date'], expose('created'))], ['query' => ['created' => '2026-06-01']]);
$add('filter-date-exposed-none', ['filters' => flt('created', $created, 'created', 'date', '<', ['min' => '', 'max' => '', 'value' => '', 'type' => 'date'], expose('created'))]);
$add('filter-date-exposed-offset-default', ['filters' => flt('created', $created, 'created', 'date', '>', ['min' => '', 'max' => '', 'value' => '-1 year', 'type' => 'offset'], expose('created'))]);
// Filters: the current user, user names.
$add('filter-user-current', ['filters' => flt('uid_current', 'users', 'uid_current', 'user_current', '=', '1', ['relationship' => 'uid']), 'relationships' => h('uid', $created, 'uid', 'standard', ['required' => FALSE])], ['uid' => 2]);
$add('filter-user-not-current', ['filters' => flt('uid_current', 'users', 'uid_current', 'user_current', '=', '0', ['relationship' => 'uid']), 'relationships' => h('uid', $created, 'uid', 'standard', ['required' => TRUE])], ['uid' => 2]);
$add('filter-user-name-in', ['filters' => flt('uid', $created, 'uid', 'user_name', 'in', [2, 4])]);
$add('filter-user-name-not-in', ['filters' => flt('uid', $created, 'uid', 'user_name', 'not in', [2])]);
$add('filter-in-operator-empty', ['filters' => flt('type', $created, 'type', 'bundle', 'not empty', [])]);
// Filters: many to one (taxonomy_index_tid, many_to_one).
$add('filter-tid-or-one', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'or', [1 => 1], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-tid-or-two', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'or', [1 => 1, 4 => 4], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-tid-or-reduce', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'or', [1 => 1, 4 => 4], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => TRUE])]);
$add('filter-tid-and', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'and', [1 => 1, 2 => 2], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-tid-not', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'not', [1 => 1, 4 => 4], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-tid-empty', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'empty', [], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-tid-exposed', ['filters' => flt('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', 'or', [], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE] + expose('tid'))], ['query' => ['tid' => '4']]);
$add('filter-field-tags-or', ['filters' => flt('field_tags_target_id', 'node__field_tags', 'field_tags_target_id', 'taxonomy_index_tid', 'or', [2 => 2], ['type' => 'select', 'vid' => 'tags', 'limit' => TRUE, 'hierarchy' => FALSE, 'reduce_duplicates' => FALSE])]);
$add('filter-user-roles-relationship', ['filters' => flt('roles_target_id', 'user__roles', 'roles_target_id', 'user_roles', 'or', ['editor' => 'editor'], ['relationship' => 'uid']), 'relationships' => h('uid', $created, 'uid', 'standard', ['required' => TRUE])]);
// Sorts.
$add('sort-random-ties', ['sorts' => h('random', 'views', 'random', 'random', ['order' => 'ASC'])]);
foreach (['minute', 'hour', 'day', 'week', 'month', 'year'] as $g) {
  $add("sort-date-$g-ties", ['sorts' => h('created', $created, 'created', 'date', ['order' => 'DESC', 'granularity' => $g]) + h('nid', $created, 'nid', 'standard', ['order' => 'ASC'])]);
}

// Arguments: date formulas.
foreach ([
  'date' => ['created_fulldate', 'date_fulldate', '20260101'],
  'date_year' => ['created_year', 'date_year', '2026'],
  'date_month' => ['created_month', 'date_month', '01'],
  'date_year_month' => ['created_year_month', 'date_year_month', '202601'],
  'date_day' => ['created_day', 'date_day', '01'],
  'date_week' => ['created_week', 'date_week', '1'],
] as $name => [$field, $plugin, $value]) {
  $add("arg-$name", ['arguments' => arg($field, $created, $field, $plugin)], ['args' => [$value]]);
}
$add('arg-date-plain', ['arguments' => arg('created', $created, 'created', 'date')], ['args' => ['2026-01-02']]);
$add('arg-date-year-exception', ['arguments' => arg('created_year', $created, 'created_year', 'date_year')], ['args' => ['all']]);
// Default arguments.
$add('default-fixed', ['arguments' => arg_default('nid', $created, 'nid', 'numeric', 'fixed', ['argument' => '5'])]);
$add('default-raw', ['arguments' => arg_default('nid', $created, 'nid', 'numeric', 'raw', ['index' => 1, 'use_alias' => FALSE])], ['path' => '/content/7/extra']);
$add('default-raw-missing', ['arguments' => arg_default('nid', $created, 'nid', 'numeric', 'raw', ['index' => 4, 'use_alias' => FALSE])], ['path' => '/content/7']);
$add('default-query-parameter', ['arguments' => arg_default('nid', $created, 'nid', 'numeric', 'query_parameter', ['query_param' => 'n', 'fallback' => '2', 'multiple' => 'and'])], ['query' => ['n' => '9']]);
$add('default-query-parameter-fallback', ['arguments' => arg_default('nid', $created, 'nid', 'numeric', 'query_parameter', ['query_param' => 'n', 'fallback' => '2', 'multiple' => 'and'])]);
$add('default-current-user', ['arguments' => arg_default('uid', $created, 'uid', 'numeric', 'current_user', [])], ['uid' => 2]);
$add('default-user-route', ['arguments' => arg_default('uid', $created, 'uid', 'numeric', 'user', ['user' => FALSE])], ['route' => ['user' => 3]]);
$add('default-user-node-owner', ['arguments' => arg_default('uid', $created, 'uid', 'numeric', 'user', ['user' => TRUE])], ['route' => ['node' => 5]]);
$add('default-user-none-fail', ['arguments' => arg_default('uid', $created, 'uid', 'numeric', 'user', ['user' => FALSE])]);
$add('default-node', ['arguments' => arg_default('nid', $created, 'nid', 'node_nid', 'node', [])], ['route' => ['node' => 4]]);
$add('default-node-created', ['arguments' => arg_default('created_year_month', $created, 'created_year_month', 'date_year_month', 'node_created', [])], ['route' => ['node' => 5]]);
$add('default-node-changed', ['arguments' => arg_default('created_year', $created, 'created_year', 'date_year', 'node_changed', [])], ['route' => ['node' => 10]]);
$add('default-date', ['arguments' => arg_default('created_year', $created, 'created_year', 'date_year', 'date', [])]);
// Default actions and validators.
$add('action-empty', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['default_action' => 'empty'])]);
$add('action-not-found', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['default_action' => 'not found'])]);
$add('action-access-denied', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['default_action' => 'access denied'])]);
$add('action-ignore-breaks', ['arguments' => arg('nid', $created, 'nid', 'numeric') + arg('uid', $created, 'uid', 'numeric')], ['args' => []]);
$add('validate-numeric-ok', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['specify_validation' => TRUE, 'validate' => ['type' => 'numeric', 'fail' => 'not found']])], ['args' => ['3']]);
$add('validate-numeric-fail', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['specify_validation' => TRUE, 'validate' => ['type' => 'numeric', 'fail' => 'not found']])], ['args' => ['abc']]);
$add('validate-numeric-fail-empty', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['specify_validation' => TRUE, 'validate' => ['type' => 'numeric', 'fail' => 'empty']])], ['args' => ['x']]);
$add('validate-numeric-break', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['break_phrase' => TRUE, 'specify_validation' => TRUE, 'validate' => ['type' => 'numeric', 'fail' => 'not found']])], ['args' => ['2+3']]);
$add('validate-none', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['specify_validation' => TRUE, 'validate' => ['type' => 'none', 'fail' => 'not found']])], ['args' => ['4']]);
// Arguments: other plugins.
$add('arg-node-type', ['arguments' => arg('type', $created, 'type', 'node_type')], ['args' => ['page']]);
$add('arg-null', ['arguments' => arg('null', 'views', 'null', 'null', ['must_not_be' => FALSE])], ['args' => ['x']]);
$add('arg-tid-tid', ['arguments' => arg('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid')], ['args' => ['1']]);
$add('arg-tid-or', ['arguments' => arg('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', ['break_phrase' => TRUE])], ['args' => ['2+4']]);
$add('arg-tid-and', ['arguments' => arg('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', ['break_phrase' => TRUE])], ['args' => ['1,2']]);
$add('arg-tid-not', ['arguments' => arg('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid', ['not' => TRUE])], ['args' => ['1']]);
$add('arg-string-glossary', ['arguments' => arg('title', $created, 'title', 'string', ['glossary' => TRUE, 'limit' => 1, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => FALSE])], ['args' => ['a']]);
$add('arg-string-transform-dash', ['arguments' => arg('title', $created, 'title', 'string', ['glossary' => FALSE, 'limit' => 0, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => TRUE])], ['args' => ['Zebra-9']]);
$add('arg-string-break-or', ['arguments' => arg('type', $created, 'type', 'node_type', ['break_phrase' => TRUE, 'glossary' => FALSE, 'limit' => 0, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => FALSE])], ['args' => ['page+article']]);
$add('arg-numeric-not', ['arguments' => arg('nid', $created, 'nid', 'numeric', ['not' => TRUE])], ['args' => ['3']]);
// Relationships.
$add('rel-node-term-data', [
  'relationships' => h('term_node_tid', $created, 'term_node_tid', 'node_term_data', ['required' => FALSE, 'vids' => ['tags' => 'tags']]),
  'filters' => flt('name', 'taxonomy_term_field_data', 'name', 'string', 'contains', 'u', ['relationship' => 'term_node_tid']),
]);
$add('rel-node-term-data-required', [
  'relationships' => h('term_node_tid', $created, 'term_node_tid', 'node_term_data', ['required' => TRUE, 'vids' => []]),
]);
$add('rel-entity-reverse', [
  'fields' => h('name', 'taxonomy_term_field_data', 'name', 'field', ['entity_type' => 'taxonomy_term', 'entity_field' => 'name']),
  'sorts' => h('tid', 'taxonomy_term_field_data', 'tid', 'standard', ['order' => 'ASC']),
  'relationships' => h('reverse__node__field_tags', 'taxonomy_term_field_data', 'reverse__node__field_tags', 'entity_reverse', ['required' => TRUE]),
  'filters' => flt('status', 'node_field_data', 'status', 'boolean', '=', '1', ['relationship' => 'reverse__node__field_tags']),
], ['base' => ['taxonomy_term_field_data', 'tid']]);
// Access, exposed form.
$add('access-role-editor', ['access' => ['type' => 'role', 'options' => ['role' => ['editor' => 'editor']]]], ['uid' => 2]);
$add('access-role-other', ['access' => ['type' => 'role', 'options' => ['role' => ['writer' => 'writer']]]], ['uid' => 2]);
$add('exposed-input-required-none', [
  'exposed_form' => ['type' => 'input_required', 'options' => ['submit_button' => 'Apply', 'text_input_required' => 'Select any filter and click on Apply to see results', 'text_input_required_format' => 'basic_html']],
  'filters' => flt('title', $created, 'title', 'string', 'contains', '', expose('title')),
]);

// field plugins, rendered (`render`: the text and the
// links of each field of each row, `getField()`). `views_data` replaces the
// views data's field handler of a column for the case (the views data decides
// the handler; the standard profile has no `boolean`,
// `date`, `url` or `markup` field on node columns).
$render = ['render' => TRUE];
$add('render-boolean', ['fields' =>
  h('sticky', $created, 'sticky', 'boolean', ['type' => 'true-false'])
  + h('promote', $created, 'promote', 'boolean', ['type' => 'custom', 'type_custom_true' => '<b>Promoted</b><script>x</script>', 'type_custom_false' => 'Not promoted'])
  + h('status', $created, 'status', 'boolean', ['type' => 'on-off', 'not' => TRUE])
  + h('status_1', $created, 'status', 'boolean', ['type' => 'boolean'])
  + h('sticky_1', $created, 'sticky', 'boolean', [])
  + h('promote_1', $created, 'promote', 'boolean', ['type' => 'unicode-yes-no'])
  + h('status_2', $created, 'status', 'boolean', ['type' => 'enabled-disabled']),
], $render + ['views_data' => [[$created, 'sticky', ['id' => 'boolean']], [$created, 'promote', ['id' => 'boolean']], [$created, 'status', ['id' => 'boolean']]]]);
$add('render-numeric', ['fields' =>
  h('field_rating_value', 'node__field_rating', 'field_rating_value', 'numeric', [])
  + h('field_rating_value_1', 'node__field_rating', 'field_rating_value', 'numeric', ['set_precision' => TRUE, 'precision' => 2, 'decimal' => ',', 'separator' => '.', 'prefix' => '<b>€</b>', 'suffix' => ' pts'])
  + h('field_rating_value_2', 'node__field_rating', 'field_rating_value', 'numeric', ['format_plural' => TRUE, 'format_plural_string' => "@count point\x03@count points", 'separator' => ''])
  + h('field_rating_value_3', 'node__field_rating', 'field_rating_value', 'numeric', ['hide_empty' => TRUE, 'empty_zero' => TRUE, 'empty' => 'No <em>rating</em>'])
  + h('field_rating_value_4', 'node__field_rating', 'field_rating_value', 'numeric', ['empty_zero' => TRUE, 'empty' => 'None'])
  + h('nid', $created, 'nid', 'numeric', ['separator' => ',', 'set_precision' => TRUE, 'precision' => 1]),
], $render + ['views_data' => [['node__field_rating', 'field_rating_value', ['id' => 'numeric']], [$created, 'nid', ['id' => 'numeric']]]]);
$add('render-date', ['fields' =>
  h('created', $created, 'created', 'date', ['date_format' => 'long'])
  + h('created_1', $created, 'created', 'date', ['date_format' => 'custom', 'custom_date_format' => 'Y-m-d H:i:s O', 'timezone' => 'Europe/Berlin'])
  + h('created_2', $created, 'created', 'date', ['date_format' => 'raw time ago', 'custom_date_format' => '1'])
  + h('created_3', $created, 'created', 'date', ['date_format' => 'time ago'])
  + h('created_4', $created, 'created', 'date', ['date_format' => 'time hence', 'custom_date_format' => '3'])
  + h('created_5', $created, 'created', 'date', ['date_format' => 'time span'])
  + h('created_6', $created, 'created', 'date', ['date_format' => 'raw time span'])
  + h('created_7', $created, 'created', 'date', ['date_format' => 'inverse time span', 'custom_date_format' => '1'])
  + h('changed', $created, 'changed', 'date', ['date_format' => 'html_date'])
  + h('changed_1', $created, 'changed', 'date', [])
  + h('changed_2', $created, 'changed', 'date', ['date_format' => 'medium']),
], $render + ['views_data' => [[$created, 'created', ['id' => 'date']], [$created, 'changed', ['id' => 'date']]]]);
$add('render-url-markup-custom', ['fields' =>
  h('title', $created, 'title', 'url', ['display_as_link' => TRUE])
  + h('title_1', $created, 'title', 'url', ['display_as_link' => FALSE])
  + h('type', $created, 'type', 'markup', [])
  + h('body_value', 'node__body', 'body_value', 'markup', ['empty' => 'No body'])
  + h('nothing', 'views', 'nothing', 'custom', ['alter' => ['alter_text' => TRUE, 'text' => 'Custom <em>text</em> & <script>more</script>']]),
], $render + ['views_data' => [[$created, 'title', ['id' => 'url']], [$created, 'type', ['id' => 'markup', 'format' => 'plain_text']], ['node__body', 'body_value', ['id' => 'markup', 'format' => 'basic_html']]]]);
$links = ['fields' =>
  h('view_node', 'node', 'view_node', 'entity_link', ['text' => '', 'exclude' => TRUE])
  + h('edit_node', 'node', 'edit_node', 'entity_link_edit', ['text' => 'Edit <b>it</b>', 'exclude' => TRUE])
  + h('delete_node', 'node', 'delete_node', 'entity_link_delete', ['text' => ''])
  + h('dropbutton', 'views', 'dropbutton', 'dropbutton', ['fields' => ['view_node' => 'view_node', 'edit_node' => 'edit_node', 'delete_node' => 'delete_node', 'title' => 0], 'destination' => TRUE]),
];
$add('render-links-admin', $links, $render);
$add('render-links-editor', $links, $render + ['uid' => 2]);
$add('render-links-anonymous', $links, $render + ['uid' => 0]);

// argument summaries (`default_action: summary`, the
// `default_summary` and `unformatted_summary` styles): the summary rows
// (`summaryName()`, `summaryArgument()`, the count).
$summary = function (string $id, string $table, string $field, string $plugin, array $extra = [], string $format = 'default_summary', array $summary_options = []) {
  return arg($id, $table, $field, $plugin, $extra + [
    'default_action' => 'summary',
    'summary' => ($extra['summary'] ?? []) + ['sort_order' => 'asc', 'number_of_records' => 0, 'format' => $format],
    'summary_options' => $summary_options + ($format === 'default_summary'
      ? ['base_path' => '', 'count' => TRUE, 'override' => FALSE, 'items_per_page' => 25]
      : ['base_path' => '', 'count' => TRUE, 'override' => FALSE, 'items_per_page' => 25, 'inline' => FALSE, 'separator' => '']),
  ]) ;
};
$GLOBALS['created_table'] = $created;
$add('summary-uid', ['arguments' => $summary('uid', $created, 'uid', 'entity_target_id')]);
$add('summary-uid-by-count', ['arguments' => $summary('uid', $created, 'uid', 'entity_target_id', ['summary' => ['sort_order' => 'desc', 'number_of_records' => 1]])]);
$add('summary-type', ['arguments' => $summary('type', $created, 'type', 'node_type', ['glossary' => FALSE, 'limit' => 0, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => FALSE])]);
$add('summary-title-glossary', ['arguments' => $summary('title', $created, 'title', 'string', ['glossary' => TRUE, 'limit' => 1, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => FALSE])]);
$add('summary-title-transform-dash', ['arguments' => $summary('title', $created, 'title', 'string', ['glossary' => FALSE, 'limit' => 0, 'case' => 'none', 'path_case' => 'none', 'transform_dash' => TRUE], 'unformatted_summary', ['inline' => TRUE, 'separator' => ' | '])]);
foreach (['created_year_month' => 'date_year_month', 'created_year' => 'date_year', 'created_month' => 'date_month', 'created_day' => 'date_day', 'created_week' => 'date_week', 'created_fulldate' => 'date_fulldate'] as $field => $plugin) {
  $add("summary-$plugin", ['arguments' => $summary($field, $created, $field, $plugin)]);
}
$add('summary-second-argument', ['arguments' => arg('type', $created, 'type', 'node_type') + $summary('uid', $created, 'uid', 'entity_target_id')], ['args' => ['article']]);
$add('summary-override-items', ['arguments' => $summary('uid', $created, 'uid', 'entity_target_id', [], 'default_summary', ['override' => TRUE, 'items_per_page' => 2])]);
$add('summary-tid', ['arguments' => $summary('tid', 'taxonomy_index', 'tid', 'taxonomy_index_tid')]);

$yaml = Yaml::decode(file_get_contents('/tmp/views.view.rupal_plugins.yml'));
$db = \Drupal::database();
$switcher = \Drupal::service('account_switcher');
$stack = \Drupal::requestStack();
$views_data = \Drupal::service('views.views_data');
$storage = new \ReflectionProperty($views_data, 'storage');
$out = [];
foreach ($cases as $case) {
  $txn = $db->startTransaction();
  $saved = NULL;
  try {
    if (!empty($case['views_data'])) {
      foreach ($case['views_data'] as [$t]) {
        $views_data->get($t);
      }
      $saved = $storage->getValue($views_data);
      $changed = $saved;
      foreach ($case['views_data'] as [$t, $f, $definition]) {
        $changed[$t][$f]['field'] = $definition;
      }
      $storage->setValue($views_data, $changed);
    }
    \Closure::bind(static function () {
      static::$anyErrors = FALSE;
    }, NULL, FormState::class)();
    // InputRequired::exposedFilterApplied() caches in a static variable.
    $account = $case['uid'] ? User::load($case['uid']) : new AnonymousUserSession();
    $switcher->switchTo($account);
    $request = Request::create($case['path'], 'GET', $case['query']);
    // DateFormatter::formatTimeDiffSince() reads the request's time.
    $request->server->set('REQUEST_TIME', 1796200000);
    $request->setSession(\Drupal::request()->getSession());
    if ($case['route']) {
      $name = isset($case['route']['node']) ? 'entity.node.canonical' : 'entity.user.canonical';
      $raw = [];
      foreach ($case['route'] as $param => $id) {
        $entity = \Drupal::entityTypeManager()->getStorage($param)->load($id);
        $request->attributes->set($param, $entity);
        $raw[$param] = (string) $id;
      }
      $request->attributes->set('_route', $name);
      $request->attributes->set('_route_object', new Route('/' . key($case['route']) . '/{' . key($case['route']) . '}'));
      $request->attributes->set('_raw_variables', new \Symfony\Component\HttpFoundation\InputBag($raw));
    }
    $stack->push($request);
    \Drupal::service('current_route_match')->resetRouteMatch();
    $values = $yaml;
    if (!empty($case['base'])) {
      [$values['base_table'], $values['base_field']] = $case['base'];
    }
    foreach ($case['options'] as $key => $value) {
      $values['display']['default']['display_options'][$key] = $value;
    }
    $view = \Drupal::service('views.executable')->get(\Drupal::entityTypeManager()->getStorage('view')->create($values));
    $view->setRequest($request);
    $view->setDisplay('default');
    if (empty($case['options']['cache'])) {
      $view->display_handler->setOption('cache', ['type' => 'none', 'options' => []]);
    }
    $view->setArguments($case['args']);
    $access = $view->access('default', $account);
    $view->preExecute();
    $view->execute();
    $q = $view->build_info['query'] ?? NULL;
    $cq = $view->build_info['count_query'] ?? NULL;
    $row_ids = [];
    foreach ($view->result as $row) {
      $row_ids[] = (int) $row->{$view->storage->get('base_field')};
    }
    $fields = NULL;
    if (!empty($case['render'])) {
      $fields = [];
      foreach ($view->result as $i => $row) {
        foreach (array_keys($view->field) as $id) {
          $html = (string) $view->style_plugin->getField($i, $id);
          preg_match_all('/href="([^"]*)"/', $html, $m);
          $fields[$i][$id] = [
            'text' => trim(preg_replace('/\s+/u', ' ', html_entity_decode(strip_tags($html), ENT_QUOTES | ENT_HTML5))),
            'hrefs' => array_map('html_entity_decode', $m[1]),
          ];
        }
      }
    }
    $summary_rows = NULL;
    if (!empty($view->build_info['summary'])) {
      $argument = $view->argument[$view->build_info['summary_level']];
      $summary_rows = [];
      foreach ($view->result as $row) {
        $summary_rows[] = [
          'name' => (string) $argument->summaryName($row),
          'argument' => (string) $argument->summaryArgument($row),
          'count' => (int) $row->{$argument->count_alias},
        ];
      }
    }
    $out[] = [
      'name' => $case['name'],
      'base' => $case['base'] ?? NULL,
      'options' => (object) $case['options'],
      'uid' => $case['uid'],
      'path' => $case['path'],
      'query' => (object) $case['query'],
      'route' => (object) $case['route'],
      'view_args' => $case['args'],
      'args_after' => array_values(array_map('strval', $view->args)),
      'title' => (string) $view->getTitle(),
      'sql' => is_object($q) ? (string) $q : NULL,
      'args' => is_object($q) ? (object) $q->arguments() : NULL,
      'count_sql' => is_object($cq) ? (string) $cq : NULL,
      'abort' => !empty($view->build_info['abort']),
      'fail' => !empty($view->build_info['fail']),
      'denied' => !empty($view->build_info['denied']),
      'empty' => $view->executed && !is_object($q),
      'access' => $access,
      'row_ids' => $row_ids,
      'raw_rows' => array_map(fn($r) => array_filter(get_object_vars($r), 'is_scalar'), $view->result),
      'total_rows' => $view->total_rows,
      'current_page' => $view->getCurrentPage(),
    ] + ($fields === NULL ? [] : ['views_data' => $case['views_data'] ?? [], 'fields' => $fields])
      + ($summary_rows === NULL ? [] : ['summary_level' => $view->build_info['summary_level'], 'summary_style' => $view->style_plugin->getPluginId(), 'summary' => $summary_rows]);
    $stack->pop();
    $switcher->switchBack();
  }
  finally {
    if ($saved !== NULL) {
      $storage->setValue($views_data, $saved);
    }
    $txn->rollBack();
    unset($txn);
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
