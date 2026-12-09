<?php

/**
 * @file
 * Golden data for rupal-typed-data (PHP Drupal 12.0.0-rc1, read-only):
 * - data_types: the DataType plugin definitions (id, primitive, constraints);
 * - casts: getValue(), getCastedValue() and getString() of primitive types;
 * - validations: violations (property path, message) of typed data made with
 *   TypedDataManager::create() from a definition spec and a value.
 */

use Drupal\Core\TypedData\DataDefinition;
use Drupal\Core\TypedData\ListDataDefinition;
use Drupal\Core\TypedData\MapDataDefinition;

$tdm = \Drupal::typedDataManager();

function rupal_n($v) {
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return (string) $v;
  }
  if (is_array($v)) {
    return array_map('rupal_n', $v);
  }
  if (is_float($v) && (is_nan($v) || is_infinite($v))) {
    return ['__float' => (string) $v];
  }
  if (is_object($v)) {
    return ['__class' => get_class($v)];
  }
  return $v;
}

$out = ['data_types' => [], 'casts' => [], 'validations' => []];
$defs = $tdm->getDefinitions();
ksort($defs);
foreach ($defs as $id => $d) {
  $out['data_types'][] = [
    'id' => $id,
    'provider' => $d['provider'],
    'primitive' => is_subclass_of($d['class'], '\Drupal\Core\TypedData\PrimitiveInterface'),
    'list' => is_subclass_of($d['class'], '\Drupal\Core\TypedData\ListInterface'),
    'complex' => is_subclass_of($d['class'], '\Drupal\Core\TypedData\ComplexDataInterface'),
    'constraints' => rupal_n($d['constraints'] ?? []),
    'deriver' => !empty($d['deriver']),
  ];
}

$values = [
  NULL, TRUE, FALSE, 0, 1, -7, 42, PHP_INT_MAX, 1.5, -0.0, 0.1, 1e20, 1.0, 3.0e-7,
  '', '0', '1', '12abc', ' 12', '1e3', '0x1A', 'abc', '-3.9', '  ', 'true', "0.0",
  '2024-01-02T03:04:05', 'P1D', 'ö',
];
$cast_types = ['string', 'integer', 'float', 'boolean', 'uri', 'email', 'timestamp',
  'datetime_iso8601', 'duration_iso8601', 'timespan', 'decimal', 'filter_format'];
foreach ($cast_types as $type) {
  foreach ($values as $v) {
    $data = $tdm->create(DataDefinition::create($type), $v);
    $out['casts'][] = [
      'type' => $type,
      'value' => rupal_n($v),
      'casted' => rupal_n($data->getCastedValue()),
      'string' => $data->getString(),
    ];
  }
}

