// Crawl, browser journey, axe check and screenshots of Rupal's demo site:
// `rupal site:install
// demo_umami` on SQLite, the theme `rupal_demo`, the demo content in English
// and Spanish. No PHP comparison.
//
// Usage (from the repository root):
//   scripts/rupal-ui/demo-site.sh /tmp/rupal-demo target/debug/rupal
//   scripts/rupal-ui/demo-site.sh /tmp/rupal-demo --serve 8098 target/debug/rupal
//   AXE_CORE=<axe.min.js> node scripts/screenshots-rupal-demo.js [--url http://127.0.0.1:8098] [--out docs/screenshots/rupal/demo]
//
// Crawl: every public page of the demo in both languages (front page,
// listings, recipes, articles, the page, term pages, login, 404): status,
// axe-core (WCAG 2.x A/AA) in the light and the dark scheme and on a phone,
// requests below /core/, missing templates, JS errors, BigPipe placeholders
// left. Journey: the phone menu (open, Escape), a card from the front page
// to its recipe, the language switcher (English to Spanish on a recipe),
// then as the administrator the edit form and the translations overview of
// a recipe and a translated page saved through its form. Writes
// <out>/NN-<page>.png (viewport 1280x800 or 390x844 at scale 1, 256 colors),
// results.json and README.md. Scratch sites only: the journey saves a node.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8098');
const out = path.resolve(arg('out', path.join(__dirname, '..', 'docs', 'screenshots', 'rupal', 'demo')));
const admin = { name: arg('user', 'admin'), pass: arg('pass', 'admin') };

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

// The crawl: [path, expected status, screenshot name or null].
const PAGES = [
  ['/', 200, 'front'],
  ['/recipes', 200, 'recipes'],
  ['/recipes/roasted-squash-soup', 200, 'recipe'],
  ['/recipes/crunchy-apple-crumble', 200, null],
  ['/recipes/berry-yogurt-smoothie', 200, null],
  ['/articles', 200, 'articles'],
  ['/articles/five-pantry-staples', 200, 'article'],
  ['/articles/baking-bread-at-home', 200, null],
  ['/about', 200, 'about'],
  ['/taxonomy/term/1', 200, 'category'],
  ['/taxonomy/term/6', 200, null],
  ['/user/login', 200, 'login'],
  ['/user/password', 200, null],
  ['/no-such-page', 404, 'not-found'],
  ['/es', 200, 'front-es'],
  ['/es/recipes', 200, 'recipes-es'],
  ['/es/recetas/sopa-de-calabaza-asada', 200, 'recipe-es'],
  ['/es/recetas/galletas-de-avena-y-chocolate', 200, null],
  ['/es/articles', 200, null],
  ['/es/articulos/cinco-basicos-de-despensa', 200, 'article-es'],
  ['/es/acerca-de', 200, null],
  ['/es/taxonomy/term/2', 200, null],
  ['/es/user/login', 200, null],
  ['/es/no-such-page', 404, null],
];

const DESKTOP = { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: 'light' };
const MOBILE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true, colorScheme: 'light' };
const DARK = { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: 'dark' };

