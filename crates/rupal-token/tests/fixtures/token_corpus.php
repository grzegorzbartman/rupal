<?php

/**
 * @file
 * Golden data for rupal-token: Token::replace()/replacePlain() of a
 * corpus of strings for saved and unsaved nodes and users, anonymous and
 * admin as the current user, with the bubbled cacheability.
 *
 * Read-only: no entity is saved. Run with the fixed clock (rupal_parity):
 *   docker cp token_corpus.php ddev-rupal-ref-web:/tmp/tok-corpus.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://rupal-ref.ddev.site php:script /tmp/tok-corpus.php > token_corpus.json
 */

use Drupal\Core\Render\BubbleableMetadata;
use Drupal\node\Entity\Node;
use Drupal\user\Entity\User;

// DateFormatter::formatTimeDiffSince() reads REQUEST_TIME of the request,
// not datetime.time: pin it to the fixed clock.
\Drupal::request()->server->set('REQUEST_TIME', \Drupal::time()->getRequestTime());
$token = \Drupal::token();

$nodes = [
  'n1' => Node::load(1),
  'n2' => Node::create([
    'nid' => 4242,
    'vid' => 77,
    'uuid' => '11111111-2222-4333-8444-555555555555',
    'type' => 'article',
    'title' => 'Tom & "Jerry" <b>bold</b> \'q\'',
    'uid' => 0,
    'created' => 951782400,
    'changed' => 1234567890,
    'status' => 0,
    'langcode' => 'en',
    'body' => [
      'value' => "<p>Body &amp; <em>text</em> one.</p><!--break--><p>More</p>",
      'format' => 'basic_html',
    ],
  ]),
  'n3' => Node::create([
    'nid' => 4244,
    'vid' => 78,
    'uuid' => '21111111-2222-4333-8444-555555555555',
    'type' => 'article',
    'title' => 'Über straße',
    'uid' => 1,
    'created' => 86399,
    'changed' => 1700000000,
    'status' => 1,
    'langcode' => 'en',
  ]),
];
$users = [
  'u0' => User::load(0),
  'u1' => User::load(1),
  'u2' => User::create([
    'uid' => 4243,
    'uuid' => '31111111-2222-4333-8444-555555555555',
    'name' => 'O\'Brien & <Co>',
    'mail' => 'obrien+x@example.com',
    'created' => 0,
    'login' => 0,
    'status' => 1,
  ]),
];

$entities = ['node' => [], 'user' => []];
foreach ($nodes as $k => $n) {
  $body = NULL;
  if ($n->hasField('body') && !$n->get('body')->isEmpty()) {
    $item = $n->get('body')[0];
    $body = [
      'value' => $item->value,
      'format' => $item->format,
      'processed' => (string) $item->processed,
    ];
  }
  $entities['node'][$k] = [
    'nid' => (int) $n->id(),
    'uuid' => $n->uuid(),
    'vid' => (int) $n->getRevisionId(),
    'type' => $n->getType(),
    'type_name' => $n->getBundleEntity()->label(),
    'title' => $n->getTitle(),
    'langcode' => $n->language()->getId(),
    'status' => $n->isPublished(),
    'created' => (int) $n->getCreatedTime(),
    'changed' => (int) $n->getChangedTime(),
    'uid' => (int) $n->getOwnerId(),
    'body' => $body,
  ];
}
foreach ($users as $k => $u) {
  $entities['user'][$k] = [
    'uid' => (int) $u->id(),
    'uuid' => $u->uuid(),
    'name' => $u->getAccountName(),
    'mail' => $u->getEmail(),
    'created' => (int) $u->getCreatedTime(),
    'login' => (int) $u->getLastLoginTime(),
  ];
}

