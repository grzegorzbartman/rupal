// A light browser journey over the settings forms (`ConfigFormBase`) that
// no other journey submits (phase 13 exit, scripts/rupal-ui/route-crawl.js
// lists the coverage): each form is opened as admin, submitted unchanged
// with its primary button, and must come back with the "saved"/"updated" status
// message, 0 axe-core violations (WCAG 2.x A/AA), 0 JS errors, 0 requests
// below /core/ and no `<!-- rupal: no template for X -->` marker. Saving
// unchanged values writes the same config: scratch sites only
// (scripts/rupal-ui/site.sh).
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/config-forms-journey.js --url http://127.0.0.1:<port>
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

// A form that is not on the site (its module is off) answers 403/404 and
// is skipped.
const FORMS = [
  '/admin/config/system/site-information',
  '/admin/config/system/cron',
  '/admin/config/development/logging',
  '/admin/config/development/performance',
  '/admin/config/development/maintenance',
  '/admin/config/development/settings',
  '/admin/config/media/file-system',
  '/admin/config/media/image-toolkit',
  '/admin/config/regional/settings',
  '/admin/config/services/linkset',
  '/admin/config/people/accounts',
  '/admin/people/role-settings',
  '/admin/appearance/settings',
  '/admin/reports/updates/settings',
  '/admin/structure/views/settings',
  '/admin/structure/views/settings/advanced',
  '/admin/config/user-interface/navigation/settings',
];

async function main() {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  const errors = [];
  const core = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('request', (r) => { if (new URL(r.url()).pathname.startsWith('/core/')) core.push(r.url()); });
  let passed = 0;
  let skipped = 0;
  const failed = [];
  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);
    for (const url of FORMS) {
      errors.length = 0;
      core.length = 0;
      const resp = await page.goto(base + url, { waitUntil: 'networkidle' });
      if (resp.status() !== 200) {
        skipped += 1;
        console.log(`skip ${resp.status()} ${url}`);
        continue;
      }
      const submit = page.locator('form #edit-submit, form input[type="submit"].button--primary').first();
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), submit.click()]);
      const message = await page.evaluate(() => {
        const m = document.querySelector('[role="status"], .messages--status, .r-messages--status');
        return m ? m.textContent.replace(/\s+/g, ' ').trim() : '';
      });
      const missing = await page.evaluate(() => {
        const out = [];
        const w = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
        while (w.nextNode()) if (/rupal: no template for/.test(w.currentNode.nodeValue)) out.push(w.currentNode.nodeValue.trim());
        return out;
      });
      await page.addScriptTag({ content: AXE });
      const axe = await page.evaluate(async () => {
        // eslint-disable-next-line no-undef
        const r = await axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
        return r.violations.map((v) => `${v.id}:${v.nodes.length}`);
      });
      const ok = /saved|updated/i.test(message) && !axe.length && !errors.length && !core.length && !missing.length;
      console.log(`${ok ? 'pass' : 'FAIL'} ${url} message="${message.slice(0, 80)}" axe=${axe.join(',') || 0} js=${errors.length} core=${core.length} missing=${missing.length}`);
      if (ok) passed += 1;
      else failed.push(url);
    }
  } finally {
    try {
      await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
      const confirm = page.locator('#edit-submit');
      if (await confirm.count()) await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), confirm.click()]);
    } catch (e) {
      // the server may be gone
    }
    await browser.close();
  }
  console.log(`config forms journey: ${passed}/${FORMS.length - skipped} passed, ${skipped} skipped${failed.length ? `; failed: ${failed.join(' ')}` : ''}`);
  if (failed.length) process.exitCode = 1;
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
