// List fields end to end on Rupal's themes:
// on the content type `article`, a "List (text)" field (cardinality 1) and a
// "List (integer)" field (unlimited) are added through Manage fields with
// several allowed values ("Add another item", the row weights reordered, one
// row removed); content is created with the select list widget and with the
// check boxes/radio buttons widget; the node page shows the label
// (`list_default`) and the key (`list_key`); the `node__field_*` rows hold the
// keys; the edit form preselects the saved options; removing an allowed value
// that is in use fails with PHP's message. Per page: HTTP status, axe-core
// (WCAG 2.x A/AA inside <main>), JS errors, `/core/` requests. A site of
// scripts/rupal-ui/site.sh only (it reads the database with `rupal sql:query`).
//
//   AXE_CORE=<axe.min.js> node list-check.js --url http://127.0.0.1:<port> \
//     --rupal <rupal binary> --site <site dir> [--out <dir>]
//
// Prints one line per check and a total; exits 1 when one fails.
'use strict';
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const bin = arg('rupal');
const site = arg('site');
const out = arg('out', '');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');
const nb = '/admin/structure/types/manage/article';

function sql(query) {
  return execFileSync(bin, ['--settings', path.join(site, 'settings.toml'), 'sql:query', query], { cwd: site })
    .toString().trim().split('\n').filter((l) => l !== '');
}

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage();
  const errors = [];
  const core = new Set();
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('request', (r) => { if (new URL(r.url()).pathname.startsWith('/core/')) core.add(new URL(r.url()).pathname); });
  const results = [];
  let n = 0;

  async function axe() {
    await page.addScriptTag({ content: AXE });
    return page.evaluate(async () => {
      // eslint-disable-next-line no-undef
      const r = await axe.run({ include: [['main']] }, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => `${v.id}:${v.nodes.length}`);
    });
  }
  async function check(step, name, ok, detail) {
    const violations = await axe();
    const pass = ok && violations.length === 0 && errors.length === 0 && core.size === 0;
    n += 1;
    if (out) await page.screenshot({ path: path.join(out, `${String(n).padStart(2, '0')}-${name}.png`), fullPage: true });
    console.log(`${pass ? 'PASS' : 'FAIL'} [${step}] ${name} axe=${violations.join(',') || 0} js=${errors.length} core=${core.size} ${detail || ''}`);
    if (errors.length) console.log(`     js: ${errors.join(' | ').slice(0, 300)}`);
    results.push({ step, name, pass, detail, axe: violations, js: [...errors] });
    errors.length = 0;
    core.clear();
  }
  const body = () => page.evaluate(() => document.body.textContent.replace(/\s+/g, ' '));
  const main = () => page.evaluate(() => (document.querySelector('main') || document.body).innerText.replace(/\s+/g, ' '));
  const go = async (url) => (await page.goto(base + url, { waitUntil: 'networkidle' })).status();
  async function click(selector) {
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click(selector)]);
  }
  async function setValue(selector, value) {
    await page.evaluate(([sel, v]) => {
      const el = document.querySelector(sel);
      el.value = v;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    }, [selector, value]);
  }
  const row = (d, k) => `[name="field_storage[subform][settings][allowed_values][table][${d}][item][${k}]"]`;
  const weight = (d) => `[name="field_storage[subform][settings][allowed_values][table][${d}][weight]"]`;

  /** Adds a list field with the values (key, label, weight), removing row `remove`. */
  async function addList(machine, label, type, values, remove, cardinality) {
    await go(`${nb}/fields/add-field/selection_list/true`);
    await page.fill('input[name="label"]', label);
    await setValue('input[name="field_name"]', machine);
    await page.check(`input[name="field_options_wrapper"][value="${type}"]`);
    await click('input[type="submit"][value="Continue"]');
    for (let d = 0; d < values.length; d += 1) {
      if (d > 0) {
        await page.click('input[name="add_more_allowed_values"]');
        await page.waitForSelector(row(d, 'label'));
        await page.waitForLoadState('networkidle');
      }
      await page.fill(row(d, 'label'), values[d][1]);
      await setValue(row(d, 'key'), values[d][0]);
    }
    await check(2, `${machine}-rows`, (await page.$$(`[name$="[item][label]"]`)).length === values.length, `${values.length} rows after "Add another item"`);
    // Remove one row (its values stay out of the list).
    await page.click(`input[name="remove_row_button__${remove}"]`);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    const kept = values.filter((_, i) => i !== remove);
    const labels = await page.$$eval('[name$="[item][label]"]', (els) => els.map((e) => e.value));
    await check(2, `${machine}-removed`, JSON.stringify(labels.filter((l) => l)) === JSON.stringify(kept.map((v) => v[1])), `rows ${JSON.stringify(labels)}`);
    // Reorder: the row weights (tabledrag's "Show row weights" fields).
    for (let d = 0; d < kept.length; d += 1) {
      await setValue(weight(d), String(kept[d][2]));
    }
    if (cardinality) {
      await page.selectOption('select[name="field_storage[subform][cardinality]"]', cardinality);
      await page.waitForLoadState('networkidle');
      await page.waitForTimeout(300);
    }
    await click('input[type="submit"][value="Save"]');
    await check(2, `${machine}-saved`, /Saved .* configuration/.test(await body()));
    return kept.slice().sort((a, b) => a[2] - b[2]);
  }

  /** The stored allowed values of a storage as [[value, label], ...]. */
  function stored(machine) {
    const raw = execFileSync(bin, ['--settings', path.join(site, 'settings.toml'), 'config:get', `field.storage.node.field_${machine}`], { cwd: site }).toString();
    const data = JSON.parse(raw.slice(raw.indexOf('{')));
    return data.settings.allowed_values.map((v) => [String(v.value), v.label]);
  }

  async function widget(machine, plugin) {
    await go(`${nb}/form-display`);
    await page.selectOption(`select[name="fields[field_${machine}][type]"]`, plugin);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    await click('input[type="submit"][value="Save"]#edit-submit');
  }
  async function formatter(machine, plugin) {
    await go(`${nb}/display/default`);
    await page.selectOption(`select[name="fields[field_${machine}][type]"]`, plugin);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    await click('input[type="submit"][value="Save"]#edit-submit');
  }

  /** Creates a node choosing `choose(page)`; returns its ID. */
  async function node(title, choose) {
    await go('/node/add/article');
    await page.fill('input[name="title[0][value]"]', title);
    // Other required selects of the content type (Rupal's `article` has a
    // required "Category"): their first option.
    await page.evaluate(() => {
      for (const sel of document.querySelectorAll('select[required]')) {
        if (!sel.name.startsWith('field_lc_') && (sel.value === '' || sel.value === '_none')) {
          const opt = [...sel.options].find((o) => o.value !== '' && o.value !== '_none');
          if (opt) sel.value = opt.value;
        }
      }
    });
    await choose();
    await click('input[type="submit"][value="Save"]#edit-submit');
    const m = page.url().match(/\/node\/(\d+)/);
    return m ? m[1] : '';
  }

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await click('input[type="submit"]#edit-submit');

    // 1-2. The two fields.
    const text = await addList('lc_text', 'LC Text', 'list_string',
      [['red', 'Red', 2], ['green', 'Green', 0], ['blue', 'Blue', 3], ['gray', 'Gray', 1]], 2, null);
    const ints = await addList('lc_int', 'LC Int', 'list_integer',
      [['10', 'Ten', 1], ['20', 'Twenty', 0], ['30', 'Thirty', 2], ['40', 'Forty', 3]], 3, '-1');
    // 3. What is stored (compared with PHP by the journey steps x-l3*).
    const s1 = stored('lc_text');
    await check(3, 'lc_text-stored', JSON.stringify(s1) === JSON.stringify(text.map((v) => [v[0], v[1]])), JSON.stringify(s1));
    const s2 = stored('lc_int');
    await check(3, 'lc_int-stored', JSON.stringify(s2) === JSON.stringify(ints.map((v) => [v[0], v[1]])), JSON.stringify(s2));

    // 4-6. Widgets x cardinality: options_select, then options_buttons.
    for (const plugin of ['options_select', 'options_buttons']) {
      await widget('lc_text', plugin);
      await widget('lc_int', plugin);
      await go('/node/add/article');
      const textOptions = plugin === 'options_select'
        ? await page.$$eval('select[name="field_lc_text"] option', (o) => o.map((x) => x.value).filter((v) => v !== '_none'))
        : await page.$$eval('input[name="field_lc_text"]', (o) => o.map((x) => x.value).filter((v) => v !== '_none'));
      const intOptions = plugin === 'options_select'
        ? await page.$$eval('select[name="field_lc_int[]"] option', (o) => o.map((x) => x.value).filter((v) => v !== '_none'))
        : await page.$$eval('input[name^="field_lc_int["]', (o) => o.map((x) => x.value));
      await check(4, `${plugin}-options`,
        JSON.stringify(textOptions) === JSON.stringify(text.map((v) => v[0]))
        && JSON.stringify(intOptions) === JSON.stringify(ints.map((v) => v[0])),
        `text ${JSON.stringify(textOptions)} int ${JSON.stringify(intOptions)}`);
      const nid = await node(`LC ${plugin}`, async () => {
        if (plugin === 'options_select') {
          await page.selectOption('select[name="field_lc_text"]', 'gray');
          await page.selectOption('select[name="field_lc_int[]"]', ['10', '30']);
        } else {
          await page.check('input[name="field_lc_text"][value="gray"]');
          await page.check('input[name="field_lc_int[10]"]');
          await page.check('input[name="field_lc_int[30]"]');
        }
      });
      const page1 = await main();
      await check(5, `${plugin}-node-label`, nid !== '' && /LC Text Gray LC Int Ten Thirty/.test(page1), `node ${nid}`);
      const rows = sql(`SELECT field_lc_text_value FROM node__field_lc_text WHERE entity_id = ${nid}`)
        .concat(sql(`SELECT field_lc_int_value FROM node__field_lc_int WHERE entity_id = ${nid} ORDER BY delta`));
      await check(5, `${plugin}-db-keys`, JSON.stringify(rows) === JSON.stringify(['gray', '10', '30']), JSON.stringify(rows));
      await formatter('lc_text', 'list_key');
      await formatter('lc_int', 'list_key');
      await go(`/node/${nid}`);
      const page2 = await main();
      await check(5, `${plugin}-node-key`, /LC Text gray LC Int 10 30/.test(page2));
      await formatter('lc_text', 'list_default');
      await formatter('lc_int', 'list_default');
      await go(`/node/${nid}/edit`);
      const pre = plugin === 'options_select'
        ? [await page.$eval('select[name="field_lc_text"]', (s) => s.value),
          await page.$eval('select[name="field_lc_int[]"]', (s) => [...s.selectedOptions].map((o) => o.value).join(','))]
        : [await page.$eval('input[name="field_lc_text"]:checked', (s) => s.value),
          await page.$$eval('input[name^="field_lc_int["]:checked', (s) => s.map((o) => o.value).join(','))];
      await check(6, `${plugin}-edit-preselected`, JSON.stringify(pre) === JSON.stringify(['gray', '10,30']), JSON.stringify(pre));
    }

    // 7. A value in use ("gray") cannot be removed: its key and Remove are
    // disabled with PHP's "Cannot be removed: option in use."; an empty
    // label keeps the key (PHP takes the disabled key's default, the label
    // becomes "gray"); a request that presses the disabled Remove anyway is
    // refused on save with PHP's message and the storage stays.
    await go(`${nb}/fields/node.article.field_lc_text`);
    const grayRow = text.findIndex((v) => v[0] === 'gray');
    const disabled = await page.$eval(`input[name="remove_row_button__${grayRow}"]`, (b) => b.disabled);
    const keyDisabled = await page.$eval(row(grayRow, 'key'), (k) => k.disabled);
    await check(7, 'in-use-disabled', disabled && keyDisabled && /Cannot be removed: option in use\./.test(await main()),
      `remove disabled=${disabled} key disabled=${keyDisabled}`);
    await page.fill(row(grayRow, 'label'), '');
    await click('input[type="submit"][value="Save settings"]');
    const cleared = stored('lc_text');
    await check(7, 'in-use-label-cleared', JSON.stringify(cleared) === JSON.stringify(s1.map((v) => (v[0] === 'gray' ? ['gray', 'gray'] : v))),
      JSON.stringify(cleared));
    await go(`${nb}/fields/node.article.field_lc_text`);
    await page.evaluate((d) => document.querySelector(`input[name="remove_row_button__${d}"]`).removeAttribute('disabled'), grayRow);
    await page.click(`input[name="remove_row_button__${grayRow}"]`);
    await page.waitForLoadState('networkidle');
    await page.waitForTimeout(300);
    await click('input[type="submit"][value="Save settings"]');
    const msg = await body();
    const after = stored('lc_text');
    await check(7, 'in-use-removal-refused',
      /An error occurred while saving the field: A list field 'field_lc_text' with existing data cannot have its keys changed\./.test(msg)
      && JSON.stringify(after) === JSON.stringify(cleared), `stored ${JSON.stringify(after)}`);
  } catch (e) {
    console.log(`FAIL exception ${e.message}`);
    results.push({ step: 0, name: 'exception', pass: false });
  } finally {
    await browser.close();
  }
  const failed = results.filter((r) => !r.pass).length;
  console.log(`checks: ${results.length - failed}/${results.length} pass`);
  if (out) fs.writeFileSync(path.join(out, 'list-results.json'), JSON.stringify(results, null, 1));
  process.exit(failed ? 1 : 0);
})();
