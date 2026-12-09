<?php

/**
 * @file
 * Golden fixtures for rupal-session (Drupal 12.0.0-rc1, PHP 8.5).
 *
 *   ddev drush php:script rupal-spikes/rupal-sess.php -- <out.json>
 *
 * Writes:
 * - "configuration": SessionConfiguration::getOptions() and hasSession() for
 *   hosts, base paths, HTTP/HTTPS and the session.storage.options variants
 *   (cookie_domain, name_suffix);
 * - "container": the session.storage.options parameter of this site and
 *   settings session_write_interval;
 * - "hash_base64": Crypt::hashBase64() of sample session IDs (the sid column);
 * - "schema": SessionHandler::schemaDefinition() (protected, by reflection).
 * Nothing on the site is changed.
 */

use Drupal\Component\Utility\Crypt;
use Drupal\Core\Session\SessionConfiguration;
use Drupal\Core\Session\SessionHandler;
use Drupal\Core\Site\Settings;
use Symfony\Component\HttpFoundation\Request;

$out = realpath(dirname($extra[0])) . '/' . basename($extra[0]);

$hosts = [
  'rupal-ref.ddev.site', 'rupal-ref-postgres.ddev.site', 'rupal-ref-mariadb.ddev.site',
  'example.com', 'www.example.com', 'EXAMPLE.org', 'sub.example.co.uk', 'localhost',
  '127.0.0.1', '10.0.0.1:8080', 'example.com:8443', '[::1]', '[2001:db8::1]:8080', 'intranet',
  'a.b', '1e5.example', '123.example.com', 'xn--bcher-kva.example',
];
$bases = [
  ['', '/index.php'],
  ['/drupal', '/drupal/index.php'],
  ['/core', '/core/install.php'],
  ['/sub/dir/core', '/sub/dir/core/rebuild.php'],
  ['/score', '/score/index.php'],
];
$variants = [
  'default' => [],
  'cookie_domain .example.com' => ['cookie_domain' => '.example.com'],
  'cookie_domain example.com' => ['cookie_domain' => 'example.com'],
  'cookie_domain localhost' => ['cookie_domain' => 'localhost'],
  'cookie_domain .127.0.0.1' => ['cookie_domain' => '.127.0.0.1'],
  'name_suffix abc' => ['name_suffix' => 'abc'],
];
$defaults = \Drupal::getContainer()->getParameter('session.storage.options');

$configuration = [];
foreach ($variants as $variant => $extra_options) {
  $config = new SessionConfiguration($extra_options + $defaults);
  foreach ($hosts as $host) {
    foreach ($bases as [$base, $script]) {
      foreach (['http', 'https'] as $scheme) {
        $server = [
          'SCRIPT_NAME' => $script,
          'SCRIPT_FILENAME' => '/var/www/html' . $script,
          'PHP_SELF' => $script,
          'HTTP_HOST' => $host,
          'HTTPS' => $scheme === 'https' ? 'on' : 'off',
          'SERVER_PORT' => $scheme === 'https' ? 443 : 80,
        ];
        $request = Request::create("$scheme://$host$script", 'GET', [], [], [], $server);
        $options = $config->getOptions($request);
        $request->cookies->set($options['name'], 'x');
        $configuration[] = [
          'variant' => $variant,
          'host' => $host,
          'php_host' => $request->getHost(),
          'base_path' => $request->getBasePath(),
          'secure' => $request->isSecure(),
          'name' => $options['name'],
          'cookie_domain' => $options['cookie_domain'],
          'cookie_secure' => $options['cookie_secure'],
          'has_session' => $config->hasSession($request),
        ];
      }
    }
  }
}

$hash = [];
foreach (['', 'a', 'abc123', str_repeat('x', 48), Crypt::randomBytesBase64(), 'ünï', bin2hex(random_bytes(16))] as $id) {
  $hash[] = ['id' => $id, 'sid' => Crypt::hashBase64($id)];
}

$schema = (new \ReflectionMethod(SessionHandler::class, 'schemaDefinition'))
  ->invoke(\Drupal::service('session_handler.storage'));

$result = [
  'container' => [
    'session.storage.options' => $defaults,
    'session_write_interval' => Settings::get('session_write_interval', 180),
  ],
  'configuration' => $configuration,
  'hash_base64' => $hash,
  'schema' => $schema,
];
file_put_contents($out, json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n");
echo count($configuration) . " configuration cases\n";
