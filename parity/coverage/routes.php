<?php
$out = [];
$p = \Drupal::service("router.route_provider"); foreach (\Drupal::database()->query("SELECT name FROM {router} ORDER BY name")->fetchCol() as $name) { $r = $p->getRouteByName($name);
  $out[] = [
    'name' => $name,
    'path' => $r->getPath(),
    'methods' => $r->getMethods(),
    'req' => $r->getRequirements(),
    'defaults' => array_filter($r->getDefaults(), fn($v) => is_scalar($v)),
    'params' => array_keys($r->getOption('parameters') ?? []),
    'vars' => $r->compile()->getPathVariables(),
    'admin' => (bool) $r->getOption('_admin_route'),
  ];
}
echo json_encode($out, JSON_UNESCAPED_SLASHES);
