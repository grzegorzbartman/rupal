<?php
// Golden output of PHP Twig for float printing (rupal-twig float_to_string).
$tpl = <<<'TWIG'
a={{ 100000000000000.0 }}|b={{ 10.0 ** 14 }}|c={{ 10.0 ** 15 }}|d={{ 0.1 + 0.2 }}|e={{ 1.5 }}|f={{ 2.0 }}|g={{ 0.0001 }}|h={{ 0.00001 }}|i={{ -0.0 }}|j={{ 123456789012345.0 }}|k={{ 12345678901234.5 }}|l={{ 1/3 }}|m={{ f1 }}|n={{ f2 }}|o={{ f3 }}|p={{ [1.0, 2.5, f6]|join(',') }}|q={{ 'x' ~ f1 }}|r={{ f4 }}|s={{ f5 }}|t={{ 7 / 2 }}|u={{ 4 / 2 }}|v={{ 99999999999999.99 }}|w={{ f1|round }}|x={{ f1 * 10 }}
TWIG;
$env = new \Twig\Environment(new \Twig\Loader\ArrayLoader(['t' => $tpl]), ['autoescape' => 'html']);
echo $env->render('t', ['f1' => 1e14, 'f2' => 1e15, 'f3' => -1.25e-7, 'f4' => 1767225600.1234567, 'f5' => NAN, 'f6' => 1e20]);
echo "\n";
