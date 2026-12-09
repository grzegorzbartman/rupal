// The browser check on Rupal's admin
// theme (Rupal's own pages): after journey12.sh, logged in as
// administrator on the copy of the scratch site,
//   - the options forms of the field plugins of revision 11 and of the
//     `taxonomy_index_tid` argument of the view `vp_journey12` show their
//     elements;
//   - the edit page runs its first preview by itself ("Auto preview"), the
//     preview with the contextual filter value 1 shows the 7 rows of term 1,
//     its information table names the title and the path;
//   - the Views UI reports (`/admin/reports/fields/views-fields`,
//     `/admin/reports/views-plugins`) list their rows, the fields report
//     equal to PHP's (`--php-fields <file>`: the output of report_fields.php);
//   - break lock: a change makes a lock, the confirm form breaks it, the
//     form then says there is no lock;
// each page without JavaScript errors and without axe violations (WCAG 2.x
// A/AA) in `<main>`. Screenshots go to `--out <dir>` when given.
//
//   AXE_CORE=<axe.min.js> node pages_check12.js --url http://127.0.0.1:<port> --login admin:admin \
//     [--php-fields <file>] [--out dir]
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

const V = 'vp_journey12';
const N = `/admin/structure/views/nojs/handler/${V}/page_1`;
// [path, selector (visible), the least number]
const FORMS = [
  [`${N}/field/view_node`, 'input[name="options[output_url_as_text]"]', 1],
  [`${N}/field/counter`, 'input[name="options[counter_start]"]', 1],
  [`${N}/field/nothing`, 'textarea[name="options[alter][text]"]', 1],
  [`${N}/field/edit_node`, 'input[name="options[text]"]', 1],
  [`${N}/field/dropbutton`, 'input[name^="options[fields]"]', 2],
  [`${N}/field/operations`, 'input[name="options[destination]"]', 1],
  [`${N}/argument/tid`, 'input[name="options[reduce_duplicates]"]', 1],
  ['/admin/reports/fields/views-fields', 'main table tbody tr', 1],
  ['/admin/reports/views-plugins', 'main table tbody tr', 5],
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
    for (const [p, selector, least] of FORMS) {
      errors.length = 0;
      const response = await page.goto(base + p, { waitUntil: 'networkidle' });
      const n = await page.locator(`${selector} >> visible=true`).count();
      const violations = await axeMain(page);
      await report(page, p, response.status() === 200 && n >= least, `${response.status()}, ${n} (>= ${least})`, errors, violations);
    }

    // The fields report equals PHP's (`--php-fields`: the lines of
    // report_fields.php).
    const phpFields = opt('--php-fields');
    if (phpFields) {
      errors.length = 0;
      await page.goto(base + '/admin/reports/fields/views-fields', { waitUntil: 'networkidle' });
      const lines = await page.$$eval('main table tbody tr', (trs) => trs.map((tr) => {
        const [name, used] = tr.querySelectorAll('td');
        return `${name.textContent.trim()}: ${[...used.querySelectorAll('a')].map((a) => a.textContent.trim()).join(', ')}`;
      }));
      const want = fs.readFileSync(phpFields, 'utf8').trim().split('\n');
      const same = JSON.stringify(lines) === JSON.stringify(want);
      await report(page, 'fields report = PHP', same, `${lines.length} rows, PHP ${want.length}${same ? '' : ` (${JSON.stringify(lines)})`}`, errors, []);
    }

    // The preview: the first one by itself, then with the argument 1.
    errors.length = 0;
    await page.goto(`${base}/admin/structure/views/view/${V}/edit/page_1`, { waitUntil: 'networkidle' });
    await page.waitForSelector('#views-live-preview', { timeout: 15000 }).catch(() => {});
    const summary = await page.locator('#views-live-preview a >> visible=true').count();
    const info = (await page.locator('#views-live-preview .views-query-info').textContent().catch(() => '')) || '';
    let violations = await axeMain(page);
    await report(page, 'auto preview', summary >= 1 && info.includes('/vp-journey12'), `${summary} summary links, info "${info.replace(/\s+/g, ' ').trim()}"`, errors, violations);

    errors.length = 0;
    await page.fill('#preview-args', '1');
    await Promise.all([
      page.waitForResponse((r) => r.url().includes(`/preview/page_1`)),
      page.click('#preview-submit'),
    ]);
    await page.waitForTimeout(500);
    const rows = await page.locator('#views-live-preview .r-view table tbody tr >> visible=true').count();
    const pathText = (await page.locator('#views-live-preview .views-query-info').textContent().catch(() => '')) || '';
    violations = await axeMain(page);
    await report(page, 'preview with 1', rows === 7 && pathText.includes('/vp-journey12/1'), `${rows} rows (7), info "${pathText.replace(/\s+/g, ' ').trim()}"`, errors, violations);

    // Break lock: a change makes the tempstore entry (the lock).
    errors.length = 0;
    await page.goto(base + `${N}/field/counter`, { waitUntil: 'networkidle' });
    await page.fill('input[name="options[counter_start]"]', '7');
    await Promise.all([page.waitForNavigation(), page.click('input[type="submit"][value="Apply"]')]);
    await page.goto(`${base}/admin/structure/views/view/${V}/break-lock`, { waitUntil: 'networkidle' });
    const confirm = await page.locator('input[type="submit"][value="Break lock"] >> visible=true').count();
    violations = await axeMain(page);
    await report(page, 'break lock form', confirm === 1, `${confirm} confirm button`, errors, violations);
    errors.length = 0;
    await Promise.all([page.waitForNavigation(), page.click('input[type="submit"][value="Break lock"]')]);
    const landed = page.url().includes(`/admin/structure/views/view/${V}`);
    const message = (await page.locator('body').textContent()).includes('The lock has been broken');
    await page.goto(`${base}/admin/structure/views/view/${V}/break-lock`, { waitUntil: 'networkidle' });
    const none = (await page.locator('main').textContent()).includes('There is no lock on view');
    violations = await axeMain(page);
    await report(page, 'break lock done', landed && message && none, `edit page ${landed}, message ${message}, no lock ${none}`, errors, violations);
  } finally {
    await page.goto(base + '/user/logout/confirm');
    await page.click('#edit-submit, input[type="submit"]').catch(() => {});
    await browser.close();
  }
  console.log(`${total - failures}/${total} checks passed`);
  process.exit(failures ? 1 : 0);
})();
