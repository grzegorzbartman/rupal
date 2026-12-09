// The pages in Rupal's own themes: each page loads
// (status, no 501, no request to /core/), axe A/AA on the main content, a screenshot; then the
// two module confirm journeys through the browser (install with a dependency, uninstall).
//
//   AXE_CORE=<axe.min.js> node parity/journeys/standard-501/pages.js --url http://127.0.0.1:<port> [--out <dir>]
//
// Run it on the scratch site of scripts/rupal-ui/site.sh (it installs and uninstalls modules).
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : def;
};
const base = opt('--url', 'http://127.0.0.1:8534');
const out = opt('--out', path.join(__dirname, 'out'));
const axeSource = fs.readFileSync(process.env.AXE_CORE, 'utf8');

const PAGES = [
  ['modules-uninstall-entity', '/admin/modules/uninstall/entity/node'],
  ['system-info', '/admin/reports/status/php'],
  ['update-php', '/update.php/info'],
  ['menu-link-edit', '/admin/structure/menu/link/system.admin_content/edit'],
  ['block-demo-front', '/admin/structure/block/demo/rupal_front'],
  ['block-demo-admin', '/admin/structure/block/demo/rupal_admin'],
  ['block-type-delete', '/admin/structure/block-content/manage/basic/delete'],
  ['rebuild-permissions', '/admin/reports/status/rebuild'],
  ['image-style-delete', '/admin/config/media/image-styles/manage/thumbnail/delete'],
];

async function check(page, name, results) {
  const coreRequests = [];
  page.on('request', (r) => {
    if (new URL(r.url()).pathname.startsWith('/core/')) coreRequests.push(r.url());
  });
  await page.addScriptTag({ content: axeSource });
  const axe = await page.evaluate(async () => {
    const r = await window.axe.run(document.querySelector('main') || document, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] },
    });
    return r.violations.map((v) => `${v.id} (${v.nodes.length})`);
  });
  await page.screenshot({ path: path.join(out, `${name}.png`), fullPage: true });
  const title = (await page.locator('h1').first().textContent().catch(() => '')) || '';
  results.push({ name, url: page.url().replace(base, ''), title: title.trim(), axe, core: coreRequests.length });
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const results = [];
  let failures = 0;
  try {
    await page.goto(`${base}/user/login`);
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation(), page.click('input[type="submit"], button[type="submit"]')]);
    for (const [name, url] of PAGES) {
      const resp = await page.goto(`${base}${url}`, { waitUntil: 'networkidle' });
      const status = resp.status();
      const ni = resp.headers()['x-rupal-not-implemented'] || '';
      if (status !== 200 || ni) {
        failures++;
        results.push({ name, url, status, ni });
        continue;
      }
      await check(page, name, results);
    }
    // Install a module with a dependency: the confirm step.
    await page.goto(`${base}/admin/modules`, { waitUntil: 'networkidle' });
    await page.check('input[name="modules[content_moderation][enable]"]', { force: true });
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    await check(page, 'modules-confirm', results);
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    const installed = await page.textContent('body');
    results.push({ name: 'modules-confirm-continue', url: page.url().replace(base, ''),
      message: /2 modules have been installed: Content Moderation, Workflows/.test(installed) });
    if (!/2 modules have been installed/.test(installed)) failures++;
    // Uninstall them again through the confirm step.
    await page.goto(`${base}/admin/modules/uninstall`, { waitUntil: 'networkidle' });
    await page.check('input[name="uninstall[content_moderation]"]', { force: true });
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    await check(page, 'modules-uninstall-confirm', results);
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    const uninstalled = await page.textContent('body');
    results.push({ name: 'modules-uninstall-submit', url: page.url().replace(base, ''),
      message: /The selected modules have been uninstalled/.test(uninstalled) });
    if (!/The selected modules have been uninstalled/.test(uninstalled)) failures++;
  } finally {
    await page.goto(`${base}/user/logout/confirm`).catch(() => {});
    await page.click('#edit-submit').catch(() => {});
    await browser.close();
  }
  for (const r of results) {
    if (r.axe && r.axe.length) failures++;
    if (r.core) failures++;
    console.log(JSON.stringify(r));
  }
  const checked = results.filter((r) => r.axe).length;
  const clean = results.filter((r) => r.axe && r.axe.length === 0 && !r.core).length;
  console.log(`${clean}/${checked} pages with 0 axe violations on the main content and no /core/ request; ${failures} failures`);
  fs.writeFileSync(path.join(out, 'pages.json'), JSON.stringify(results, null, 1));
  process.exit(failures ? 1 : 0);
})();
