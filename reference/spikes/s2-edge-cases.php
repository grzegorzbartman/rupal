<?php

/**
 * @file
 * Spike S2: PHP serialize() edge cases as golden fixtures.
 *
 * Output (TSV, one case per line): label, hex(serialize(value)), and for
 * floats the IEEE 754 bits as big-endian hex (else "-").
 * Run: ddev exec php rupal-spikes/s2-edge-cases.php > php_edge_cases.tsv
 * No Drupal bootstrap. Prints serialize_precision on stderr.
 */

enum Suit: string {
  case Hearts = 'H';
  case Spades = 'S';
}

class Point {
  public $x = 1;
  protected $y = 2;
  private $z = 3;
  public ?Point $next = NULL;
}

class WithMagic {
  public $a = 1;

  public function __serialize(): array {
    return ['a' => $this->a, 7 => 'int key'];
  }

  public function __unserialize(array $data): void {
    $this->a = $data['a'];
  }
}

fwrite(STDERR, 'serialize_precision=' . ini_get('serialize_precision') . ' precision=' . ini_get('precision') . ' PHP=' . PHP_VERSION . "\n");

$cases = [];
$floats = [
  'f_0.1' => 0.1,
  'f_0.0' => 0.0,
  'f_neg0' => -0.0,
  'f_1.0' => 1.0,
  'f_-1.5' => -1.5,
  'f_2.5' => 2.5,
  'f_100' => 100.0,
  'f_1_3' => 1 / 3,
  'f_1e15' => 1e15,
  'f_1e16' => 1e16,
  'f_1e17' => 1e17,
  'f_1e18' => 1e18,
  'f_1e21' => 1e21,
  'f_1e22' => 1e22,
  'f_1e100' => 1e100,
  'f_123456789012345678' => 123456789012345678.0,
  'f_0.001' => 0.001,
  'f_0.0001' => 0.0001,
  'f_0.00001' => 0.00001,
  'f_1.5e-7' => 1.5e-7,
  'f_min_subnormal' => 5e-324,
  'f_max' => PHP_FLOAT_MAX,
  'f_min_normal' => PHP_FLOAT_MIN,
  'f_eps' => PHP_FLOAT_EPSILON,
  'f_inf' => INF,
  'f_neginf' => -INF,
  'f_nan' => NAN,
  'f_0.30000000000000004' => 0.1 + 0.2,
  'f_9007199254740993' => 9007199254740993.0,
  'f_-1e-10' => -1e-10,
  'f_123.456' => 123.456,
];
foreach ($floats as $label => $f) {
  $cases[] = [$label, serialize($f), bin2hex(pack('E', $f))];
}

$scalars = [
  'null' => NULL,
  'true' => TRUE,
  'false' => FALSE,
  'i_0' => 0,
  'i_-1' => -1,
  'i_max' => PHP_INT_MAX,
  'i_min' => PHP_INT_MIN,
  's_empty' => '',
  's_ascii' => 'hello',
  's_quotes' => 'a"b;c:d}{',
  's_multibyte' => "Grüße 日本 🦀",
  's_binary' => "\x00\xff\xfe\n\t\r",
  'a_empty' => [],
  'a_list' => [1, 2, 3],
  'a_int_keys' => [5 => 'a', -3 => 'b', 0 => 'c'],
  'a_mixed_keys' => ['x' => 1, 10 => 2, '007' => 3, '8' => 4, '' => 5],
  'a_nested' => ['a' => ['b' => ['c' => ['d' => [1.5, NULL, TRUE]]]]],
  'a_float_values' => ['weight' => 0.5, 'neg' => -0.0, 'big' => 1e100],
  'a_multibyte_keys' => ['日本' => 'x', 'ü' => ['ß' => 'y']],
];
foreach ($scalars as $label => $v) {
  $cases[] = [$label, serialize($v), '-'];
}

// References: R: (PHP reference) and r: (same object again).
$a = [1, 2];
$a[2] = &$a[0];
$cases[] = ['ref_R', serialize($a), '-'];
$o = new stdClass();
$o->v = 1;
$cases[] = ['ref_r', serialize([$o, $o]), '-'];
$self = new stdClass();
$self->self = $self;
$cases[] = ['ref_r_self', serialize($self), '-'];

// Objects.
$cases[] = ['o_stdclass', serialize((object) ['a' => 1, 'b' => [2]]), '-'];
$p = new Point();
$p->next = new Point();
$cases[] = ['o_visibility', serialize($p), '-'];
$cases[] = ['o_magic_serialize', serialize(new WithMagic()), '-'];
$cases[] = ['o_enum', serialize([Suit::Hearts, Suit::Spades]), '-'];
$cases[] = ['o_arrayobject', serialize(new ArrayObject([1, 2])), '-'];

foreach ($cases as [$label, $ser, $bits]) {
  echo $label, "\t", bin2hex($ser), "\t", $bits, "\n";
}
