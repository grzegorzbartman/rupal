// The browser check on Rupal's admin
// theme (Rupal's own pages): after journey13.sh, logged in as
// administrator on the copy of the scratch site,
//   - the no-JS forms of revision 13 of the view `vp_journey13` show their
//     elements (visible): view analysis, name and description, reorder
//     displays, rearrange filters with the filter groups, the extra settings
//     and the aggregation settings of a handler, the exposed sort, the grouped
//     filter, the relationships, the multiple value settings of Tags;
//   - "Create new filter group" adds a group table (the form cache), "Cancel"
//     drops it again;
//   - the tag autocomplete of the details form answers JSON;
//   - the view's page shows the exposed sort selects and the grouped filter;
// each page without JavaScript errors and without axe violations (WCAG 2.x
// A/AA) in `<main>`. The tempstore row the checks write is cancelled at the
// end. Screenshots go to `--out <dir>` when given.
//
//   AXE_CORE=<axe.min.js> node pages_check13.js --url http://127.0.0.1:<port> --login admin:admin \
//     [--out dir]
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const base = opt('--url');
const login = opt('--login') || 'admin:admin';
const out = opt('--out');
if (!base) throw new Error('--url is required');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

const V = 'vp_journey13';
const J = '/admin/structure/views/nojs';
// [label, path, selector (visible), the least number, details to open]
const FORMS = [
  ['analyze', `${J}/analyze/${V}/page_1`, 'main .warning.messages, main .ok.messages', 1],
  ['edit details', `${J}/edit-details/${V}/page_1`, 'input[name="tag"]', 1],
  // tabledrag.js hides the weight selects behind the drag handles.
  ['reorder displays', `${J}/reorder-displays/${V}/page_1`, 'main tr.draggable', 2],
  ['rearrange filters', `${J}/rearrange-filter/${V}/page_1`, 'select[name^="filters["]', 2],
  ['handler extra', `${J}/handler-extra/${V}/page_1/field/title`, 'input[type="submit"][value="Apply"]', 1],
  ['handler group', `${J}/handler-group/${V}/block_1/field/title`, 'select[name="options[group_type]"]', 1],
  ['exposed sort', `${J}/handler/${V}/page_1/sort/created`, 'input[name="options[expose][field_identifier]"]', 1],
  ['grouped filter', `${J}/handler/${V}/page_1/filter/title`, 'input[name^="options[group_info][group_items]"][name$="[title]"]', 3],
  ['relationship', `${J}/handler/${V}/page_1/relationship/term_node_tid`, 'input[name^="options[vids]"]', 1],
  ['relationship standard', `${J}/handler/${V}/page_1/relationship/uid`, 'input[name="options[required]"]', 1],
  // The settings are in the closed "Multiple field settings" details.
  ['field multiple', `${J}/handler/${V}/page_1/field/field_tags`, 'input[name="options[delta_limit]"], input[name="options[separator]"]', 2, 'Multiple field settings'],
  ['view page', '/vp-journey13', 'select[name="sort_by"], select[name="sort_order"], select[name="th"]', 3],
];

let total = 0;
let failures = 0;

async function axeMain(page) {
  await page.addScriptTag({ content: AXE });
  return page.evaluate(async () => {
    const r = await axe.run({ include: [['main']] }, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
    });
    return r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`);
  });
}

async function report(page, label, ok, detail, errors, violations) {
  total++;
  const good = ok && errors.length === 0 && violations.length === 0;
  if (!good) failures++;
  console.log(`${good ? 'ok  ' : 'FAIL'} ${label}: ${detail}, axe ${violations.length}, JS errors ${errors.length}`);
  for (const v of violations) console.log(`     axe ${v}`);
  for (const e of errors) console.log(`     js ${e}`);
  if (out) {
    fs.mkdirSync(out, { recursive: true });
    await page.screenshot({ path: path.join(out, `${label.replace(/[^a-z0-9]+/gi, '_')}.png`), fullPage: true });
  }
}

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await (await browser.newContext()).newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  const [name, pass] = login.split(':');
  await page.goto(base + '/user/login');
  await page.fill('input[name="name"]', name);
  await page.fill('input[name="pass"]', pass);
  await Promise.all([page.waitForNavigation(), page.click('#edit-submit, input[type="submit"]')]);
  try {
    for (const [label, p, selector, least, details] of FORMS) {
      errors.length = 0;
      const response = await page.goto(base + p, { waitUntil: 'networkidle' });
      if (details) {
        await page.locator(`summary:has-text("${details}")`).first().click();
      }
      const n = await page.locator(`${selector} >> visible=true`).count();
      const violations = await axeMain(page);
      await report(page, label, response.status() === 200 && n >= least, `${response.status()}, ${n} (>= ${least})`, errors, violations);
    }

    // "Create new filter group": the form comes back with one more group.
    errors.length = 0;
    await page.goto(`${base}${J}/rearrange-filter/${V}/page_1`, { waitUntil: 'networkidle' });
    const before = await page.locator('main table.r-rearrange-filters__group').count();
    await Promise.all([page.waitForNavigation(), page.click('input[type="submit"][value="Create new filter group"]')]);
    const after = await page.locator('main table.r-rearrange-filters__group').count();
    const operator = await page.locator('select[name="filter_groups[operator]"] >> visible=true').count();
    let violations = await axeMain(page);
    await report(page, 'new filter group', after === before + 1 && operator === 1, `${before} -> ${after} groups, operator ${operator}`, errors, violations);
    errors.length = 0;
    await Promise.all([page.waitForNavigation(), page.click('input[type="submit"][value="Cancel"]')]);
    await page.goto(`${base}${J}/rearrange-filter/${V}/page_1`, { waitUntil: 'networkidle' });
    const again = await page.locator('main table.r-rearrange-filters__group').count();
    violations = await axeMain(page);
    await report(page, 'cancel drops the group', again === before, `${again} groups (${before})`, errors, violations);

    // The tag autocomplete.
    errors.length = 0;
    const r = await page.goto(`${base}/admin/views/ajax/autocomplete/tag?q=jour`);
    const json = JSON.parse(await r.text());
    await report(page, 'tag autocomplete', Array.isArray(json) && json.some((t) => t.value === 'Journey13'), JSON.stringify(json), errors, []);
  } finally {
    // Cancel the edit the checks started (the tempstore row).
    await page.goto(`${base}/admin/structure/views/view/${V}/edit/page_1`).catch(() => {});
    await page.click('input[type="submit"][value="Cancel"]').catch(() => {});
    await page.goto(base + '/user/logout/confirm');
    await page.click('#edit-submit, input[type="submit"]').catch(() => {});
    await browser.close();
  }
  console.log(`${total - failures}/${total} checks passed`);
  process.exit(failures ? 1 : 0);
})();
