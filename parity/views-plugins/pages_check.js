// The browser check of the page check
// (Rupal's own pages are proven by Rupal's tests): each page of
// the views `rupal_v11` and `rupal_v11_users` on Rupal's themes answers 200,
// shows its rows, runs without JavaScript errors and has no axe violation of
// WCAG 2.x A/AA; with `--login <user>:<password>` the pages are checked
// logged in too (the dropbutton with more than one link). Screenshots go to
// `--out <dir>` when given.
//
//   AXE_CORE=<axe.min.js> node pages_check.js --url http://127.0.0.1:<port> [--login admin:admin] [--out dir]
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const base = opt('--url');
const login = opt('--login');
const out = opt('--out');
if (!base) throw new Error('--url is required');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

// [path, selector of the rows, the least number of rows]
const PAGES = [
  ['/v11/fields', '.r-view__row', 14],
  ['/v11/grid', '.r-grid-table__cell', 14],
  ['/v11/archive', '.r-view-summary__item', 10],
  ['/v11/types', '.r-view-summary__item', 2],
  ['/v11/archive/202601', '.r-view__row', 5],
  ['/v11/types/page', '.r-view__row', 4],
  // The users' `compact` mode prints nothing (no picture): count the rows.
  ['/v11/users', '.r-view__row >> visible=false', 3],
];

// The Views UI forms of revision 11 (administrators only; the view
// `vp_journey11` of journey11.sh): an exposed date filter, an exposed numeric
// filter, a date argument with a summary, a string argument.
const N = '/admin/structure/views/nojs/handler/vp_journey11/page_1';
const ADMIN_PAGES = [
  [`${N}/filter/created`, 'input[name="options[expose][min_label]"]', 1],
  [`${N}/filter/nid`, 'input[name="options[expose][placeholder]"]', 1],
  [`${N}/argument/created_year_month`, 'input[name="options[default_action]"]', 4],
  [`${N}/argument/title`, 'input[name="options[default_action]"]', 4],
];

async function check(page, label, pages = PAGES) {
  let failures = 0;
  for (const [p, selector, least] of pages) {
    const errors = [];
    page.removeAllListeners('pageerror');
    page.on('pageerror', (e) => errors.push(e.message));
    const response = await page.goto(base + p, { waitUntil: 'networkidle' });
    const status = response.status();
    // Visible rows only (a #states bug once hid a whole form).
    const rows = await page
      .locator(selector.includes('visible=') ? selector : `${selector} >> visible=true`)
      .count();
    await page.addScriptTag({ content: AXE });
    // The Views UI forms: the main region only (the admin sidebar of a site
    // with `announcements_feed` has a target-size violation on every admin
    // page, which is not the forms').
    const scope = label === 'admin-ui' ? 'main' : 'document';
    const violations = await page.evaluate(async (scope) => {
      const r = await axe.run(scope === 'main' ? { include: [['main']] } : document, {
        runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
      });
      return r.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(' | ')}`);
    }, scope);
    const ok = status === 200 && rows >= least && violations.length === 0 && errors.length === 0;
    if (!ok) failures++;
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${label} ${p}: ${status}, ${rows} rows (>= ${least}), axe ${violations.length}, JS errors ${errors.length}`);
    for (const v of violations) console.log(`     axe ${v}`);
    for (const e of errors) console.log(`     js ${e}`);
    if (out) {
      fs.mkdirSync(out, { recursive: true });
      await page.screenshot({ path: path.join(out, `${label}${p.replace(/\//g, '_')}.png`), fullPage: true });
    }
  }
  return failures;
}

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  let failures = 0;
  let total = 0;
  try {
    const page = await (await browser.newContext()).newPage();
    failures += await check(page, 'anonymous');
    total += PAGES.length;
    if (login) {
      const [name, pass] = login.split(':');
      await page.goto(base + '/user/login');
      await page.fill('input[name="name"]', name);
      await page.fill('input[name="pass"]', pass);
      await Promise.all([page.waitForNavigation(), page.click('#edit-submit, input[type="submit"]')]);
      try {
        failures += await check(page, 'admin');
        total += PAGES.length;
        failures += await check(page, 'admin-ui', ADMIN_PAGES);
        total += ADMIN_PAGES.length;
        // The dropbutton of the fields page has the view and edit links.
        await page.goto(base + '/v11/fields');
        const links = await page.locator('.r-view__field--dropbutton a').count();
        const ok = links >= 28;
        total++;
        if (!ok) failures++;
        console.log(`${ok ? 'ok  ' : 'FAIL'} admin dropbutton links: ${links} (>= 28)`);
      } finally {
        await page.goto(base + '/user/logout/confirm');
        await page.click('#edit-submit, input[type="submit"]').catch(() => {});
      }
    }
  } finally {
    await browser.close();
  }
  console.log(`${total - failures}/${total} checks passed`);
  process.exit(failures ? 1 : 0);
})();
