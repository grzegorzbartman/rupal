// Workflows on Rupal's themes (modules/workflows): add a content moderation workflow, add a state, add a
// transition from two states into it, edit the transition, apply the
// workflow to a vocabulary through the entity types form (its dialog), free
// it again on the form's own page,
// delete the state's transition and the state, then delete the workflow.
// Checks the messages and `workflows.workflow.<id>` after each write. On the
// demo site (scripts/rupal-ui/demo-site.sh: content_moderation is on).
// Common checks per page: scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/workflows-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

const ID = 'journey_flow';
const EDIT = `/admin/config/workflow/workflows/manage/${ID}`;

async function machineName(page, field, value) {
  await page.waitForTimeout(400);
  const id = page.locator(`input[name="${field}"]`);
  if ((await id.inputValue()) !== value) {
    const edit = page.locator('.r-machine-name__edit, button:has-text("Edit")').first();
    if (await edit.count() && await edit.isVisible()) await edit.click();
    await id.fill(value);
  }
}

journey('workflows', async (j) => {
  const { page } = j;
  await j.open('/admin/config/workflow/workflows');
  await j.step('workflow list', (await j.text()).includes('Editorial'));

  await j.open('/admin/config/workflow/workflows/add');
  await page.fill('input[name="label"]', 'Journey flow');
  await machineName(page, 'id', ID);
  await j.fill({ workflow_type: 'content_moderation' });
  await j.step('add form', true, '', { audit: true });
  await j.submit('Save');
  let m = await j.message();
  let w = j.config(`workflows.workflow.${ID}`);
  await j.step('workflow created', /Created the Journey flow Workflow/.test(m) && w && w.type === 'content_moderation'
    && j.path() === EDIT, `${j.path()} ${m}`);
  const before = Object.keys(w.type_settings.states || {}).length;

  // A state.
  await j.open(`${EDIT}/add_state`);
  await page.fill('input[name="label"]', 'In review');
  await machineName(page, 'id', 'in_review');
  await j.step('state form', true);
  await j.submit('Save');
  m = await j.message();
  w = j.config(`workflows.workflow.${ID}`);
  const st = w.type_settings.states.in_review;
  await j.step('state added', /Created In review state/.test(m) && st && st.label === 'In review'
    && Object.keys(w.type_settings.states).length === before + 1 && j.path() === EDIT, m);

  // A transition draft, published -> in review.
  await j.open(`${EDIT}/add_transition`);
  await page.fill('input[name="label"]', 'Send to review');
  await machineName(page, 'id', 'send_to_review');
  await j.fill({ 'from[draft]': true, 'from[published]': true });
  await page.check('input[name="to"][value="in_review"]');
  await j.step('transition form', true);
  await j.submit('Save');
  m = await j.message();
  w = j.config(`workflows.workflow.${ID}`);
  let tr = w.type_settings.transitions.send_to_review;
  await j.step('transition added', /Created Send to review transition/.test(m) && tr && tr.to === 'in_review'
    && JSON.stringify([...tr.from].sort()) === '["draft","published"]', `${m} ${JSON.stringify(tr)}`);

  // Edit it: only from draft.
  await j.open(`${EDIT}/transition/send_to_review`);
  await j.step('transition edit form', (await page.inputValue('input[name="label"]')) === 'Send to review');
  await j.fill({ 'from[published]': false, label: 'Ask for review' });
  await j.submit('Save');
  m = await j.message();
  w = j.config(`workflows.workflow.${ID}`);
  tr = w.type_settings.transitions.send_to_review;
  await j.step('transition saved', /Saved Ask for review transition/.test(m) && tr.label === 'Ask for review'
    && JSON.stringify(tr.from) === '["draft"]', JSON.stringify(tr));

  // Apply the workflow to a vocabulary: the "Select" link of "Taxonomy
  // term" opens the entity types form in a dialog. (The demo's content
  // types belong to the Editorial workflow: Drupal lists no free one.)
  await j.open(EDIT);
  await page.locator(`main a[href$="${EDIT}/type/taxonomy_term"]`).click();
  const dialog = page.locator('dialog[open], [role="dialog"]').first();
  await dialog.waitFor({ state: 'visible', timeout: 15000 });
  const boxes = dialog.locator('input[type="checkbox"][name^="bundles["]:not(:disabled)');
  const picked = (await boxes.count()) ? (await boxes.first().getAttribute('name')).replace(/^bundles\[|\]$/g, '') : null;
  await j.step('entity types dialog', picked !== null, picked, { audit: false });
  await boxes.first().check();
  // The button's AJAX callback saves and closes the dialog, like Drupal:
  // the page stays on the edit form.
  await Promise.all([
    page.waitForResponse((r) => r.request().method() === 'POST' && r.url().includes('ajax_form=1'), { timeout: 15000 }),
    dialog.locator('input[type="submit"][value="Save"], button:has-text("Save")').first().click(),
  ]);
  await page.locator('dialog[open], [role="dialog"]').first().waitFor({ state: 'hidden', timeout: 15000 });
  w = j.config(`workflows.workflow.${ID}`);
  const terms = ((w.type_settings.entity_types || {}).taxonomy_term) || [];
  await j.step('workflow applied (dialog)', terms.includes(picked) && j.path() === EDIT,
    `${picked} -> ${JSON.stringify(terms)} at ${j.path()}`);
  await j.open(EDIT);
  const applies = await page.evaluate(() => {
    const row = Array.from(document.querySelectorAll('main tr')).find((r) => /Taxonomy term/.test(r.textContent));
    return row ? row.textContent.replace(/\s+/g, ' ').trim() : '';
  });
  await j.step('edit form lists the vocabulary', applies !== '' && !/\bnone\b/i.test(applies), applies);

  // Delete the transition and the state, then the workflow.
  await j.open(`${EDIT}/transition/send_to_review/delete`);
  await j.submit('Delete');
  w = j.config(`workflows.workflow.${ID}`);
  await j.step('transition deleted', !w.type_settings.transitions.send_to_review, await j.message());
  await j.open(`${EDIT}/state/in_review/delete`);
  await j.submit('Delete');
  m = await j.message();
  w = j.config(`workflows.workflow.${ID}`);
  await j.step('state deleted', /State In review deleted/.test(m) && !w.type_settings.states.in_review, m);
  // Free the vocabulary again on the form's own page (without the dialog).
  await j.open(`${EDIT}/type/taxonomy_term`);
  await page.uncheck(`input[name="bundles[${picked}]"]`);
  await j.step('entity types page', true);
  // Save has the same `#ajax` callback on the page as in the dialog (PHP's
  // form too): it saves without leaving the page.
  await Promise.all([
    page.waitForResponse((r) => r.request().method() === 'POST' && r.url().includes('ajax_form=1'), { timeout: 15000 }),
    page.locator('main input[type="submit"][value="Save"]').first().click(),
  ]);
  await page.waitForLoadState('networkidle');
  w = j.config(`workflows.workflow.${ID}`);
  await j.step('vocabulary freed', !(((w.type_settings.entity_types || {}).taxonomy_term) || []).includes(picked)
    && j.path() === `${EDIT}/type/taxonomy_term`, JSON.stringify(w.type_settings.entity_types));
  await j.open(`${EDIT}/delete`);
  await j.submit('Delete');
  m = await j.message();
  await j.step('workflow deleted', /Workflow Journey flow deleted/.test(m) && j.config(`workflows.workflow.${ID}`) === null
    && j.path() === '/admin/config/workflow/workflows', `${j.path()} ${m}`);
});
