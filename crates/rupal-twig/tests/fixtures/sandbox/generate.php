<?php

/**
 * @file
 * Golden data for the Twig sandbox (TwigSandboxPolicy) of Drupal 12.0.0-rc1.
 *
 * Part 1 renders inline templates (`#type => inline_template`, the path for
 * Twig strings from config and the UI) with entity-like probe objects through
 * the real Drupal twig service. Part 2 calls
 * TwigSandboxPolicy::checkMethodAllowed() directly with default and custom
 * `twig_sandbox_allowed_*` settings.
 *
 * Output: sandbox.json in the current folder. Run with generate.sh.
 */

use Drupal\Core\Site\Settings;
use Drupal\Core\Template\Attribute;
use Drupal\Core\Template\Attribute\TwigAllowed;
use Drupal\Core\Template\TwigSandboxPolicy;

$out = getcwd() . '/sandbox.json';
require __DIR__ . '/../bootstrap.inc.php';

/** An entity-like object (the Rust test has the same class). */
class RupalSandboxProbe {

  public $title = 'Public title';

  public function __construct(protected string $name, protected ?RupalSandboxProbe $owner = NULL) {}

  public function id() { return 7; }

  public function label() { return $this->name; }

  public function bundle() { return 'article'; }

  public function get($field) { return 'field:' . $field; }

  public function getOwner() { return $this->owner; }

  public function getOwnerName() { return $this->owner?->label() ?? ''; }

  public function hasField($field) { return $field === 'body'; }

  public function isPublished() { return TRUE; }

  public function toString() { return 'probe:' . $this->name; }

  public function __toString() { return 'Probe ' . $this->name; }

  public function delete() { return 'DELETED'; }

  public function save() { return 'SAVED'; }

  public function setTitle($title) { $this->title = $title; return $this; }

  public function access($op) { return TRUE; }

  #[TwigAllowed]
  public function summary() { return 'summary of ' . $this->name; }

}

$owner = new RupalSandboxProbe('Owner');
$probe = new RupalSandboxProbe('Probe', $owner);

$templates = [
  '{{ probe.id }}',
  '{{ probe.id() }}',
  '{{ probe.label }}',
  '{{ probe.Label }}',
  '{{ probe.bundle() }}',
  "{{ probe.get('body') }}",
  '{{ probe.ownerName }}',
  '{{ probe.owner.label }}',
  '{{ probe.owner() }}',
  "{{ probe.hasField('body') ? 'y' : 'n' }}",
  "{{ probe.isPublished() ? 'yes' : 'no' }}",
  '{{ probe.published }}',
  '{{ probe.title }}',
  '{{ probe }}',
  '{{ probe.toString() }}',
  '{{ probe.summary }}',
  '{{ probe.missing }}',
  '{{ probe.delete() }}',
  '{{ probe.DELETE() }}',
  '{{ probe.save }}',
  "{{ probe.setTitle('x') }}",
  "{{ probe.access('view') ? 'y' : 'n' }}",
  '{{ probe.owner.delete() }}',
  "{% if probe.isPublished() %}{{ probe.label|upper }}{% endif %}",
  "{{ attributes.addClass('a').setAttribute('id', 'x') }}",
];

$renderer = \Drupal::service('renderer');
$cases = [];
foreach ($templates as $template) {
  $context = [
    'probe' => $probe,
    'attributes' => new Attribute(),
  ];
  $build = [
    '#type' => 'inline_template',
    '#template' => $template,
    '#context' => $context,
  ];
  try {
    $output = (string) $renderer->renderInIsolation($build);
    $cases[] = ['template' => $template, 'allowed' => TRUE, 'output' => $output];
  }
  catch (\Twig\Sandbox\SecurityError $e) {
    $cases[] = ['template' => $template, 'allowed' => FALSE, 'error' => $e->getRawMessage()];
  }
}

// Part 2: the policy with settings.
$settings_sets = [
  'default' => [],
  'methods_id_only' => ['twig_sandbox_allowed_methods' => ['id']],
  'prefixes_get_only' => ['twig_sandbox_allowed_prefixes' => ['get']],
  'probe_class_allowed' => ['twig_sandbox_allowed_classes' => ['RupalSandboxProbe']],
  'no_classes' => ['twig_sandbox_allowed_classes' => []],
];
$methods = ['id', 'label', 'bundle', 'get', '__toString', 'toString', 'getOwner', 'hasField', 'isPublished', 'delete', 'save', 'setTitle', 'access', 'summary', 'issue', 'getter', 'Label'];
$original = Settings::getAll();
$checks = [];
foreach ($settings_sets as $set => $values) {
  new Settings($values + $original);
  $policy = new TwigSandboxPolicy();
  foreach ([['RupalSandboxProbe', $probe], ['Drupal\Core\Template\Attribute', new Attribute()]] as [$class, $obj]) {
    foreach ($methods as $method) {
      if ($obj instanceof Attribute && !in_array($method, ['delete', 'save', 'id', 'addClass'], TRUE)) {
        continue;
      }
      try {
        $policy->checkMethodAllowed($obj, $method);
        $checks[] = ['settings' => $set, 'class' => $class, 'method' => $method, 'allowed' => TRUE];
      }
      catch (\Twig\Sandbox\SecurityError $e) {
        $checks[] = ['settings' => $set, 'class' => $class, 'method' => $method, 'allowed' => FALSE, 'error' => $e->getRawMessage()];
      }
      catch (\ReflectionException $e) {
        $checks[] = ['settings' => $set, 'class' => $class, 'method' => $method, 'allowed' => FALSE, 'error' => 'ReflectionException: ' . $e->getMessage()];
      }
    }
  }
}
new Settings($original);

file_put_contents($out, json_encode([
  'settings' => $settings_sets,
  'render' => $cases,
  'policy' => $checks,
], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . "\n");
echo "wrote " . count($cases) . " render cases, " . count($checks) . " policy checks\n";
