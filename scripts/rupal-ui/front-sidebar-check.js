// Browser check of the Navigation sidebar on the front theme: on the site of scripts/rupal-ui/site.sh, the
// administrator's /node at 1280x800 (expanded, collapsed) and 390x844
// (drawer closed, open), an admin page, and the anonymous /node. Each page:
// axe-core (WCAG 2.x A/AA), no horizontal overflow, the sidebar present or
// absent. Screenshots (scale 1) → docs/screenshots/rupal/front-sidebar/.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/front-sidebar-check.js --url http://127.0.0.1:<port> [--out <dir>]
//
// Prints one line per page and "front sidebar: n/n passed".
'use strict';
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const args = process.argv.slice(2);
const arg = (name, dflt) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : dflt;
};
const base = arg('--url', 'http://127.0.0.1:8097').replace(/\/$/, '');
const out = arg('--out', path.join(__dirname, '..', '..', 'docs', 'screenshots', 'rupal', 'front-sidebar'));
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

const DESKTOP = { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: 'light' };
const MOBILE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true, colorScheme: 'light' };

async function runAxe(page) {
  await page.addScriptTag({ content: AXE });
  return page.evaluate(async () => {
    // eslint-disable-next-line no-undef
    const r = await axe.run(document, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
    });
    return r.violations.map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  });
}

async function facts(page) {
  return page.evaluate(() => {
    const s = document.getElementById('r-admin-sidebar');
    const r = s ? s.getBoundingClientRect() : null;
    const pageEl = document.querySelector('.r-sidebar-page');
    return {
      sidebars: document.querySelectorAll('#r-admin-sidebar').length,
      sidebarWidth: r ? Math.round(r.width) : 0,
      sidebarVisible: s ? getComputedStyle(s).visibility === 'visible' && r.right > 0 : false,
      pageLeft: pageEl ? Math.round(pageEl.getBoundingClientRect().left) : 0,
      overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      adminLinks: s ? s.querySelectorAll('a[href="/admin/content"], a[href="/admin/structure"]').length : 0,
    };
  });
}

const results = [];
function record(name, ok, detail) {
  results.push(ok);
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}: ${detail}`);
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const errors = [];
  try {
    // Anonymous: the front page as before, no sidebar.
    {
      const ctx = await browser.newContext(DESKTOP);
      const page = await ctx.newPage();
      page.on('pageerror', (e) => errors.push(`anonymous: ${e.message}`));
      await page.goto(`${base}/node`, { waitUntil: 'networkidle' });
      const f = await facts(page);
      const v = await runAxe(page);
      record('anonymous /node 1280', f.sidebars === 0 && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, axe: v }));
      await ctx.close();
    }

    // The administrator, desktop.
    const ctx = await browser.newContext(DESKTOP);
    const page = await ctx.newPage();
    page.on('pageerror', (e) => errors.push(`admin: ${e.message}`));
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    if (!/\/user\/\d+/.test(page.url())) throw new Error(`login failed: ${page.url()}`);
    await page.evaluate(() => localStorage.removeItem('rupal.admin.sidebar'));

    await page.goto(`${base}/node`, { waitUntil: 'networkidle' });
    let f = await facts(page);
    let v = await runAxe(page);
    record('admin /node 1280 expanded', f.sidebars === 1 && f.sidebarVisible && f.sidebarWidth > 200 && f.pageLeft >= f.sidebarWidth - 1 && f.adminLinks >= 2 && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, axe: v }));
    await page.screenshot({ path: path.join(out, '01-front-admin-1280.png') });

    // A flyout ("Structure") opens next to the sidebar.
    await page.click('.r-nav__item--system-admin-structure > details > summary');
    await page.waitForTimeout(300);
    const flyout = await page.evaluate(() => {
      const d = document.querySelector('.r-nav__item--system-admin-structure .r-nav__flyout');
      return d ? Math.round(d.getBoundingClientRect().left) : -1;
    });
    record('admin /node flyout', flyout >= 200, `flyout left ${flyout}`);
    await page.screenshot({ path: path.join(out, '02-front-admin-1280-flyout.png') });
    await page.keyboard.press('Escape');

    // Collapse: the sidebar narrows, the page follows, the state is stored.
    await page.click('[data-r-sidebar-collapse]');
    await page.waitForTimeout(500);
    f = await facts(page);
    const stored = await page.evaluate(() => localStorage.getItem('rupal.admin.sidebar'));
    v = await runAxe(page);
    record('admin /node collapse', f.sidebarWidth < 100 && f.pageLeft < 100 && stored === 'collapsed' && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, stored, axe: v }));
    await page.screenshot({ path: path.join(out, '03-front-admin-1280-collapsed.png') });

    // The admin page keeps the state; expand it again there.
    await page.goto(`${base}/admin/content`, { waitUntil: 'networkidle' });
    f = await facts(page);
    record('admin /admin/content collapsed', f.sidebars === 1 && f.sidebarWidth < 100, JSON.stringify(f));
    await page.click('[data-r-sidebar-collapse]');
    await page.waitForTimeout(500);
    f = await facts(page);
    v = await runAxe(page);
    record('admin /admin/content 1280 expanded', f.sidebars === 1 && f.sidebarWidth > 200 && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, axe: v }));
    await page.screenshot({ path: path.join(out, '04-admin-content-1280.png') });

    // Mobile: the drawer.
    const cookies = await ctx.cookies();
    const mctx = await browser.newContext(MOBILE);
    await mctx.addCookies(cookies);
    const m = await mctx.newPage();
    m.on('pageerror', (e) => errors.push(`mobile: ${e.message}`));
    await m.goto(`${base}/node`, { waitUntil: 'networkidle' });
    f = await facts(m);
    v = await runAxe(m);
    record('admin /node 390 drawer closed', f.sidebars === 1 && !f.sidebarVisible && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, axe: v }));
    await m.screenshot({ path: path.join(out, '05-front-admin-390.png') });
    await m.click('[data-r-sidebar-open]');
    await m.waitForTimeout(500);
    f = await facts(m);
    v = await runAxe(m);
    const expanded = await m.getAttribute('[data-r-sidebar-open]', 'aria-expanded');
    record('admin /node 390 drawer open', f.sidebarVisible && expanded === 'true' && f.overflow <= 0 && v.length === 0, JSON.stringify({ ...f, expanded, axe: v }));
    await m.screenshot({ path: path.join(out, '06-front-admin-390-drawer.png') });
    await m.keyboard.press('Escape');
    await m.waitForTimeout(400);
    f = await facts(m);
    record('admin /node 390 Escape closes', !f.sidebarVisible, JSON.stringify(f));
    await mctx.close();

    // Log out (the session must not leak).
    await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
    if (await page.locator('#edit-submit').count()) {
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    }
    await ctx.close();
  } finally {
    await browser.close();
  }
  record('no JS errors', errors.length === 0, errors.join('; ') || 'none');
  const passed = results.filter(Boolean).length;
  console.log(`front sidebar: ${passed}/${results.length} passed`);
  process.exit(passed === results.length ? 0 : 1);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
