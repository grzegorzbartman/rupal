## Server-side trace

`rupal serve` ran under `strace -f -e trace=openat,open` for this run (2026-12-03, branch with `main` f4a108d merged: embedded theme files, no `RUPAL_THEME_DIR`, no
`--docroot`, `RUPAL_DRUPAL_ROOT` unset; the site from a plain `rupal site:install standard`).
From the start of the server to the end of both journeys (pages 01-36 and the front-end pages
50-61 with their content setup, mobile and dark variants) the trace has 290 `openat` calls and 0
paths below a Drupal root: no Twig template, CSS, JS, PHP file, image, YAML definition or config
schema file of Drupal.