$t = [];
foreach (['name', 'slogan', 'mail', 'url', 'url-brief', 'login-url', 'base-url', 'base-path', 'unknown', 'Name'] as $n) {
  $t[] = ["[site:$n]", 'site'];
}
$t[] = ['Welcome to [site:name] at [site:url]! Mail: [site:mail]', 'site'];
foreach ([
  'short', 'medium', 'long', 'raw', 'since', 'custom:Y-m-d H:i:s', 'custom:D, d M Y', 'custom:',
  'custom:l jS \of F Y h:i:s A', 'html_date', 'custom:U e T P c r', 'custom:N w z t L o y a B g G h u v I O',
  'custom:F M n j S W',
] as $n) {
  $t[] = ["[date:$n]", 'date'];
}
foreach ([
  'nid', 'uuid', 'vid', 'type', 'type-name', 'title', 'body', 'summary', 'langcode', 'published_status', 'url',
  'edit-url', 'author', 'created', 'changed', 'author:name', 'author:uid', 'author:mail', 'author:url',
  'author:edit-url', 'author:display-name', 'author:account-name', 'author:created:custom:Y', 'author:last-login',
  'author:last-login:raw', 'created:custom:Y-m-d', 'created:short', 'created:long', 'created:since', 'changed:raw',
  'changed:since', 'changed:custom:c', 'author:created:short', 'foo', 'author:foo', 'created:foo', 'author:name:extra',
] as $n) {
  $t[] = ["[node:$n]", 'node'];
}
foreach ([
  'uid', 'uuid', 'name', 'account-name', 'display-name', 'mail', 'url', 'edit-url', 'last-login', 'created',
  'last-login:short', 'last-login:raw', 'last-login:since', 'created:custom:Y-m-d', 'created:since', 'created:raw',
  'foo', 'one-time-login-url', 'cancel-url',
] as $n) {
  $t[] = ["[user:$n]", 'user'];
}
foreach (['uid', 'name', 'display-name', 'mail', 'url', 'edit-url', 'created:short', 'last-login', 'last-login:custom:Y', 'foo'] as $n) {
  $t[] = ["[current-user:$n]", 'current'];
}
foreach ([
  '[node:title] by [node:author] on [node:created:custom:Y-m-d] at [site:name]',
  'Hello [user:name], visit [site:login-url] or [user:url].',
  '[node:]', '[:title]', '[node title]', '[[node:title]]', '[node:title', 'node:title]', '[ node:title]',
  '[node:title ]', '[NODE:title]', '[url:path]', '[url:absolute]', '[random:hash:md5]', '[random:number]',
  '[current-page:title]', '[current-date:short]', '[user:name] and again [user:name]',
  '[node:title][node:nid][node:title]', "Line1\n[node:title]\n[site:name]", 'No tokens here.', '',
  'a [b] c [d:] e', '[site:name:extra]', '[date:custom:[Y]]', '[date:custom:Y]-[date:custom:m]',
  '<p>[node:title]</p>', '&amp; [site:name] &lt;', '[user:mail] <[user:mail]>', '[node:author:mail] [current-user:mail]',
] as $s) {
  $t[] = [$s, 'mixed'];
}

$datasets = [
  'site' => [[]],
  'date' => [
    ['date' => NULL], ['date' => 1767225600], ['date' => 951782400], ['date' => 1796183123],
    ['date' => 86399], ['date' => 1700000000],
  ],
  'node' => [['node' => 'n1'], ['node' => 'n2'], ['node' => 'n3']],
  'user' => [['user' => 'u1'], ['user' => 'u0'], ['user' => 'u2']],
  'current' => [[]],
  'mixed' => [['node' => 'n1', 'user' => 'u1'], ['node' => 'n2', 'user' => 'u2']],
];
$optionsets = [[], ['clear' => TRUE], ['langcode' => 'en']];
$switcher = \Drupal::service('account_switcher');

$cases = [];
foreach ([0, 1] as $current) {
  if ($current) {
    $switcher->switchTo(User::load(1));
  }
  foreach ($t as [$text, $kind]) {
    // The current user changes only site, current-user and mixed texts.
    if ($current && !in_array($kind, ['current', 'mixed', 'site'], TRUE)) {
      continue;
    }
    foreach ($datasets[$kind] as $ds) {
      foreach ($optionsets as $oi => $options) {
        foreach (['replace', 'plain'] as $mode) {
          if ($oi > 0 && $mode === 'plain' && $kind !== 'mixed') {
            continue;
          }
          $data = [];
          if (isset($ds['date'])) {
            $data['date'] = $ds['date'];
          }
          if (isset($ds['node'])) {
            $data['node'] = $nodes[$ds['node']];
          }
          if (isset($ds['user'])) {
            $data['user'] = $users[$ds['user']];
          }
          $meta = new BubbleableMetadata();
          try {
            $out = $mode === 'replace'
              ? (string) $token->replace($text, $data, $options, $meta)
              : $token->replacePlain($text, $data, $options, $meta);
            $err = NULL;
          }
          catch (\Throwable $e) {
            $out = NULL;
            $err = get_class($e) . ': ' . $e->getMessage();
          }
          $cases[] = [
            'text' => $text,
            'mode' => $mode,
            'current_user' => $current,
            'data' => (object) $ds,
            'options' => (object) $options,
            'out' => $out,
            'error' => $err,
            'tags' => $meta->getCacheTags(),
            'contexts' => $meta->getCacheContexts(),
            'max_age' => $meta->getCacheMaxAge(),
          ];
        }
      }
    }
  }
  if ($current) {
    $switcher->switchBack();
  }
}
$site = [
  'base_url' => \Drupal::service('router.request_context')->getCompleteBaseUrl(),
  'request_time' => \Drupal::time()->getRequestTime(),
  'timezone' => date_default_timezone_get(),
  'config' => [],
];
foreach ([
  'system.site', 'user.settings', 'core.date_format.short', 'core.date_format.medium', 'core.date_format.long',
  'core.date_format.fallback', 'core.date_format.html_date', 'system.date', 'node.type.article',
  'core.entity_view_display.node.article.teaser',
] as $c) {
  $site['config'][$c] = \Drupal::config($c)->getRawData();
}
echo json_encode(['site' => $site, 'entities' => $entities, 'cases' => $cases], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
