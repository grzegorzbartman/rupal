// Side-by-side screenshots of PHP Drupal and Rupal (docs/screenshots/).
//
// Usage (from the repository root, with `rupal serve` running, see scripts/parity-html.sh):
//   node scripts/screenshots.js [rupal_url] [php_url]
// Defaults: http://127.0.0.1:8088 and http://rupal-ref.ddev.site.
//
// For each page it writes docs/screenshots/php-ref-<name>.png and rupal-<name>.png and a
// status table in docs/screenshots/STATUS.md. Admin pages log in through the real login form
// on each side and log out through the confirm form at the end (no session is left).
// It changes no config. Afterwards delete Rupal's cache rows.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const rupal = process.argv[2] || 'http://127.0.0.1:8088';
const php = process.argv[3] || 'http://rupal-ref.ddev.site';
const out = path.join(__dirname, '..', 'docs', 'screenshots');

const anonymous = [
  ['front', '/'],
  ['node-1', '/node/1'],
  ['404', '/does-not-exist'],
  ['user-login', '/user/login'],
  ['user-password', '/user/password'],
  ['taxonomy-term-1', '/taxonomy/term/1'],
  ['taxonomy-term-2', '/taxonomy/term/2'],
];
const admin = [
  ['admin-content', '/admin/content'],
  ['admin-people', '/admin/people'],
  ['node-add-article', '/node/add/article'],
  ['node-1-edit', '/node/1/edit'],
  ['admin-types', '/admin/structure/types'],
  ['admin-article-fields', '/admin/structure/types/manage/article/fields'],
  ['admin-article-form-display', '/admin/structure/types/manage/article/form-display'],
  ['admin-block', '/admin/structure/block'],
  ['admin-menu-main', '/admin/structure/menu/manage/main'],
  ['user-1-admin', '/user/1'],
  ['user-1-edit', '/user/1/edit'],
  ['node-1-admin', '/node/1'],
  ['node-1-delete', '/node/1/delete'],
  ['admin-structure', '/admin/structure'],
  ['admin-types-add', '/admin/structure/types/add'],
  ['admin-article-display', '/admin/structure/types/manage/article/display'],
  ['admin-block-library', '/admin/structure/block/library/default_admin'],
  ['admin-menu', '/admin/structure/menu'],
  ['admin-people-create', '/admin/people/create'],
  ['admin-config', '/admin/config'],
  ['admin-reports-dblog', '/admin/reports/dblog'],
  ['admin-modules', '/admin/modules'],
  // help and dblog pages (parity/scenarios-html-admin-full/020-dblog-help.yml).
  ['admin-help', '/admin/help'],
  ['admin-help-node', '/admin/help/node'],
  ['admin-help-block', '/admin/help/block'],
  ['admin-help-help', '/admin/help/help'],
  ['admin-help-dblog', '/admin/help/dblog'],
  ['admin-help-block-content', '/admin/help/block_content'],
  // block_content pages (parity/scenarios-html-admin-full/030-block-content.yml).
  ['admin-block-content-types', '/admin/structure/block-content'],
  ['admin-content-block', '/admin/content/block'],
  ['block-add-basic', '/block/add/basic'],
  // text_format elements with CKEditor 5 (taxonomy pages of 040-taxonomy.yml).
  ['taxonomy-term-1-edit', '/taxonomy/term/1/edit'],
  ['admin-taxonomy-tags-add', '/admin/structure/taxonomy/manage/tags/add'],
  ['admin-reports-dblog-page-not-found', '/admin/reports/dblog?type[]=page+not+found'],
  ['admin-reports-access-denied', '/admin/reports/access-denied'],
  ['admin-reports-access-denied-message', '/admin/reports/access-denied?order=Message&sort=asc'],
  ['admin-reports-page-not-found', '/admin/reports/page-not-found'],
  ['admin-reports-dblog-confirm', '/admin/reports/dblog/confirm'],
  // Views UI list and edit pages (050-views-ui-edit.yml).
  ['admin-views', '/admin/structure/views'],
  ['admin-views-content-edit', '/admin/structure/views/view/content'],
  ['admin-views-promoted-content-edit', '/admin/structure/views/view/promoted_content'],
  // ConfigFormBase settings forms (060-config-forms.yml).
  ['admin-maintenance', '/admin/config/development/maintenance'],
  ['admin-cron', '/admin/config/system/cron'],
  ['admin-file-system', '/admin/config/media/file-system'],
];

async function login(page, base) {
  await page.goto(base + '/user/login');
  await page.fill('#edit-name', 'admin');
  await page.fill('#edit-pass', 'admin');
  await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
}

async function logout(page, base) {
  await page.goto(base + '/user/logout/confirm');
  const button = await page.$('#edit-submit');
  if (button) {
    await Promise.all([page.waitForNavigation(), button.click()]);
  }
}

async function shoot(page, base, system, name, url, rows) {
  let status = 'error';
  try {
    const response = await page.goto(base + url, { waitUntil: 'networkidle', timeout: 30000 });
    status = response ? String(response.status()) : 'none';
    const notImplemented = response && response.headers()['x-rupal-not-implemented'];
    if (notImplemented) status += ' (not implemented)';
  } catch (e) {
    status = 'error: ' + e.message.split('\n')[0];
  }
  // CSS transitions (the navigation sidebar expands after load) made pairs
  // with equal HTML differ by the moment of the screenshot.
  try {
    await page.addStyleTag({
      content: '*, *::before, *::after { transition: none !important; animation: none !important; }',
    });
    await page.waitForTimeout(300);
  } catch (e) {
    // A page without a document (download, error) keeps its state.
  }
  await page.screenshot({ path: path.join(out, `${system}-${name}.png`), fullPage: true });
  rows[name] = rows[name] || { url };
  rows[name][system] = status;
}

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const rows = {};
  for (const [system, base] of [['php-ref', php], ['rupal', rupal]]) {
    const context = await browser.newContext({
      viewport: { width: 1280, height: 900 },
      deviceScaleFactor: 2,
    });
    const page = await context.newPage();
    for (const [name, url] of anonymous) await shoot(page, base, system, name, url, rows);
    await login(page, base);
    for (const [name, url] of admin) await shoot(page, base, system, name, url, rows);
    await logout(page, base);
    await context.close();
  }
  await browser.close();
  const date = new Date().toISOString().replace('T', ' ').slice(0, 16) + ' UTC';
  let md = `# Screenshot status\n\nGenerated ${date} by \`scripts/screenshots.js\`.\n\n`;
  md += '| Page | URL | PHP status | Rupal status | PHP | Rupal |\n|---|---|---|---|---|---|\n';
  for (const [name, r] of Object.entries(rows)) {
    md += `| ${name} | \`${r.url}\` | ${r['php-ref']} | ${r.rupal} | ![](php-ref-${name}.png) | ![](rupal-${name}.png) |\n`;
  }
  fs.writeFileSync(path.join(out, 'STATUS.md'), md);
  console.log(md);
})();
