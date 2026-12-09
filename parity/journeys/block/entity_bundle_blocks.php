<?php

/**
 * @file
 * Scratch site only: blocks with `entity_bundle` conditions.
 *
 * Writes block.block.bwf_<case> (the powered-by block, label "BWF <case>")
 * into the default theme's `content` region with one condition each,
 * bypassing the block form like config from elsewhere. BWF_CASES=<a,b> picks
 * cases (default: all). Then entity_bundle_presence.py on PHP and Rupal.
 * Needs node types article/page, vocabulary tags, node 1 (article), node 2
 * (page), term 1 (tags). `unknown`, `no_service`, `node_on_lang_b` make every
 * page answer 500: run them alone. Delete the blocks with `drush cdel`.
 */

$which = getenv('BWF_CASES') ?: 'all';
$cases = [
  'unknown' => ['entity_bundle:no_such_type', [], ['x' => 'x']],
  'unmapped' => ['entity_bundle:node', [], ['article' => 'article']],
  'node_on_term' => ['entity_bundle:node', ['node' => '@taxonomy_term.taxonomy_term_route_context:taxonomy_term'], ['tags' => 'tags']],
  'node_on_user' => ['entity_bundle:node', ['node' => '@user.current_user_context:current_user'], []],
  'node_on_user_b' => ['entity_bundle:node', ['node' => '@user.current_user_context:current_user'], ['article' => 'article']],
  'bc_on_node' => ['entity_bundle:block_content', ['block_content' => '@node.node_route_context:node'], ['article' => 'article']],
  'bc_unmapped' => ['entity_bundle:block_content', [], []],
  'node_bad_id' => ['entity_bundle:node', ['node' => '@node.node_route_context:foo'], ['article' => 'article']],
  'node_neg_term' => ['entity_bundle:node', ['node' => '@taxonomy_term.taxonomy_term_route_context:taxonomy_term'], ['tags' => 'tags'], TRUE],
  'term_on_node' => ['entity_bundle:taxonomy_term', ['taxonomy_term' => '@node.node_route_context:node'], ['article' => 'article']],
  'no_service' => ['entity_bundle:node', ['node' => '@no_such.service:node'], ['article' => 'article']],
  'node_on_lang_b' => ['entity_bundle:node', ['node' => '@language.current_language_context:language_interface'], ['article' => 'article']],
  'node_on_lang' => ['entity_bundle:node', ['node' => '@language.current_language_context:language_interface'], []],
];
$theme = \Drupal::config('system.theme')->get('default');
foreach ($cases as $name => $c) {
  if ($which !== 'all' && !in_array($name, explode(',', $which))) {
    continue;
  }
  [$plugin, $mapping, $bundles] = $c;
  $vis = ['id' => $plugin, 'negate' => $c[3] ?? FALSE, 'bundles' => $bundles];
  if ($mapping) {
    $vis['context_mapping'] = $mapping;
  }
  \Drupal::configFactory()->getEditable("block.block.bwf_$name")->setData([
    'uuid' => \Drupal::service('uuid')->generate(),
    'langcode' => 'en',
    'status' => TRUE,
    'dependencies' => ['theme' => [$theme]],
    'id' => "bwf_$name",
    'theme' => $theme,
    'region' => 'content',
    'weight' => 50,
    'provider' => NULL,
    'plugin' => 'system_powered_by_block',
    'settings' => ['id' => 'system_powered_by_block', 'label' => "BWF $name", 'label_display' => 'visible', 'provider' => 'system'],
    'visibility' => [$plugin => $vis],
  ])->save();
  echo "bwf_$name\n";
}
