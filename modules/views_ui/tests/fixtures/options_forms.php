<?php

/**
 * @file
 * Dumps the options forms of views handler and plugin classes as "sentinel"
 * forms that modules/views_ui/src/data/options_forms.rs was drafted from
 * (generator: options_forms.py).
 *
 * Each form is built three ways: with the plugin's option defaults ("base"),
 * with every non-boolean option leaf replaced by the string "@@opt.<path>@@"
 * ("sent"), and once per boolean leaf with only that leaf flipped ("bools":
 * the form paths whose value changed). options_forms.py turns "sent" into a
 * template ({$v: opt.<path>}) and checks that the template with the defaults
 * gives "base" again.
 *
 * Run on the scratch site (standard profile + the article type):
 *   ddev drush --uri=http://vu4-scratch php:script vu4tmp/options_forms.php > options_forms.json
 */

use Drupal\Component\Render\MarkupInterface;
use Drupal\Core\Form\FormState;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\StringTranslation\TranslatableMarkup;
use Drupal\Core\Url;
use Drupal\views\Views;

$view = Views::getView('content');
$view->setDisplay('page_1');
$view->initHandlers();
$display = $view->display_handler;

/**
 * A form array with the callables, objects and markup as strings.
 */
function rupal_plain($v) {
  if (is_array($v)) {
    if (count($v) === 2 && isset($v[0], $v[1]) && is_object($v[0]) && is_string($v[1]) && array_keys($v) === [0, 1]) {
      return get_class($v[0]) . '::' . $v[1];
    }
    $out = [];
    foreach ($v as $k => $c) {
      $out[$k] = rupal_plain($c);
    }
    return $out;
  }
  // Markup keeps its kind: t() strings as {$t, $args} (translated by
  // Rupal), other markup as {$m}.
  if ($v instanceof TranslatableMarkup) {
    $out = ['$t' => $v->getUntranslatedString()];
    if ($args = $v->getArguments()) {
      $out['$args'] = rupal_plain($args);
    }
    return $out;
  }
  if ($v instanceof MarkupInterface) {
    return ['$m' => (string) $v];
  }
  if ($v instanceof Url) {
    return $v->toString();
  }
  if ($v instanceof \Closure) {
    return '__closure';
  }
  if (is_object($v)) {
    if (method_exists($v, '__toString')) {
      return (string) $v;
    }
    return '__object:' . get_class($v);
  }
  return $v;
}

/**
 * The leaves of an options array: [path => value].
 */
function rupal_leaves(array $a, string $prefix = ''): array {
  $out = [];
  foreach ($a as $k => $v) {
    $p = $prefix === '' ? (string) $k : "$prefix.$k";
    if (is_array($v)) {
      $out += rupal_leaves($v, $p);
    }
    else {
      $out[$p] = $v;
    }
  }
  return $out;
}

function rupal_set(array &$a, string $path, $value): void {
  $ref = &$a;
  foreach (explode('.', $path) as $k) {
    $ref = &$ref[$k];
  }
  $ref = $value;
}

/**
 * The paths (key lists) where two form arrays differ.
 */
function rupal_diff($a, $b, array $path = []): array {
  if (is_array($a) && is_array($b)) {
    $out = [];
    foreach (array_unique(array_merge(array_keys($a), array_keys($b))) as $k) {
      $out = array_merge($out, rupal_diff($a[$k] ?? NULL, $b[$k] ?? NULL, array_merge($path, [$k])));
    }
    return $out;
  }
  return $a === $b ? [] : [$path];
}

/**
 * Builds a form three ways (see the file comment).
 *
 * @param callable $build
 *   Builds the form of the given options.
 * @param array $defaults
 *   The option defaults.
 * @param string[] $skip
 *   Option leaves that keep their default value (not used as values).
 */
function rupal_sentinel(callable $inner, array $defaults, array $skip = []): array {
  // Some forms render (token lists): in a render context; what that
  // rendering bubbles (libraries) goes to the form's #attached.
  $build = function (array $options) use ($inner) {
    $context = new RenderContext();
    $form = \Drupal::service('renderer')->executeInRenderContext($context, fn() => $inner($options));
    if (!$context->isEmpty() && ($attachments = $context->pop()->getAttachments())) {
      $form['#attached'] = $attachments;
    }
    return $form;
  };
  // Stored options are strings (a t() default as its string).
  array_walk_recursive($defaults, function (&$v) {
    if ($v instanceof MarkupInterface) {
      $v = (string) $v;
    }
  });
  $base = rupal_plain($build($defaults));
  $sent_opts = $defaults;
  $bools = [];
  foreach (rupal_leaves($defaults) as $path => $value) {
    if (in_array($path, $skip, TRUE)) {
      continue;
    }
    if (is_bool($value)) {
      $flipped = $defaults;
      rupal_set($flipped, $path, !$value);
      $bools[$path] = rupal_diff($base, rupal_plain($build($flipped)));
    }
    else {
      rupal_set($sent_opts, $path, "@@opt.$path@@");
    }
  }
  return [
    'defaults' => $defaults,
    'base' => $base,
    'sent' => rupal_plain($build($sent_opts)),
    'bools' => $bools,
  ];
}

