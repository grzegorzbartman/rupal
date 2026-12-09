// The admin pages on Rupal's admin theme: every page of parity/scenarios-html-admin-full (the 90 admin
// pages of the PHP template era; Drupal theme names mapped to the Rupal
// themes) and every link of the admin menu and of the admin index pages,
// visited as admin on a scratch site of scripts/rupal-ui/site.sh, then a
// browser journey over the client behavior of these pages.
//
// Per page: HTTP status, X-Rupal-Not-Implemented (501), theme hooks without
// a Rupal template (`<!-- rupal: no template for X -->`), axe-core
// violations (WCAG 2.x A/AA), JS errors, requests below /core/, BigPipe
// placeholders left, horizontal overflow at 1280 px and at 390 px. A page is
// "complete" when it answers 200 with none of these.
//
//   node scripts/screenshots-rupal-admin.js --url http://127.0.0.1:<port>
//        [--out docs/screenshots/rupal/admin] [--no-shots] [--md <table.md>] [--only <text>]
//
// Writes <out>/NNN-<page>.png (desktop viewport 1280x800 of each complete
// page and of each journey step, numbers from 62 on; quantized to 256
// colors with python3 + Pillow when available), results.json and README.md.
// It creates one article (node 1) and one tag (term 1) through the forms when
// they do not exist; the pages are read with GET (links with a CSRF token
// are skipped) and the journey changes nothing. Scratch sites only. Needs
// axe-core (AXE_CORE=<path to axe.min.js> or `npm install axe-core` where
// require() finds it).
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const repo = path.resolve(__dirname, '..');
const out = path.resolve(arg('out', path.join(repo, 'docs', 'screenshots', 'rupal', 'admin')));
const shots = !process.argv.includes('--no-shots');
const mdFile = arg('md', '');
const only = arg('only', '');
const FIRST = 62;

function axeSource() {
  const candidates = [];
  if (process.env.AXE_CORE) candidates.push(process.env.AXE_CORE);
  try {
    candidates.push(require.resolve('axe-core/axe.min.js'));
  } catch (e) {
    // not installed next to the script
  }
  for (const c of candidates) {
    if (c && fs.existsSync(c)) return fs.readFileSync(c, 'utf8');
  }
  throw new Error('axe-core not found: set AXE_CORE=<path to axe.min.js>');
}
const AXE = axeSource();

// The scenario pages, with Drupal's theme names mapped to the Rupal themes.
function scenarioPages() {
  const dir = path.join(repo, 'parity', 'scenarios-html-admin-full');
  const list = [];
  for (const f of fs.readdirSync(dir).sort()) {
    if (!f.endsWith('.yml')) continue;
    for (const line of fs.readFileSync(path.join(dir, f), 'utf8').split('\n')) {
      const m = line.match(/^\s*-\s*GET\s+(\S+)/);
      if (m) list.push({ url: m[1].replace(/default_admin/g, 'rupal_front'), source: f.replace(/\.yml$/, '') });
    }
  }
  return list;
}

// Menu links that are not pages to crawl.
const SKIP = [
  /token=/, /^\/user\/logout/, /\/nojs\//, /^\/rss\.xml/, /^\/node\/?$/, /^\/$/,
];

