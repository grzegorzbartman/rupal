// The Field UI forms of user, block_content and taxonomy_term bundles on
// Rupal's own themes, in a browser with
// JavaScript: add a field, edit its settings (the storage subform's AJAX
// rebuild), the form and view displays with the plugin settings subform
// (the multistep cog, Update, Save), a view mode enabled and disabled from
// the Manage display overview, and the delete form; on the content type
// `article` a list field with "Add another
// item", a taxonomy reference with its handler settings, the datelist
// widget and the reference label formatter settings. Per page: HTTP status,
// axe-core violations (WCAG 2.x A/AA) inside <main>, JS errors and requests
// below /core/. Scratch sites of scripts/rupal-ui/site.sh only.
//
//   AXE_CORE=<axe.min.js> node ui-check.js --url http://127.0.0.1:<port> [--out <dir>]
//
// Prints one line per step and a total; exits 1 when a step fails.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const out = arg('out', '');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

const TYPES = [
  { type: 'user', base: '/admin/config/people/accounts', prefix: 'user.user' },
  { type: 'block_content', base: '/admin/structure/block-content/manage/basic', prefix: 'block_content.basic' },
  { type: 'taxonomy_term', base: '/admin/structure/taxonomy/manage/tags/overview', prefix: 'taxonomy_term.tags' },
];

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage();
  const errors = [];
  const core = new Set();
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('request', (r) => { if (new URL(r.url()).pathname.startsWith('/core/')) core.add(new URL(r.url()).pathname); });
  const results = [];
  let failed = 0;
  let n = 0;

  async function axe() {
    await page.addScriptTag({ content: AXE });
    return page.evaluate(async () => {
      // eslint-disable-next-line no-undef
      const r = await axe.run({ include: [['main']] }, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => `${v.id}:${v.nodes.length}`);
    });
  }
  async function check(name, status, expect) {
    const violations = await axe();
    let ok = status === 200 && violations.length === 0 && errors.length === 0 && core.size === 0;
    let note = '';
    if (expect) {
      const found = await expect();
      if (!found) { ok = false; note = 'expectation failed'; }
    }
    n += 1;
    if (out) await page.screenshot({ path: path.join(out, `${String(n).padStart(2, '0')}-${name}.png`), fullPage: true });
    const line = `${ok ? 'ok  ' : 'FAIL'} ${name} status=${status} axe=${violations.join(',') || 0} js=${errors.length} core=${core.size} ${note}`;
    console.log(line);
    if (errors.length) console.log(`     js: ${errors.join(' | ').slice(0, 300)}`);
    results.push({ name, ok, status, axe: violations, js: [...errors], core: [...core], note });
    if (!ok) failed += 1;
    errors.length = 0;
    core.clear();
  }
  async function visit(name, url, expect) {
    const resp = await page.goto(base + url, { waitUntil: 'networkidle' });
    await check(name, resp.status(), expect);
  }
  const text = (sel) => page.evaluate((s) => (document.querySelector(s) || {}).textContent || '', sel);

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);

    for (const t of TYPES) {
      const field = 'field_ui_text';
      const id = `${t.prefix}.${field}`;
      await visit(`${t.type}-fields`, `${t.base}/fields`);
      // Add a field: the type of the "Plain text" category, label, machine name.
      await visit(`${t.type}-add-field`, `${t.base}/fields/add-field/plain_text/true`);
      await page.fill('input[name="label"]', 'UI Text');
      await page.evaluate(() => {
        const m = document.querySelector('input[name="field_name"]');
        m.value = 'ui_text';
        m.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await page.check('input[name="field_options_wrapper"][value="string"]');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Continue"]')]);
      await check(`${t.type}-field-settings-new`, 200, async () => /add-field\//.test(page.url()));
      // The storage subform's AJAX rebuild (cardinality: unlimited).
      await page.selectOption('select[name="field_storage[subform][cardinality]"]', '-1');
      await page.waitForLoadState('networkidle');
      await page.waitForTimeout(300);
      await check(`${t.type}-field-storage-ajax`, 200, async () => (await page.$eval('select[name="field_storage[subform][cardinality]"]', (s) => s.value)) === '-1');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]')]);
      await check(`${t.type}-field-saved`, 200, async () => /Saved UI Text configuration/.test(await text('body')));
      await visit(`${t.type}-field-edit`, `${t.base}/fields/${id}`);
      // Manage form display: the plugin settings subform.
      await visit(`${t.type}-form-display`, `${t.base}/form-display`);
      await page.click(`input[name="${field}_settings_edit"]`);
      await page.waitForSelector(`input[name="fields[${field}][settings_edit_form][settings][size]"]`);
      await page.waitForLoadState('networkidle');
      await check(`${t.type}-widget-settings`, 200);
      await page.fill(`input[name="fields[${field}][settings_edit_form][settings][size]"]`, '33');
      await page.click(`input[name="${field}_plugin_settings_update"]`);
      await page.waitForFunction(() => /Textfield size: 33/.test(document.body.textContent));
      await page.waitForLoadState('networkidle');
      await check(`${t.type}-widget-updated`, 200);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]#edit-submit')]);
      await check(`${t.type}-form-display-saved`, 200, async () => /Your settings have been saved/.test(await text('body')) && /Textfield size: 33/.test(await text('body')));
      // Manage display: the formatter settings.
      await visit(`${t.type}-view-display`, `${t.base}/display/default`);
      await page.click(`input[name="${field}_settings_edit"]`);
      await page.waitForSelector(`input[name="fields[${field}][settings_edit_form][settings][link_to_entity]"]`);
      await page.waitForLoadState('networkidle');
      await check(`${t.type}-formatter-settings`, 200);
      await page.check(`input[name="fields[${field}][settings_edit_form][settings][link_to_entity]"]`);
      await page.click(`input[name="${field}_plugin_settings_update"]`);
      await page.waitForFunction(() => /Link to view the/.test(document.body.textContent));
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]#edit-submit')]);
      await check(`${t.type}-view-display-saved`, 200, async () => /Your settings have been saved/.test(await text('body')));
      // A view mode enabled and disabled from the overview.
      await visit(`${t.type}-display-overview`, `${t.base}/display`);
      const enable = await page.$('a[href*="/display/full/enable"]');
      if (enable) {
        await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), enable.click()]);
        await check(`${t.type}-mode-enabled`, 200, async () => /view mode has been enabled/.test(await text('body')));
        await visit(`${t.type}-mode-display`, `${t.base}/display/full`);
        await page.goto(`${base}${t.base}/display`, { waitUntil: 'networkidle' });
        // The disable link is in the operations dropbutton: followed by URL.
        const href = await page.$eval('a[href*="/display/full/disable"]', (a) => a.getAttribute('href'));
        await page.goto(new URL(href, base).href, { waitUntil: 'networkidle' });
        await check(`${t.type}-mode-disabled`, 200, async () => /view mode has been disabled/.test(await text('body')));
      }
      // Delete the field.
      await visit(`${t.type}-field-delete`, `${t.base}/fields/${id}/delete`);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Delete"]')]);
      await check(`${t.type}-field-deleted`, 200, async () => /has been deleted from the/.test(await text('body')));
    }
    // field types with settings on the
    // content type `article` (allowed values, reference handler, the
    // settings of other widgets and formatters).
    const nb = '/admin/structure/types/manage/article';
    async function addField(group, label, machine, type) {
      await visit(`add-${machine}`, `${nb}/fields/add-field/${group}/true`);
      await page.fill('input[name="label"]', label);
      await page.evaluate((m) => {
        const el = document.querySelector('input[name="field_name"]');
        el.value = m;
        el.dispatchEvent(new Event('input', { bubbles: true }));
      }, machine);
      await page.check(`input[name="field_options_wrapper"][value="${type}"]`);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Continue"]')]);
      await check(`${machine}-settings-new`, 200, async () => /add-field\//.test(page.url()));
    }
    async function setValue(selector, value) {
      await page.evaluate(([sel, v]) => {
        const el = document.querySelector(sel);
        el.value = v;
        el.dispatchEvent(new Event('input', { bubbles: true }));
      }, [selector, value]);
    }
    async function save(name, re) {
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]')]);
      await check(name, 200, async () => re.test(await text('body')));
    }
    const row = (d, k) => `input[name="field_storage[subform][settings][allowed_values][table][${d}][item][${k}]"]`;
    // A list with two allowed values ("Add another item" over AJAX).
    await addField('selection_list', 'UI List', 'ui_list', 'list_string');
    await page.fill(row(0, 'label'), 'Alpha');
    await setValue(row(0, 'key'), 'a');
    await page.click('input[name="add_more_allowed_values"]');
    await page.waitForSelector(row(1, 'label'));
    await page.waitForLoadState('networkidle');
    await check('ui_list-add-more', 200);
    await page.fill(row(1, 'label'), 'Beta');
    await setValue(row(1, 'key'), 'b');
    await save('ui_list-saved', /Saved UI List configuration/);
    // A reference to the vocabulary `tags` with auto-create.
    await addField('reference', 'UI Tags', 'ui_tags', 'field_ui:entity_reference:taxonomy_term');
    await page.check('input[name="settings[handler_settings][target_bundles][tags]"]');
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    await page.check('input[name="settings[handler_settings][auto_create]"]');
    await check('ui_tags-handler', 200);
    await save('ui_tags-saved', /Saved UI Tags configuration/);
    await visit('ui_tags-edit', `${nb}/fields/node.article.field_ui_tags`, async () => (await page.$eval('input[name="settings[handler_settings][target_bundles][tags]"]', (c) => c.checked)));
    // A date: the select list widget and its settings.
    await addField('date_time', 'UI Date', 'ui_date', 'datetime');
    await save('ui_date-saved', /Saved UI Date configuration/);
    await visit('ui_date-form-display', `${nb}/form-display`);
    await page.selectOption('select[name="fields[field_ui_date][type]"]', 'datetime_datelist');
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]#edit-submit')]);
    await check('ui_date-widget-type', 200, async () => /Date part order: YMD/.test(await text('body')));
    await page.click('input[name="field_ui_date_settings_edit"]');
    await page.waitForSelector('select[name="fields[field_ui_date][settings_edit_form][settings][date_order]"]');
    await page.waitForLoadState('networkidle');
    await check('ui_date-widget-settings', 200);
    await page.selectOption('select[name="fields[field_ui_date][settings_edit_form][settings][date_order]"]', 'DMY');
    await page.click('input[name="field_ui_date_plugin_settings_update"]');
    await page.waitForFunction(() => /Date part order: DMY/.test(document.body.textContent));
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]#edit-submit')]);
    await check('ui_date-widget-saved', 200, async () => /Date part order: DMY/.test(await text('body')));
    // The reference label formatter: no link.
    await visit('ui-view-display', `${nb}/display/default`);
    await page.click('input[name="field_ui_tags_settings_edit"]');
    await page.waitForSelector('input[name="fields[field_ui_tags][settings_edit_form][settings][link]"]');
    await page.waitForLoadState('networkidle');
    await check('ui_tags-formatter-settings', 200);
    await page.uncheck('input[name="fields[field_ui_tags][settings_edit_form][settings][link]"]');
    await page.click('input[name="field_ui_tags_plugin_settings_update"]');
    await page.waitForFunction(() => /No link/.test(document.body.textContent));
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Save"]#edit-submit')]);
    await check('ui-view-display-saved', 200, async () => /No link/.test(await text('body')));
    for (const f of ['ui_list', 'ui_tags', 'ui_date']) {
      await visit(`${f}-delete`, `${nb}/fields/node.article.field_${f}/delete`);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"][value="Delete"]')]);
      await check(`${f}-deleted`, 200, async () => /has been deleted from the/.test(await text('body')));
    }
    // The custom display settings of user's default form mode.
    await visit('user-form-display-modes', '/admin/config/people/accounts/form-display', async () => /Custom display settings/.test(await text('main')));
  } catch (e) {
    console.log(`FAIL exception ${e.message}`);
    failed += 1;
  } finally {
    await browser.close();
  }
  console.log(`steps: ${results.length - failed}/${results.length} ok`);
  if (out) fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(results, null, 1));
  process.exit(failed ? 1 : 0);
})();