async function runAxe(page) {
  await page.addScriptTag({ content: AXE });
  return page.evaluate(async () => {
    // eslint-disable-next-line no-undef
    const r = await axe.run(document, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
    });
    return r.violations.map((v) => `${v.id} (${v.impact}): ${v.help} ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  });
}

async function pageFacts(page) {
  return page.evaluate(() => {
    const missing = [];
    const walker = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
    while (walker.nextNode()) {
      const m = walker.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
      if (m) missing.push(m[1]);
    }
    const bigpipe = document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length;
    return { missing, bigpipe, lang: document.documentElement.lang, title: document.title };
  });
}

async function tab(browser, options) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  const state = { status: 0, core: new Set(), errors: [] };
  page.on('pageerror', (e) => state.errors.push(e.message));
  page.on('console', (m) => {
    // A 404 page logs its own status as a console error.
    if (m.type() === 'error' && !/status of 404/.test(m.text())) state.errors.push(m.text());
  });
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) state.core.add(u.pathname);
  });
  page.on('response', (r) => {
    if (r.request().isNavigationRequest() && r.request().frame() === page.mainFrame()) state.status = r.status();
  });
  return { context, page, state };
}

let shot = 0;
const shots = [];
async function screenshot(page, name, note) {
  shot += 1;
  const file = `${String(shot).padStart(2, '0')}-${name}.png`;
  await page.screenshot({ path: path.join(out, file) });
  shots.push({ file, note });
}

const results = { crawl: [], journey: [] };
function fail(msg) {
  console.log(`FAIL ${msg}`);
  results.failures = (results.failures || 0) + 1;
}

async function crawl(browser) {
  for (const [variant, options] of [['light', DESKTOP], ['mobile', MOBILE], ['dark', DARK]]) {
    const t = await tab(browser, options);
    for (const [p, expected, name] of PAGES) {
      t.state.status = 0;
      t.state.core.clear();
      t.state.errors.length = 0;
      await t.page.goto(base + p, { waitUntil: 'networkidle' });
      const facts = await pageFacts(t.page);
      const axe = await runAxe(t.page);
      const row = {
        variant, path: p, status: t.state.status, lang: facts.lang, title: facts.title,
        axe, core: [...t.state.core], missing: facts.missing, js: [...t.state.errors], bigpipe: facts.bigpipe,
      };
      results.crawl.push(row);
      const ok = row.status === expected && !axe.length && !row.core.length && !row.missing.length && !row.js.length && !row.bigpipe;
      console.log(`${ok ? 'ok  ' : 'FAIL'} ${variant} ${p} ${row.status} lang=${row.lang} axe=${axe.length} core=${row.core.length} missing=${row.missing.length} js=${row.js.length}`);
      if (!ok) {
        results.failures = (results.failures || 0) + 1;
        for (const x of [...axe, ...row.missing, ...row.js]) console.log(`     ${x}`);
      }
      if (name && (variant === 'light' || ['front', 'recipe', 'article-es', 'front-es'].includes(name))) {
        await screenshot(t.page, variant === 'light' ? name : `${name}-${variant}`, `${p} (${variant})`);
      }
    }
    await t.context.close();
  }
}

async function journey(browser) {
  const step = (name, okay, detail) => {
    results.journey.push({ name, ok: okay, detail });
    console.log(`${okay ? 'ok  ' : 'FAIL'} journey ${name}${detail ? `: ${detail}` : ''}`);
    if (!okay) results.failures = (results.failures || 0) + 1;
  };
  // The phone menu.
  const m = await tab(browser, MOBILE);
  await m.page.goto(`${base}/`, { waitUntil: 'networkidle' });
  const toggle = m.page.locator('.d-nav-toggle');
  step('menu button shown on a phone', await toggle.isVisible());
  step('navigation hidden before the button', !(await m.page.locator('#d-nav').isVisible()));
  await toggle.click();
  step('navigation open after the button', await m.page.locator('#d-nav').isVisible());
  step('aria-expanded true', (await toggle.getAttribute('aria-expanded')) === 'true');
  await screenshot(m.page, 'menu-open-mobile', 'the phone menu, open');
  await m.page.keyboard.press('Escape');
  step('Escape closes the menu', !(await m.page.locator('#d-nav').isVisible()));
  await m.context.close();

  // A card to its recipe, then the language switcher.
  const d = await tab(browser, DESKTOP);
  await d.page.goto(`${base}/`, { waitUntil: 'networkidle' });
  const card = d.page.locator('.d-card .d-card__link').first();
  const cardTitle = (await card.textContent()).trim();
  await Promise.all([d.page.waitForNavigation({ waitUntil: 'networkidle' }), card.click()]);
  const h1 = (await d.page.locator('h1').first().textContent()).trim();
  step('a card opens its recipe', h1 === cardTitle, `${cardTitle} -> ${d.page.url()}`);
  const es = d.page.locator('a[hreflang="es"]').first();
  await Promise.all([d.page.waitForNavigation({ waitUntil: 'networkidle' }), es.click()]);
  const url = new URL(d.page.url());
  const lang = await d.page.evaluate(() => document.documentElement.lang);
  step('the switcher opens the Spanish translation', url.pathname.startsWith('/es/') && lang === 'es', url.pathname);
  const nav = await d.page.locator('#d-nav').innerText();
  step('the Spanish menu', /Recetas/.test(nav) && /Art.culos/.test(nav), nav.replace(/\s+/g, ' '));
  await screenshot(d.page, 'switched-to-spanish', 'after the language switcher: the Spanish recipe');
  await d.context.close();

  // The administrator: edit form, translations overview, a save.
  const a = await tab(browser, DESKTOP);
  try {
    await a.page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await a.page.fill('input[name="name"]', admin.name);
    await a.page.fill('input[name="pass"]', admin.pass);
    await Promise.all([a.page.waitForNavigation({ waitUntil: 'networkidle' }), a.page.click('#edit-submit')]);
    step('log in', /\/user\/\d+/.test(a.page.url()), a.page.url());
    const nidOf = async (u) => {
      await a.page.goto(base + u, { waitUntil: 'networkidle' });
      return a.page.evaluate(() => {
        const l = document.querySelector('link[rel="shortlink"]');
        const m = l && l.getAttribute('href').match(/\/node\/(\d+)$/);
        return m ? Number(m[1]) : null;
      });
    };
    const nid = await nidOf('/recipes/roasted-squash-soup');
    step('the recipe page names its node', Number.isInteger(nid), String(nid));
    await a.page.goto(`${base}/node/${nid}/edit`, { waitUntil: 'networkidle' });
    step('recipe edit form', a.state.status === 200 && (await a.page.locator('input[name="title[0][value]"]').count()) === 1, String(a.state.status));
    await screenshot(a.page, 'recipe-edit', 'the recipe edit form (rupal_admin)');
    await a.page.goto(`${base}/node/${nid}/translations`, { waitUntil: 'networkidle' });
    const overview = await a.page.locator('main').innerText();
    step('translations overview lists English and Spanish', a.state.status === 200 && /English/.test(overview) && /Spanish/.test(overview), String(a.state.status));
    await screenshot(a.page, 'recipe-translations', 'the translations overview of a recipe');
    // Save the About page with a new sentence; the public page shows it.
    const aboutNid = await nidOf('/about');
    await a.page.goto(`${base}/node/${aboutNid}/edit`, { waitUntil: 'networkidle' });
    await a.page.fill('input[name="title[0][value]"]', 'About Rupal Kitchen (edited)');
    await Promise.all([a.page.waitForNavigation({ waitUntil: 'networkidle' }), a.page.click('#edit-submit')]);
    await a.page.goto(`${base}/about`, { waitUntil: 'networkidle' });
    const title = (await a.page.locator('h1').first().textContent()).trim();
    step('a saved page shows its new title', title === 'About Rupal Kitchen (edited)', title);
    await a.page.goto(`${base}/es/acerca-de`, { waitUntil: 'networkidle' });
    const esTitle = (await a.page.locator('h1').first().textContent()).trim();
    step('its Spanish translation keeps its title', esTitle === 'Acerca de Rupal Kitchen', esTitle);
  } finally {
    await a.page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
    if (await a.page.locator('#edit-submit').count()) {
      await Promise.all([a.page.waitForNavigation({ waitUntil: 'networkidle' }), a.page.click('#edit-submit')]);
    }
    await a.context.close();
  }
}

// 256-color PNGs keep the repository small.
function quantize() {
  const files = shots.map((s) => path.join(out, s.file));
  const code = 'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n    Image.open(f).convert("RGB").quantize(256, method=Image.Quantize.MEDIANCUT).save(f, optimize=True)\n';
  try {
    execFileSync('python3', ['-c', code, ...files]);
  } catch (e) {
    console.error('quantize skipped (python3 with Pillow not found):', e.message);
  }
}

function readme() {
  const rows = (v) => results.crawl.filter((r) => r.variant === v);
  const count = (v, f) => rows(v).filter(f).length;
  const lines = ['# Rupal demo site (`demo_umami`, theme `rupal_demo`)', '',
    'Written by `scripts/screenshots-rupal-demo.js`: `rupal site:install demo_umami` on SQLite',
    '(`scripts/rupal-ui/demo-site.sh`), `rupal serve` without a docroot. Viewport 1280x800 or 390x844 at scale 1, 256 colors.', '',
    '| Variant | Pages | Expected status | axe A/AA violations | `/core/` requests | Missing templates | JS errors |',
    '|---|---|---|---|---|---|---|'];
  for (const v of ['light', 'mobile', 'dark']) {
    const ok = count(v, (r) => r.status === PAGES.find((p) => p[0] === r.path)[1]);
    lines.push(`| ${v} | ${rows(v).length} | ${ok}/${rows(v).length} | ${rows(v).reduce((n, r) => n + r.axe.length, 0)} | ${rows(v).reduce((n, r) => n + r.core.length, 0)} | ${rows(v).reduce((n, r) => n + r.missing.length, 0)} | ${rows(v).reduce((n, r) => n + r.js.length, 0)} |`);
  }
  lines.push('', `Journey: ${results.journey.filter((s) => s.ok).length}/${results.journey.length} steps passed.`, '');
  for (const s of results.journey) lines.push(`- ${s.ok ? 'ok' : 'FAIL'}: ${s.name}${s.detail ? ` (${s.detail.replace(/\|/g, '/')})` : ''}`);
  lines.push('', '| Screenshot | Page |', '|---|---|');
  for (const s of shots) lines.push(`| [${s.file}](${s.file}) | ${s.note} |`);
  fs.writeFileSync(path.join(out, 'README.md'), `${lines.join('\n')}\n`);
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  for (const f of fs.readdirSync(out)) if (f.endsWith('.png')) fs.unlinkSync(path.join(out, f));
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  try {
    if (!process.argv.includes('--journey-only')) await crawl(browser);
    await journey(browser);
  } finally {
    await browser.close();
  }
  quantize();
  fs.writeFileSync(path.join(out, 'results.json'), `${JSON.stringify(results, null, 1)}\n`);
  readme();
  console.log(`${results.failures || 0} failure(s); ${shots.length} screenshots in ${out}`);
  process.exit(results.failures ? 1 : 0);
})();
