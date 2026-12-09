<?php

/**
 * @file
 * Evaluates the PHP sections of Twig 3.31.1 integration fixtures to JSON.
 *
 * Each `--DATA--`, `--CONFIG--` and `--CONDITION--` section of a `.test` file
 * is PHP code. This script runs it once (PHP 8.5, DDEV reference site) and
 * writes `<name>.test.json` next to each fixture. The Rust runner
 * (`tests/twig_conformance.rs`) reads these files; it never runs PHP.
 *
 * Value encoding (the same as `rupal_twig::value_from_json`, plus markers):
 * - PHP list arrays are JSON arrays, other arrays are JSON objects (key order kept).
 * - `Twig\Markup` is `{"__markup": "..."}`.
 * - `stdClass` is a JSON object (public properties); recorded in "objects".
 * - A string that is not UTF-8 is `{"__php_object": "non-utf8-string"}` (skipped).
 * - `ArrayObject` and `ArrayIterator` are arrays (`getArrayCopy()`); recorded in "objects".
 * - Any other object is `{"__php_object": "<class>"}`; the case gets a
 *   "skip" reason ("php-object: <class>"), because it needs PHP methods.
 *
 * Usage (see generate.sh): php data.php <Fixtures dir> <out dir>
 */

namespace PHPUnit\Framework {
    if (!class_exists(TestCase::class)) {
        // The reference site has no PHPUnit. IntegrationTest.php only needs
        // the base class to exist; we use the helper classes it defines.
        abstract class TestCase {}
    }
}

namespace {

$fixtures = realpath($argv[1]);
$out = $argv[2];
chdir('/var/www/html');
require 'vendor/autoload.php';
require 'vendor/twig/twig/tests/IntegrationTest.php';

/** Encodes a PHP value for JSON; records objects in $objects. */
function rupal_encode(mixed $v, array &$objects): mixed {
    if (is_array($v)) {
        $r = [];
        foreach ($v as $k => $x) {
            if (is_string($k) && !mb_check_encoding($k, 'UTF-8')) {
                $objects[] = 'non-utf8-string';
                $k = mb_convert_encoding($k, 'UTF-8', 'ISO-8859-1');
            }
            $r[$k] = rupal_encode($x, $objects);
        }
        if (array_is_list($v)) {
            return $r;
        }
        return (object) $r;
    }
    if ($v instanceof \Twig\Markup) {
        return ['__markup' => (string) $v];
    }
    if ($v instanceof \stdClass) {
        $objects[] = 'stdClass';
        return (object) rupal_encode(get_object_vars($v), $objects);
    }
    if (is_resource($v) || get_debug_type($v) === 'resource (closed)') {
        $objects[] = 'resource';
        return ['__php_object' => 'resource'];
    }
    if ($v instanceof \ArrayObject || $v instanceof \ArrayIterator) {
        // Plain data in a Traversable: converted to an array (not skipped).
        $objects[] = get_class($v) . ' (as array)';
        return rupal_encode($v->getArrayCopy(), $objects);
    }
    if (is_object($v)) {
        $class = str_contains(get_class($v), '@anonymous') ? 'class@anonymous' : get_class($v);
        $objects[] = $class;
        return ['__php_object' => $class];
    }
    if (is_string($v) && !mb_check_encoding($v, 'UTF-8')) {
        $objects[] = 'non-utf8-string';
        return ['__php_object' => 'non-utf8-string'];
    }
    if (is_float($v) && (is_nan($v) || is_infinite($v))) {
        $objects[] = 'float:' . var_export($v, true);
        return ['__php_object' => 'float'];
    }
    return $v;
}

$count = 0;
$it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($fixtures));
foreach ($it as $file) {
    if (!preg_match('/\.test$/', $file)) {
        continue;
    }
    $rel = substr($file->getRealpath(), strlen($fixtures) + 1);
    $test = file_get_contents($file->getRealpath());
    $result = ['condition' => null, 'outputs' => []];
    $outputs = [];
    // The same regular expressions as Twig\Test\IntegrationTestCase.
    if (preg_match('/--TEST--\s*(.*?)\s*(?:--CONDITION--\s*(.*))?\s*(?:--DEPRECATION--\s*(.*?))?\s*((?:--TEMPLATE(?:\(.*?\))?--(?:.*?))+)\s*(?:--DATA--\s*(.*))?\s*--EXCEPTION--\s*(.*)/sx', $test, $match)) {
        $condition = $match[2];
        $outputs = [[null, $match[5], null, '']];
    } elseif (preg_match('/--TEST--\s*(.*?)\s*(?:--CONDITION--\s*(.*))?\s*(?:--DEPRECATION--\s*(.*?))?\s*((?:--TEMPLATE(?:\(.*?\))?--(?:.*?))+)--DATA--.*?--EXPECT--.*/s', $test, $match)) {
        $condition = $match[2];
        preg_match_all('/--DATA--(.*?)(?:--CONFIG--(.*?))?--EXPECT--(.*?)(?=\-\-DATA\-\-|$)/s', $test, $outputs, \PREG_SET_ORDER);
    } else {
        fwrite(STDERR, "invalid test: $rel\n");
        continue;
    }
    if ($condition) {
        $ret = false;
        try {
            eval('$ret = ' . $condition . ';');
        } catch (\Throwable $e) {
            $ret = false;
        }
        $result['condition'] = (bool) $ret;
    }
    foreach ($outputs as $o) {
        $objects = [];
        $case = ['data' => new \stdClass(), 'config' => new \stdClass(), 'objects' => [], 'skip' => null];
        try {
            $data = ($o[1] ?? '') !== '' && trim($o[1]) !== '' ? eval($o[1] . ';') : [];
            $case['data'] = (object) rupal_encode($data ?? [], $objects);
        } catch (\Throwable $e) {
            $case['skip'] = 'data-eval-error: ' . get_class($e) . ': ' . $e->getMessage();
        }
        if (!empty($o[2])) {
            $config = eval($o[2] . ';');
            $case['config'] = (object) rupal_encode($config, $objects);
        }
        $objects = array_values(array_unique($objects));
        $case['objects'] = $objects;
        foreach ($objects as $class) {
            if ($class !== 'stdClass' && !str_ends_with($class, ' (as array)') && $case['skip'] === null) {
                $case['skip'] = "php-object: $class";
            }
        }
        $result['outputs'][] = $case;
    }
    $target = "$out/$rel.json";
    @mkdir(dirname($target), 0777, true);
    file_put_contents($target, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_INVALID_UTF8_SUBSTITUTE | JSON_THROW_ON_ERROR) . "\n");
    $count++;
}
echo "wrote $count files\n";

}
