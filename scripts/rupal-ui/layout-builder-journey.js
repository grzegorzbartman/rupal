// Layout Builder on Rupal's themes (the
// no-JS UI): Layout Builder is turned on for the `page` content type's
// default display, a section is added above the generated one, the
// "Powered by Rupal" block is added to it, the layout is saved, a new page
// shows the block, and Layout Builder is turned off again through its
// confirm form. Checks the messages, the display's
// `third_party_settings.layout_builder` and the node page.
//
// "Use Layout Builder" on Manage display answers 501 (`preSave()` of
// `LayoutBuilderEntityViewDisplay` is not ported): the journey turns it on
// through the single config import instead, with the section that
// `preSave()` would generate from the display's components.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/layout-builder-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');
const crypto = require('crypto');

const DISPLAY = 'core.entity_view_display.node.page.default';
const LAYOUT = '/admin/structure/types/manage/page/display/default/layout';
const STORAGE = 'defaults/node.page.default';

// The one-column section `LayoutBuilderEntityViewDisplay::preSave()` makes
// of the display's components.
function generatedSection(display) {
  const components = {};
  for (const [name, c] of Object.entries(display.content || {})) {
    const uuid = crypto.randomUUID();
    const field = name !== 'links';
    components[uuid] = {
      uuid,
      region: 'content',
      configuration: field
        ? {
          id: `field_block:node:page:${name}`, label: name === 'body' ? 'Body' : name, label_display: '0', provider: 'layout_builder',
          context_mapping: { entity: 'layout_builder.entity', view_mode: 'view_mode' },
          formatter: { type: c.type, label: c.label, settings: c.settings || {}, third_party_settings: c.third_party_settings || {} },
        }
        : {
          id: `extra_field_block:node:page:${name}`, label: 'Links', label_display: '0', provider: 'layout_builder',
          context_mapping: { entity: 'layout_builder.entity' },
          formatter: { settings: {}, third_party_settings: {} },
        },
      weight: c.weight || 0,
      additional: {},
    };
  }
  return { layout_id: 'layout_onecol', layout_settings: { label: '' }, components, third_party_settings: {} };
}

async function follow(j, selector) {
  const link = j.page.locator(selector).first();
  await Promise.all([j.page.waitForNavigation({ waitUntil: 'networkidle' }), link.click()]);
}

journey('layout builder', async (j) => {
  const { page } = j;
  const original = j.config(DISPLAY);
  const manage = await j.open('/admin/structure/types/manage/page/display/default');
  await j.step('manage display shows the layout options', manage.status() === 200
    && await page.locator('input[name="layout[enabled]"]').count() === 1);

  // Turn Layout Builder on (single import; see above).
  const display = JSON.parse(JSON.stringify(original));
  display.dependencies.module = [...new Set([...(display.dependencies.module || []), 'layout_builder', 'layout_discovery'])].sort();
  display.third_party_settings = { layout_builder: { enabled: true, allow_custom: false, sections: [generatedSection(original)] } };
  delete display._core;
  await j.open('/admin/config/development/configuration/single/import');
  await j.fill({ config_type: 'entity_view_display' });
  // JSON is a YAML flow mapping.
  await j.fill({ import: JSON.stringify(display) });
  await j.submit('Import');
  await j.submit('Confirm');
  let lb = (j.config(DISPLAY).third_party_settings || {}).layout_builder || {};
  await j.step('layout builder on', /imported successfully/.test(await j.message()) && lb.enabled === true && lb.sections.length === 1,
    await j.message());

  // The layout page from Manage display.
  await j.open('/admin/structure/types/manage/page/display/default');
  await follow(j, `main a[href="${LAYOUT}"]`);
  await j.step('layout page', j.path() === LAYOUT && /Add section/.test(await j.text()) && /Body/.test(await j.text()), j.path());

  // A two-column section above the generated one.
  await follow(j, `main a[href^="/layout_builder/choose/section/${STORAGE}/0"]`);
  await j.step('choose a layout', /Two column/.test(await j.text()), j.path());
  await follow(j, `main a[href*="/layout_builder/configure/section/${STORAGE}/0/layout_twocol_section"]`);
  await j.step('section form', await page.locator('input[name="layout_settings[label]"]').count() === 1, j.path());
  await j.fill({ 'layout_settings[label]': 'Journey top' });
  await j.submit('Add section');
  await j.step('section added', j.path() === LAYOUT && /Journey top/.test(await j.text()), j.path());

  // The "Powered by Rupal" block in its first region.
  await follow(j, `main a[href^="/layout_builder/choose/block/${STORAGE}/0/first"]`);
  await j.step('choose a block', await page.locator('main a[href*="/system_powered_by_block"]').count() === 1, j.path());
  await follow(j, 'main a[href*="/system_powered_by_block"]');
  await j.step('block form', await page.locator('input[name="settings[label]"]').count() === 1, j.path());
  await j.fill({ 'settings[label]': 'Journey block', 'settings[label_display]': true });
  await j.submit('Add block');
  await j.step('block added (unsaved)', j.path() === LAYOUT && /Journey block/.test(await j.text()) && /unsaved changes/i.test(await j.text()), j.path());

  await j.submit('Save layout');
  const m = await j.message();
  lb = j.config(DISPLAY).third_party_settings.layout_builder;
  const top = lb.sections[0];
  const block = Object.values(top.components || {})[0];
  await j.step('layout saved', /layout has been saved/.test(m) && lb.sections.length === 2 && top.layout_id === 'layout_twocol_section'
    && top.layout_settings.label === 'Journey top' && block && block.configuration.id === 'system_powered_by_block' && block.region === 'first',
    `${m}; sections ${lb.sections.length}`);

  // A page shows the block.
  await j.open('/node/add/page');
  await j.fill({ 'title[0][value]': 'Journey layout page' });
  await j.submit('Save');
  const nodePath = j.path();
  const shown = await page.evaluate(() => {
    const b = Array.from(document.querySelectorAll('main h2')).find((h) => /Journey block/.test(h.textContent));
    return !!b && /Powered by/.test(b.parentElement.textContent);
  });
  await j.step('page shows the block', /^\/node\/\d+$/.test(nodePath) && shown, nodePath);

  // Turn Layout Builder off again (its confirm form), then delete the page.
  await j.open(`${LAYOUT}/disable`);
  await j.step('disable form', /disable Layout Builder/i.test(await j.text()));
  await j.submit('Disable Layout Builder');
  lb = (j.config(DISPLAY).third_party_settings || {}).layout_builder || {};
  await j.step('layout builder off', lb.enabled === false && /disabled/i.test(await j.message()), await j.message());
  await j.open(`${nodePath}/delete`);
  await j.submit('Delete');
});