function slug(url) {
  return url.replace(/^\//, '').replace(/[^a-z0-9]+/gi, '-').replace(/^-|-$/g, '').toLowerCase().slice(0, 60) || 'front';
}

function classify(r) {
  if (r.status === 501 || r.notImplemented) return '501';
  if (r.status !== 200) return String(r.status);
  if (r.missing && r.missing.length) return 'markers';
  if ((r.axe && r.axe.length) || (r.jsErrors && r.jsErrors.length) || (r.core && r.core.length) || r.left || r.overflow > 0 || r.mobileOverflow > 0) return 'issues';
  return 'complete';
}

async function main() {
  if (shots) {
    fs.mkdirSync(out, { recursive: true });
    for (const f of fs.readdirSync(out)) {
      if (f.endsWith('.png')) fs.unlinkSync(path.join(out, f));
    }
  }
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  const core = new Set();
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) core.add(u.pathname);
  });
  const results = [];
  const steps = [];
  let number = FIRST;

  async function inspect() {
    return page.evaluate(() => {
      const missing = [];
      const walker = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
      while (walker.nextNode()) {
        const m = walker.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
        if (m) missing.push(m[1]);
      }
      return {
        missing: [...new Set(missing)],
        left: document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length,
        overflow: document.documentElement.scrollWidth - window.innerWidth,
        title: ((document.querySelector('h1') || {}).textContent || '').trim(),
      };
    });
  }
  async function axe() {
    await page.addScriptTag({ content: AXE });
    return page.evaluate(async () => {
      // eslint-disable-next-line no-undef
      const r = await axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length, targets: v.nodes.slice(0, 3).map((n) => n.target.join(' ')) }));
    });
  }
  async function mobileOverflow() {
    await page.setViewportSize({ width: 390, height: 800 });
    await page.waitForTimeout(150);
    const o = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    await page.setViewportSize({ width: 1280, height: 800 });
    return o;
  }
  async function shot(name) {
    if (!shots) return null;
    const file = `${String(number).padStart(3, '0')}-${name}.png`;
    number += 1;
    await page.screenshot({ path: path.join(out, file) });
    return file;
  }

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', arg('user', 'admin'));
    await page.fill('input[name="pass"]', arg('pass', 'admin'));
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);
    if (!/\/user\/1/.test(page.url())) throw new Error(`login failed: ${page.url()}`);

    // Content the scenario pages need.
    if ((await page.goto(`${base}/node/1`)).status() === 404) {
      await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
      await page.fill('input[name="title[0][value]"]', 'Admin pages article');
      const cat = page.locator('select[name="field_category"]');
      if (await cat.count()) await cat.selectOption({ index: 1 });
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    }
    if ((await page.goto(`${base}/taxonomy/term/1`)).status() === 404) {
      await page.goto(`${base}/admin/structure/taxonomy/manage/tags/add`, { waitUntil: 'networkidle' });
      await page.fill('input[name="name[0][value]"]', 'Admin pages term');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    }

    // The page list: scenarios, then the admin menu and the admin index pages.
    const seen = new Map();
    const add = (url, source) => {
      if (source.startsWith('menu') && SKIP.some((re) => re.test(url))) return;
      if (!seen.has(url)) seen.set(url, source);
    };
    for (const p of scenarioPages()) add(p.url, p.source);
    // parity-html-admin.sh adds the event pages of its fixture rows.
    add('/admin/reports/dblog/event/1', '020-dblog-help');
    // The forms behind the lists: reached through local
    // actions and operations, not through the menu.
    for (const u of [
      '/admin/config/content/formats/add',
      '/admin/config/content/formats/manage/restricted_html',
      '/admin/config/content/formats/manage/basic_html',
      '/admin/config/content/formats/manage/restricted_html/disable',
      '/admin/structure/comment/types/add',
      '/admin/structure/comment/manage/comment',
      '/admin/structure/comment/manage/comment/delete',
      '/admin/config/media/responsive-image-style/add',
      '/admin/structure/display-modes/view/add',
      '/admin/structure/display-modes/view/add/node',
      '/admin/structure/display-modes/view/manage/node.teaser',
      '/admin/structure/display-modes/view/manage/node.teaser/delete',
      '/admin/structure/display-modes/form/add',
      '/admin/structure/display-modes/form/add/user',
      '/admin/config/development/configuration/full/export',
      '/admin/config/development/configuration/single/export',
      '/admin/config/development/configuration/single/export/system.simple/system.site',
      '/admin/appearance/settings/rupal_front',
      '/admin/appearance/settings/rupal_admin',
    ]) add(u, 'd88r8');
    // The configuration import pages and the text format with CKEditor 5.
    for (const u of [
      '/admin/config/development/configuration/single/import',
      '/admin/config/development/configuration/full/import',
      '/admin/config/content/formats/manage/full_html',
    ]) add(u, 'd88r9');
    for (const idx of ['/admin', '/admin/structure', '/admin/config', '/admin/reports', '/admin/people', '/admin/appearance']) {
      await page.goto(base + idx, { waitUntil: 'networkidle' });
      const hrefs = await page.evaluate(() => [...document.querySelectorAll('a[href]')].map((a) => a.getAttribute('href')));
      for (const h of hrefs) {
        if (!h || !h.startsWith('/')) continue;
        const u = new URL(h, 'http://x');
        if (!/^\/(admin|user\/1\/|node\/add|block\/add|media\/add|taxonomy)/.test(u.pathname)) continue;
        add(u.pathname + u.search, `menu:${idx}`);
      }
    }
    // Rupal's own help topics: a top-level topic and
    // one that links to other topics.
    add('/admin/help/topic/core.getting_started', 'help topics');
    add('/admin/help/topic/core.content_structure', 'help topics');
    let list = [...seen.entries()];
    if (only) list = list.filter(([u]) => u.includes(only));

    for (const [url, source] of list) {
      core.clear();
      errors.length = 0;
      let resp;
      try {
        resp = await page.goto(base + url, { waitUntil: 'networkidle', timeout: 30000 });
      } catch (e) {
        results.push({ url, source, status: 0, error: e.message.split('\n')[0] });
        continue;
      }
      const status = resp ? resp.status() : 0;
      const ni = (resp ? resp.headers() : {})['x-rupal-not-implemented'] || '';
      const info = await inspect();
      const violations = status === 200 ? await axe() : [];
      const mobile = status === 200 ? await mobileOverflow() : 0;
      const entry = {
        url, source, status, notImplemented: ni, missing: info.missing, axe: violations, jsErrors: [...errors],
        core: [...core], left: info.left, overflow: info.overflow, mobileOverflow: mobile, title: info.title,
      };
      entry.result = classify(entry);
      if (entry.result === 'complete') entry.file = await shot(slug(url));
      results.push(entry);
      console.log(`${status} ${url}${ni ? ` [501 ${ni}]` : ''} ${entry.result} missing=${info.missing.join(',') || '-'} axe=${violations.map((v) => `${v.id}:${v.nodes}`).join(',') || 0} js=${errors.length} core=${core.size} left=${info.left} overflow=${info.overflow} mobile=${mobile}`);
      for (const v of violations) console.log(`   axe ${v.id} (${v.impact}): ${v.targets.join(' | ')}`);
      for (const e of errors) console.log(`   js ${e}`);
    }

    // The sidebar at other viewport heights: the pages above run axe at
    // 1280x800 only, and a sidebar item that scrolls below a sticky part fails
    // `target-size` at other heights. Every height from
    // 400 to 1000 px in steps of 6 on one page; any violation fails the run.
    await page.goto(`${base}/admin/content`, { waitUntil: 'networkidle' });
    await page.addScriptTag({ content: AXE });
    const sizeFails = [];
    for (let h = 400; h <= 1000; h += 6) {
      await page.setViewportSize({ width: 1280, height: h });
      const hits = await page.evaluate(async () => {
        // eslint-disable-next-line no-undef
        const r = await axe.run(document, { runOnly: { type: 'rule', values: ['target-size'] } });
        return r.violations.flatMap((v) => v.nodes.map((n) => n.target.join(' ')));
      });
      if (hits.length) sizeFails.push(`${h}px: ${hits.join(', ')}`);
    }
    await page.setViewportSize({ width: 1280, height: 800 });
    console.log(`sidebar target-size at 101 heights (400-1000 px): ${sizeFails.length} failing`);
    if (sizeFails.length) throw new Error(`axe target-size in the sidebar: ${sizeFails.slice(0, 5).join(' | ')}`);

    // The journey: client behavior of the pages above. Each step checks its
    // effect and fails the run otherwise.
    const step = async (name, url, notes, check) => {
      core.clear();
      errors.length = 0;
      const ok = await check();
      if (!ok) throw new Error(`journey step ${name} failed on ${url}`);
      const info = await inspect();
      const violations = await axe();
      const entry = { name, url, notes, axe: violations, jsErrors: [...errors], core: [...core], missing: info.missing, file: await shot(name) };
      steps.push(entry);
      console.log(`step ${name} ${url} axe=${violations.length} js=${errors.length} core=${core.size} missing=${info.missing.length}`);
      for (const v of violations) console.log(`   axe ${v.id} (${v.impact}): ${v.targets.join(' | ')}`);
      if (violations.length || errors.length || core.size || info.missing.length) throw new Error(`journey step ${name}: axe, JS errors, /core/ requests or missing templates`);
    };
    const visibleRows = (selector) => page.evaluate((s) => [...document.querySelectorAll(s)].filter((r) => !r.hidden && r.offsetParent !== null).length, selector);

    await page.goto(`${base}/node/add`, { waitUntil: 'networkidle' });
    await step('node-add-list', '/node/add', 'Add content (node.add_page): the content types the admin may create, each with its description; the "Article" link opens the article form.', async () => {
      const n = await page.locator('.r-admin-list__item').count();
      if (n < 2) return false;
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('.r-admin-list__title a:has-text("Article")')]);
      const ok = /\/node\/add\/article$/.test(page.url());
      await page.goto(`${base}/node/add`, { waitUntil: 'networkidle' });
      return ok;
    });
    await page.goto(`${base}/admin/modules`, { waitUntil: 'networkidle' });
    await step('extend-filter', '/admin/modules', 'Extend: typing "views" in the filter leaves the Views and Views UI rows; empty packages hide.', async () => {
      await page.fill('input.table-filter-text', 'views');
      await page.waitForTimeout(400);
      return (await visibleRows('#system-modules tbody tr.r-modules__row')) === 2;
    });
    await step('extend-details', '/admin/modules', 'Extend: a module\'s description opens: machine name, version, requires, help and permission links.', async () => {
      await page.fill('input.table-filter-text', '');
      await page.waitForTimeout(400);
      await page.click('#edit-modules-node-enable-description > summary');
      return page.evaluate(() => document.querySelector('#edit-modules-node-enable-description').open);
    });
    await page.goto(`${base}/admin/modules/uninstall`, { waitUntil: 'networkidle' });
    await step('uninstall-filter', '/admin/modules/uninstall', 'Uninstall: the filter "block" leaves the block modules; the reasons that prevent an uninstall show under the description.', async () => {
      await page.fill('input.table-filter-text', 'block');
      await page.waitForTimeout(400);
      const n = await visibleRows('#system-modules-uninstall tbody tr');
      return n > 0 && n < 6;
    });
    await page.goto(`${base}/admin/structure/views`, { waitUntil: 'networkidle' });
    await step('views-list-filter', '/admin/structure/views', 'Views list: the filter "people" leaves the People view (name, machine name, description and display paths are searched).', async () => {
      await page.fill('input.views-filter-text', 'people');
      await page.waitForTimeout(400);
      return (await visibleRows('.views-listing-table.enabled tbody tr')) === 1;
    });
    await page.goto(`${base}/admin/structure/views/view/content`, { waitUntil: 'networkidle' });
    await step('views-edit-add-display', '/admin/structure/views/view/content', 'Views UI edit: the display bar (display tabs, the "Add" display menu, view actions); the "Add" menu open.', async () => {
      await page.click('.r-views-add > summary');
      return page.evaluate(() => document.querySelector('.r-views-add').open && document.querySelectorAll('.r-views-add input.add-display').length > 0);
    });
    await step('views-edit-display-actions', '/admin/structure/views/view/content', 'Views UI edit: the display actions as a dropbutton ("View Page", then Duplicate, Delete, Disable ...).', async () => {
      await page.keyboard.press('Escape');
      await page.click('.r-views-actions .r-dropbutton__more > summary');
      return page.evaluate(() => document.querySelector('.r-views-actions .r-dropbutton__more').open);
    });
    await page.goto(`${base}/admin/structure/block/library/rupal_front`, { waitUntil: 'networkidle' });
    await step('block-library-filter', '/admin/structure/block/library/rupal_front', 'Place block (the block library of Rupal Front, now reachable for a Rupal theme): the filter "menu" leaves the menu blocks.', async () => {
      await page.fill('input.block-filter-text', 'menu');
      await page.waitForTimeout(400);
      const n = await visibleRows('.block-add-table tbody tr');
      return n > 0 && n < 10;
    });
    await page.goto(`${base}/taxonomy/term/1/edit`, { waitUntil: 'networkidle' });
    await step('term-edit-vertical-tabs', '/taxonomy/term/1/edit', 'Term form: the "Revision information" tab shows its pane (a container with #states inside the tab hid the whole tab before).', async () => page.evaluate(() => {
      const pane = document.querySelector('#edit-revision-information');
      return pane && !pane.hidden && pane.getBoundingClientRect().height > 0;
    }));
    await page.goto(`${base}/admin/structure/types/manage/article/form-display`, { waitUntil: 'networkidle' });
    await step('form-display-tabledrag', '/admin/structure/types/manage/article/form-display', 'Manage form display: drag handles (tabledrag of field_ui_table), the weight column hidden, Rupal\'s settings icon on the plugin settings buttons.', async () => page.evaluate(() => document.querySelectorAll('#field-display-overview .r-tabledrag-handle').length > 0
      && [...document.querySelectorAll('input.field-plugin-settings-edit')].every((i) => i.src.startsWith('data:'))));
    // the pages that answered 501 before.
    await page.goto(`${base}/admin/appearance`, { waitUntil: 'networkidle' });
    await step('appearance-themes', '/admin/appearance', 'Appearance: the installed Rupal themes as cards (the default theme first, its "default theme" note), the Drupal themes uninstalled without operations, the administration theme form.', async () => page.evaluate(() => document.querySelectorAll('.r-theme-card').length >= 2
      && document.querySelector('.r-theme-card--default') !== null
      && document.querySelector('select[name="admin_theme"]') !== null));
    await page.goto(`${base}/admin/people/permissions`, { waitUntil: 'networkidle' });
    await step('permissions-filter', '/admin/people/permissions', 'Permissions: the matrix of permissions and roles; the filter "url aliases" leaves the path permissions.', async () => {
      await page.fill('input.table-filter-text', 'url aliases');
      await page.waitForTimeout(400);
      const n = await visibleRows('#permissions tbody tr:has(.permission)');
      return n > 0 && n < 5;
    });
    await page.goto(`${base}/admin/people/roles`, { waitUntil: 'networkidle' });
    await step('roles-tabledrag', '/admin/people/roles', 'Roles: the draggable list (drag handles, the weight column hidden) with "Edit", "Edit permissions" and "Delete".', async () => page.evaluate(() => document.querySelectorAll('.r-tabledrag-handle').length >= 4));
    await page.goto(`${base}/admin/config/media/image-styles/manage/large`, { waitUntil: 'networkidle' });
    await step('image-style-effects', '/admin/config/media/image-styles/manage/large', 'Edit image style: the effects with their summaries (drag handles), the "Select a new effect" list and "Add".', async () => page.evaluate(() => document.querySelectorAll('#image-style-effects tbody tr.draggable').length >= 2
      && document.querySelector('select[name="new"]') !== null));
    await page.goto(`${base}/admin/config/search/path`, { waitUntil: 'networkidle' });
    await step('path-alias-filter', '/admin/config/search/path?search=admin', 'URL aliases: the filter form ("Filter aliases") reloads the list with ?search=.', async () => {
      await page.fill('input[name="filter"]', 'admin');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[value="Filter"]')]);
      return /search=admin/.test(page.url());
    });
    await page.goto(`${base}/admin/reports/page-not-found`, { waitUntil: 'networkidle' });
    await step('dblog-top-sorted', '/admin/reports/page-not-found?sort=asc&order=Message', 'Top "page not found" errors sorted by Message through the header link.', async () => {
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('thead a:has-text("Message")')]);
      return /order=Message/.test(page.url());
    });
  } finally {
    try {
      await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
      const confirm = page.locator('#edit-submit');
      if (await confirm.count()) await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), confirm.click()]);
    } catch (e) {
      // the server may be gone
    }
    await browser.close();
    if (shots) {
      quantize();
      fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify({ pages: results, steps }, null, 1) + '\n');
      fs.writeFileSync(path.join(out, 'README.md'), readme(results, steps));
    }
    if (mdFile) fs.writeFileSync(mdFile, table(results));
  }
}