$out = [];

// The handlers: [type, table, field].
$handlers = [
  ['argument', 'node_field_data', 'nid'],
  ['area', 'views', 'area_text_custom'],
  ['area', 'views', 'result'],
  // the argument plugins of revision 10 (one field each).
  ['argument', 'node_field_data', 'created'],
  ['argument', 'node_field_data', 'created_fulldate'],
  ['argument', 'node_field_data', 'created_year_month'],
  ['argument', 'node_field_data', 'created_year'],
  ['argument', 'node_field_data', 'created_month'],
  ['argument', 'node_field_data', 'created_day'],
  ['argument', 'node_field_data', 'created_week'],
  ['argument', 'node_field_data', 'type'],
  ['argument', 'node_field_data', 'title'],
  ['argument', 'node_field_data', 'uid'],
  // the many-to-one arguments; Drupal 12's standard
  // profile has no `many_to_one` argument in its views data: the
  // `taxonomy_index.tid` argument with the plugin replaced.
  ['argument', 'taxonomy_index', 'tid'],
  ['argument', 'taxonomy_index', 'tid', ['id' => 'many_to_one']],
];
$views_data = \Drupal::service('views.views_data');
$storage = new \ReflectionProperty($views_data, 'storage');
// RUPAL_ONLY=<type>.<plugin>,...: only these handlers (a partial dump).
$only = getenv('RUPAL_ONLY') ? explode(',', getenv('RUPAL_ONLY')) : [];
foreach ($handlers as $h) {
  [$type, $table, $field] = $h;
  $saved = NULL;
  if (isset($h[3])) {
    $views_data->get($table);
    $saved = $storage->getValue($views_data);
    $changed = $saved;
    $changed[$table][$field][$type] = $h[3] + $changed[$table][$field][$type];
    $storage->setValue($views_data, $changed);
  }
  $manager = Views::handlerManager($type);
  $probe = $manager->getHandler(['table' => $table, 'field' => $field]);
  $none = [];
  $probe->init($view, $display, $none);
  $defaults = $probe->options;
  unset($defaults['id'], $defaults['table'], $defaults['field'], $defaults['plugin_id']);
  $build = function (array $options) use ($manager, $table, $field, $view, $display) {
    $handler = $manager->getHandler(['table' => $table, 'field' => $field]);
    $options += ['id' => $field, 'table' => $table, 'field' => $field];
    $handler->init($view, $display, $options);
    $form = [];
    $form_state = new FormState();
    $handler->buildOptionsForm($form, $form_state);
    return $form;
  };
  if (!$only || in_array($type . '.' . $probe->getPluginId(), $only, TRUE)) {
    $out['handlers'][$type][$probe->getPluginId()] = rupal_sentinel($build, $defaults, ['relationship', 'group_type']);
  }
  if ($saved !== NULL) {
    $storage->setValue($views_data, $saved);
  }
}

// The plugins of the argument form.
foreach (['argument_default', 'argument_validator', 'style'] as $plugin_type) {
  $manager = Views::pluginManager($plugin_type);
  foreach ($manager->getDefinitions() as $id => $definition) {
    if ($plugin_type === 'style' && !in_array('summary', $definition['display_types'] ?? [], TRUE)) {
      continue;
    }
    if (!empty($definition['no_ui'])) {
      continue;
    }
    $probe = $manager->createInstance($id);
    $none = [];
    $probe->init($view, $display, $none);
    if ($plugin_type === 'style' && !$probe->usesOptions()) {
      continue;
    }
    $defaults = $probe->options;
    $build = function (array $options) use ($manager, $id, $view, $display) {
      $plugin = $manager->createInstance($id);
      $plugin->init($view, $display, $options);
      $form = [];
      $form_state = new FormState();
      $plugin->buildOptionsForm($form, $form_state);
      return $form;
    };
    $out['plugins'][$plugin_type][$id] = rupal_sentinel($build, $defaults);
  }
}

print json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
