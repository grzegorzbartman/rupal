<?php

/**
 * @file
 * Content of the workspaces read alterations parity (entity queries, path aliases, the menu tree), after
 * views_setup.php (nodes 1-3 in Live, node 4 created in `stage`).
 *
 * Live: the aliases /wsq-alpha (node 1) and /wsq-gamma (node 3), the main
 * menu links "WSQ Live link" (node 1) and "WSQ Gamma link" (node 3).
 * In `stage`: the alias of node 1 changed to /wsq-alpha-stage, a new alias
 * /wsq-delta (node 4), "WSQ Live link" renamed "WSQ Live link in stage", a new
 * link "WSQ Stage link" (node 4). All tracked.
 *
 * Run once with Drush on the scratch site (query_parity.sh). Never on `db`.
 */

use Drupal\menu_link_content\Entity\MenuLinkContent;
use Drupal\path_alias\Entity\PathAlias;

\Drupal::service('account_switcher')->switchTo(\Drupal\user\Entity\User::load(1));

$alias = function (string $path, string $alias) {
  $a = PathAlias::create(['path' => $path, 'alias' => $alias, 'langcode' => 'en']);
  $a->save();
  return $a;
};
$link = function (string $title, string $uri, int $weight) {
  $l = MenuLinkContent::create([
    'title' => $title,
    'link' => ['uri' => $uri],
    'menu_name' => 'main',
    'weight' => $weight,
  ]);
  $l->save();
  return $l;
};

$alpha_alias = $alias('/node/1', '/wsq-alpha');
$alias('/node/3', '/wsq-gamma');
$live_link = $link('WSQ Live link', 'internal:/node/1', 0);
$link('WSQ Gamma link', 'internal:/node/3', 1);

\Drupal::service('workspaces.manager')->executeInWorkspace('stage', function () use ($alpha_alias, $live_link, $alias, $link) {
  $a = PathAlias::load($alpha_alias->id());
  $a->setAlias('/wsq-alpha-stage');
  $a->save();
  $alias('/node/4', '/wsq-delta');
  $l = MenuLinkContent::load($live_link->id());
  $l->set('title', 'WSQ Live link in stage');
  $l->save();
  $link('WSQ Stage link', 'internal:/node/4', 2);
});

echo "ok\n";
