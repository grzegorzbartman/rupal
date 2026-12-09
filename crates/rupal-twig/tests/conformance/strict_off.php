<?php

/**
 * @file
 * Renders the `--EXCEPTION--` fixtures of Twig 3.31.1 with strict_variables off.
 *
 * The Twig integration tests run with `strict_variables => true`; Drupal runs
 * with it off. A fixture whose expected exception only comes from strict
 * variables (an undefined variable, attribute or key) renders without error
 * when the option is off. This script finds these fixtures: it loads and
 * renders each EXCEPTION fixture twice (strict on and off) with the same
 * environment as `IntegrationTestCase::doIntegrationTest()` and writes
 * `strict_variables_off.json` with the fixtures that fail only with strict
 * variables, and their output with the option off (trimmed like the runner).
 *
 * Usage (see generate.sh): php strict_off.php <Fixtures dir> <out file>
 */

namespace PHPUnit\Framework {
    if (!class_exists(TestCase::class)) {
        abstract class TestCase {}
    }
}

namespace {

$fixtures = realpath($argv[1]);
$out = $argv[2];
chdir('/var/www/html');
require 'vendor/autoload.php';
require 'vendor/twig/twig/tests/IntegrationTest.php';

/** Builds the environment of IntegrationTestCase::doIntegrationTest(). */
final class RupalStrictProbe extends \Twig\Tests\IntegrationTest {
    public function env(array $templates, array $config): \Twig\Environment {
        $twig = new \Twig\Environment(new \Twig\Loader\ArrayLoader($templates), $config);
        $twig->addGlobal('global', 'global');
        foreach ($this->getRuntimeLoaders() as $l) { $twig->addRuntimeLoader($l); }
        foreach ($this->getExtensions() as $e) { $twig->addExtension($e); }
        foreach ($this->getTwigFilters() as $f) { $twig->addFilter($f); }
        foreach ($this->getTwigTests() as $t) { $twig->addTest($t); }
        foreach ($this->getTwigFunctions() as $f) { $twig->addFunction($f); }
        foreach ($this->getUndefinedFilterCallbacks() as $c) { $twig->registerUndefinedFilterCallback($c); }
        foreach ($this->getUndefinedFunctionCallbacks() as $c) { $twig->registerUndefinedFunctionCallback($c); }
        foreach ($this->getUndefinedTestCallbacks() as $c) { $twig->registerUndefinedTestCallback($c); }
        foreach ($this->getUndefinedTokenParserCallbacks() as $c) { $twig->registerUndefinedTokenParserCallback($c); }
        return $twig;
    }
}

/** Loads all templates and renders index.twig; returns [ok, output or error]. */
function rupal_try(RupalStrictProbe $probe, array $templates, array $data, bool $strict): array {
    $twig = $probe->env($templates, ['cache' => false, 'strict_variables' => $strict]);
    set_error_handler(static fn () => true, \E_USER_DEPRECATED);
    try {
        foreach (array_keys($templates) as $name) {
            $twig->load($name);
        }
        return [true, trim($twig->render('index.twig', $data), "\n ")];
    } catch (\Throwable $e) {
        return [false, get_class($e) . ': ' . $e->getMessage()];
    } finally {
        restore_error_handler();
    }
}

$probe = new RupalStrictProbe();
$result = [];
$it = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($fixtures));
$files = [];
foreach ($it as $file) {
    if (preg_match('/\.test$/', $file)) {
        $files[] = $file->getRealpath();
    }
}
sort($files);
foreach ($files as $path) {
    $rel = substr($path, strlen($fixtures) + 1);
    $test = file_get_contents($path);
    if (!preg_match('/--TEST--\s*(.*?)\s*(?:--CONDITION--\s*(.*))?\s*(?:--DEPRECATION--\s*(.*?))?\s*((?:--TEMPLATE(?:\(.*?\))?--(?:.*?))+)\s*(?:--DATA--\s*(.*))?\s*--EXCEPTION--\s*(.*)/sx', $test, $match)) {
        continue;
    }
    $templates = [];
    preg_match_all('/--TEMPLATE(?:\((.*?)\))?--(.*?)(?=\-\-TEMPLATE|$)/s', $match[4], $tm, \PREG_SET_ORDER);
    foreach ($tm as $t) {
        $templates[$t[1] ?: 'index.twig'] = $t[2];
    }
    try {
        $data = trim($match[5]) !== '' ? eval($match[5] . ';') : [];
    } catch (\Throwable $e) {
        continue;
    }
    [$strictOk, $strictOut] = rupal_try($probe, $templates, $data ?? [], true);
    [$ok, $output] = rupal_try($probe, $templates, $data ?? [], false);
    if (!$strictOk && $ok) {
        $result[$rel] = ['strict_error' => $strictOut, 'output' => $output];
    }
}
file_put_contents($out, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n");
echo 'strict_variables-only fixtures: ' . count($result) . "\n";

}