// 256-color PNGs keep the repository small.
function quantize() {
  const files = fs.readdirSync(out).filter((f) => f.endsWith('.png')).map((f) => path.join(out, f));
  if (!files.length) return;
  const code = 'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n    Image.open(f).convert("RGB").quantize(256, method=Image.Quantize.MEDIANCUT).save(f, optimize=True)\n';
  try {
    execFileSync('python3', ['-c', code, ...files], { stdio: 'inherit' });
  } catch (e) {
    console.error('quantize skipped (python3 with Pillow not found):', e.message);
  }
}

function counts(results) {
  const c = {};
  for (const r of results) c[r.result || classify(r)] = (c[r.result || classify(r)] || 0) + 1;
  return c;
}

function table(results) {
  const lines = ['| # | URL | Status | Result | Missing templates | 501 | axe | JS errors | /core/ | Overflow 390 px |', '|---|---|---|---|---|---|---|---|---|---|'];
  results.forEach((r, i) => {
    lines.push(`| ${i + 1} | \`${r.url}\` | ${r.status} | ${r.result || classify(r)} | ${(r.missing || []).join(', ') || '-'} | ${r.notImplemented || '-'} | ${(r.axe || []).map((v) => `${v.id} (${v.nodes})`).join(', ') || 0} | ${(r.jsErrors || []).length} | ${(r.core || []).length} | ${r.mobileOverflow || 0} |`);
  });
  lines.push('');
  lines.push(`Totals: ${results.length} pages; ${Object.entries(counts(results)).map(([k, v]) => `${k} ${v}`).join(', ')}.`);
  return lines.join('\n') + '\n';
}