// Validation cases: [type, required, constraints, value] or a list/map spec.
$cases = [];
$scalars = [NULL, '', 'abc', 'Lorem ipsum dolor sit amet', 0, 5, 100, -1, 1.5, TRUE, FALSE, ' ', 'a@b.cd', 'not an email', 'ab', '12', [1], [], ['x' => 1]];
$specs = [
  ['string', FALSE, []],
  ['string', TRUE, []],
  ['integer', FALSE, []],
  ['integer', TRUE, []],
  ['float', FALSE, []],
  ['boolean', FALSE, []],
  ['email', FALSE, []],
  ['uri', FALSE, []],
  ['timestamp', FALSE, []],
  ['string', FALSE, ['NotBlank' => []]],
  ['string', FALSE, ['NotBlank' => ['allowNull' => TRUE]]],
  ['string', FALSE, ['Length' => ['max' => 5]]],
  ['string', FALSE, ['Length' => ['min' => 3]]],
  ['string', FALSE, ['Length' => ['min' => 2, 'max' => 2]]],
  ['string', FALSE, ['Length' => ['max' => 1]]],
  ['string', FALSE, ['Length' => ['min' => 1]]],
  ['integer', FALSE, ['Range' => ['min' => 0, 'max' => 10]]],
  ['integer', FALSE, ['Range' => ['min' => 1]]],
  ['integer', FALSE, ['Range' => ['max' => 2]]],
  ['float', FALSE, ['Range' => ['min' => '-2147483648', 'max' => '2147483648']]],
  ['string', FALSE, ['AllowedValues' => ['choices' => ['abc', 'ab']]]],
  ['string', FALSE, ['AllowedValues' => ['abc', '12']]],
  ['integer', FALSE, ['Choice' => ['choices' => [0, 5]]]],
  ['string', FALSE, ['Regex' => ['pattern' => '/^[a-z]+$/']]],
  ['string', FALSE, ['Regex' => ['pattern' => '/^\d+$/', 'message' => 'Digits only, not %value.']]],
  ['string', FALSE, ['Email' => []]],
  ['string', FALSE, ['NotNull' => []]],
  ['string', FALSE, ['Uuid' => []]],
  ['any', FALSE, ['Count' => ['min' => 1, 'max' => 1]]],
  ['any', FALSE, ['Count' => ['max' => 0]]],
  ['any', FALSE, ['Count' => ['min' => 2]]],
];
foreach ($specs as [$type, $required, $constraints]) {
  foreach ($scalars as $v) {
    $cases[] = ['kind' => 'data', 'type' => $type, 'required' => $required, 'constraints' => $constraints, 'value' => $v];
  }
}
// Lists and maps.
$list_values = [NULL, [], ['a'], ['a', 'b', 'c'], ['', NULL], [1, 'xyzzy-long-value']];
foreach ($list_values as $v) {
  $cases[] = ['kind' => 'list', 'type' => 'string', 'required' => FALSE, 'constraints' => ['Count' => ['max' => 2]], 'item_constraints' => ['Length' => ['max' => 4]], 'value' => $v];
  $cases[] = ['kind' => 'list', 'type' => 'string', 'required' => TRUE, 'constraints' => [], 'item_constraints' => ['NotBlank' => []], 'value' => $v];
}
$map_values = [NULL, [], ['name' => 'abc', 'age' => 5], ['name' => '', 'age' => 'x'], ['name' => NULL, 'age' => -3], ['age' => 200]];
foreach ($map_values as $v) {
  $cases[] = ['kind' => 'map', 'value' => $v];
}

foreach ($cases as $case_index => $case) {
  $v = $case['value'];
  try {
    if ($case['kind'] === 'data') {
      $def = DataDefinition::create($case['type'])->setRequired($case['required']);
      foreach ($case['constraints'] as $name => $opts) {
        $def->addConstraint($name, $opts);
      }
    }
    elseif ($case['kind'] === 'list') {
      // A unique setting per case: TypedDataManager::getPropertyInstance()
      // caches item prototypes by root item type + settings + property path,
      // so without it a second list spec reuses the first one's item
      // definition (and its constraints).
      $item = DataDefinition::create($case['type'])->setSetting('rupal_case', $case_index);
      foreach ($case['item_constraints'] as $name => $opts) {
        $item->addConstraint($name, $opts);
      }
      $def = ListDataDefinition::createFromItemType($case['type'])->setItemDefinition($item)->setRequired($case['required']);
      foreach ($case['constraints'] as $name => $opts) {
        $def->addConstraint($name, $opts);
      }
    }
    else {
      $def = MapDataDefinition::create()
        ->setPropertyDefinition('name', DataDefinition::create('string')->setRequired(TRUE)->addConstraint('Length', ['max' => 2]))
        ->setPropertyDefinition('age', DataDefinition::create('integer')->addConstraint('Range', ['min' => 0, 'max' => 150]));
    }
    $data = $tdm->create($def, $v);
    $violations = [];
    foreach ($data->validate() as $violation) {
      $violations[] = ['path' => $violation->getPropertyPath(), 'message' => (string) $violation->getMessage()];
    }
    $case['violations'] = $violations;
  }
  catch (\Throwable $e) {
    $case['exception'] = get_class($e) . ': ' . $e->getMessage();
  }
  $case['value'] = rupal_n($v);
  $out['validations'][] = $case;
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
