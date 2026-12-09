// Display modes on Rupal's themes (modules/field_ui/src/modes.rs): add a view mode for content enabled for
// `article` (the new display `core.entity_view_display.node.article.<mode>`),
// open its Manage display page through the status message link, edit the
// mode's name, delete it; add a form mode for users and delete it. Checks
// the messages, the lists and the config after each write. Common checks
// per page: scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/display-modes-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

async function machineName(page, value) {
  // The machine name follows the label through machine-name.js; fill it
  // when the script left it empty (the field is then shown).
  await page.waitForTimeout(400);
  const id = page.locator('input[name="id"]');
  if ((await id.inputValue()) !== value) {
    const edit = page.locator('.r-machine-name__edit, button:has-text("Edit"), a:has-text("Edit")').first();
    if (await edit.count() && await edit.isVisible()) await edit.click();
    await id.fill(value);
  }
}

journey('display modes', async (j) => {
  const { page } = j;
  await j.open('/admin/structure/display-modes');
  await j.step('display modes page', /View modes/.test(await j.text()) && /Form modes/.test(await j.text()));

  // A view mode for content.
  await j.open('/admin/structure/display-modes/view');
  await j.step('view mode list', (await j.text()).includes('Teaser'));
  await j.open('/admin/structure/display-modes/view/add');
  await j.step('view mode entity type choice', await page.locator('main a[href$="/view/add/node"]').count() === 1);
  await page.locator('main a[href$="/view/add/node"]').click();
  await page.waitForLoadState('networkidle');
  await j.step('view mode add form', j.path() === '/admin/structure/display-modes/view/add/node'
    && await page.locator('input[name="bundles_by_entity[article]"]').count() === 1, j.path());
  await page.fill('input[name="label"]', 'Journey card');
  await machineName(page, 'journey_card');
  await j.fill({ description: 'A card in the journey.', 'bundles_by_entity[article]': true });
  await j.submit('Save');
  let m = await j.message();
  let conf = j.config('core.entity_view_mode.node.journey_card');
  const display = j.config('core.entity_view_display.node.article.journey_card');
  await j.step('view mode saved', /Saved the Journey card view mode/.test(m) && conf && conf.targetEntityType === 'node'
    && conf.description === 'A card in the journey.' && display && display.status === true
    && j.path() === '/admin/structure/display-modes/view', `${j.path()} ${m}`);
  await j.step('listed', (await j.text()).includes('Journey card'), '', { audit: false });

  // The status message links to the new display's Manage display page.
  const link = page.locator('a[href$="/admin/structure/types/manage/article/display/journey_card"]').first();
  await j.step('configure link', await link.count() === 1, '', { audit: false });
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), link.click()]);
  await j.step('manage display of the new mode', /Manage display/.test(await page.title())
    && await page.locator('select[name="fields[body][region]"], select[name="fields[body][type]"]').count() > 0, await page.title());

  // Edit and delete.
  await j.open('/admin/structure/display-modes/view/manage/node.journey_card');
  await j.step('view mode edit form', (await page.inputValue('input[name="label"]')) === 'Journey card');
  await j.fill({ label: 'Journey tile' });
  await j.submit('Save');
  m = await j.message();
  conf = j.config('core.entity_view_mode.node.journey_card');
  await j.step('view mode renamed', /Saved the Journey tile view mode/.test(m) && conf.label === 'Journey tile', m);
  await j.open('/admin/structure/display-modes/view/manage/node.journey_card/delete');
  await j.step('view mode delete form', /Journey tile/.test(await j.text()));
  await j.submit('Delete');
  m = await j.message();
  await j.step('view mode deleted', j.config('core.entity_view_mode.node.journey_card') === null
    && j.config('core.entity_view_display.node.article.journey_card') === null && /deleted/.test(m), m);

  // A form mode for users.
  await j.open('/admin/structure/display-modes/form/add/user');
  await j.step('form mode add form', await page.locator('input[name="label"]').count() === 1);
  await page.fill('input[name="label"]', 'Journey profile');
  await machineName(page, 'journey_profile');
  await j.submit('Save');
  m = await j.message();
  conf = j.config('core.entity_form_mode.user.journey_profile');
  await j.step('form mode saved', /Saved the Journey profile form mode/.test(m) && conf && conf.targetEntityType === 'user'
    && j.path() === '/admin/structure/display-modes/form' && (await j.text()).includes('Journey profile'), `${j.path()} ${m}`);
  await j.open('/admin/structure/display-modes/form/manage/user.journey_profile/delete');
  await j.submit('Delete');
  m = await j.message();
  await j.step('form mode deleted', j.config('core.entity_form_mode.user.journey_profile') === null && /deleted/.test(m), m);
});