function readme(results, steps) {
  const c = counts(results);
  const lines = [];
  lines.push('# Rupal Admin: the admin pages');
  lines.push('');
  lines.push('The admin pages in scope on Rupal\'s admin theme `rupal_admin` with Rupal\'s own templates, CSS and JS');
  lines.push(':');
  lines.push('the 90 pages of `parity/scenarios-html-admin-full` (the admin pages of the PHP template era) and the links of');
  lines.push('the admin menu and the admin index pages, as admin on a scratch site of `scripts/rupal-ui/site.sh`. Made by');
  lines.push('`node scripts/screenshots-rupal-admin.js --url http://127.0.0.1:<port>`. A page is complete when it answers 200');
  lines.push('with no `<!-- rupal: no template for X -->` marker, 0 axe-core violations of WCAG 2.x A/AA, 0 JS errors, 0 requests');
  lines.push('below `/core/`, no BigPipe placeholder left and no horizontal scrolling at 1280 and 390 px. Screenshots: desktop');
  lines.push('viewport 1280x800 at scale 1, 256 colors. The backlog table and the 501 list: [independence.md](../../../guides/independence.md) (13.7).');
  lines.push('');
  lines.push(`Pages: ${results.length}; ${Object.entries(c).map(([k, v]) => `${k} ${v}`).join(', ')}.`);
  lines.push('');
  lines.push('| # | Page | URL | Source | Result | Notes |');
  lines.push('|---|---|---|---|---|---|');
  for (const r of results) {
    const n = r.file ? r.file.slice(0, 3) : '--';
    const shotLink = r.file ? `[${r.title || r.url}](${r.file})` : (r.title || '-');
    const note = r.notImplemented ? `501: \`${r.notImplemented}\` (server route not ported)` : (r.result === 'complete' ? '' : `${(r.missing || []).join(', ')} ${(r.axe || []).map((v) => v.id).join(', ')}`.trim());
    lines.push(`| ${n} | ${shotLink.replace(/\|/g, '\\|')} | \`${r.url}\` | ${r.source} | ${r.result} | ${note} |`);
  }
  lines.push('');
  lines.push('## Journey');
  lines.push('');
  lines.push('Client behavior of these pages; each step checks its effect, then axe, JS errors, `/core/` requests and');
  lines.push('missing templates (all 0).');
  lines.push('');
  lines.push('| # | Step | URL | axe | Notes |');
  lines.push('|---|---|---|---|---|');
  for (const s of steps) {
    lines.push(`| ${s.file ? s.file.slice(0, 3) : '--'} | ${s.file ? `[${s.name}](${s.file})` : s.name} | \`${s.url}\` | ${s.axe.length} | ${s.notes} |`);
  }
  lines.push('');
  lines.push(`Generated ${new Date().toISOString().replace(/\.\d+Z$/, 'Z')} against ${base}. Details: \`results.json\`.`);
  lines.push('');
  return lines.join('\n');
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
