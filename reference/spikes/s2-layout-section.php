<?php

/**
 * @file
 * Spike S2: PHP serialized Layout Builder sections (field layout_section).
 *
 * Output (TSV): label, hex(serialize(value)), "-".
 * Run: ddev exec php rupal-spikes/s2-layout-section.php > layout_section.tsv
 */

use Drupal\layout_builder\Section;
use Drupal\layout_builder\SectionComponent;

require __DIR__ . '/bootstrap.inc.php';

$section = new Section('layout_twocol_section', ['label' => 'Två kolumner', 'column_widths' => '50-50'], [
  new SectionComponent('2f9b1c4e-0000-4000-8000-000000000001', 'first', [
    'id' => 'field_block:node:article:body',
    'label_display' => '0',
    'context_mapping' => ['entity' => 'layout_builder.entity'],
    'formatter' => ['type' => 'text_default', 'settings' => [], 'third_party_settings' => []],
  ]),
  new SectionComponent('2f9b1c4e-0000-4000-8000-000000000002', 'second', [
    'id' => 'inline_block:basic',
    'label' => 'Inline',
    'block_revision_id' => 7,
    'weight' => 0.5,
  ], ['weight' => 3]),
], ['my_module' => ['flag' => TRUE]]);

// LayoutSectionItem stores serialize($section) in the "section" column.
echo "section_twocol\t", bin2hex(serialize($section)), "\t-\n";
echo "section_empty\t", bin2hex(serialize(new Section('layout_onecol'))), "\t-\n";
