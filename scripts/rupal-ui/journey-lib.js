// Shared parts of the admin journeys of the phase 13 exit
// (scripts/rupal-ui/*-journey.js, run together by scripts/rupal-ui/journeys.sh).
//
// A journey is a user task through the UI on a Rupal scratch site (default
// build, Rupal's themes): open a form, fill it, submit, then check the
// result on the page and in the rows or config (`rupal sql:query`,
// `rupal config:get` on the same site). Every page a step lands on is
// audited: HTTP status, X-Rupal-Not-Implemented, `<!-- rupal: no template
// for X -->` and `<!-- rupal: placeholder failed -->` markers, BigPipe
// placeholders left, JS errors, requests below /core/, axe-core WCAG 2.x A/AA
// at 1280x800 and at 390x844, horizontal overflow at both widths.
//
//   const { journey } = require('./journey-lib');
//   journey('image styles', async (j) => {
//     await j.open('/admin/config/media/image-styles/add');
//     await j.fill({ label: 'Journey' });
//     await j.submit();
//     await j.step('style added', j.message().includes('was created'));
//   });
//
// Command line of every journey:
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/<group>-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
// Prints one line per step and "<name>: n/n steps passed, axe violations N";
// exit status 1 when a step fails. Writes config and content: scratch sites
// only (scripts/rupal-ui/site.sh, demo-site.sh).
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const { execFileSync } = require('child_process');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}

function axeSource() {
  const candidates = [];
  if (process.env.AXE_CORE) candidates.push(process.env.AXE_CORE);
  try {
    candidates.push(require.resolve('axe-core/axe.min.js'));
  } catch (e) {
    // not installed next to the script
  }
  for (const c of candidates) if (c && fs.existsSync(c)) return fs.readFileSync(c, 'utf8');
  throw new Error('axe-core not found: set AXE_CORE=<path to axe.min.js>');
}

const AXE_TAGS = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'];

function journey(name, body) {
  const base = arg('url', 'http://127.0.0.1:8097');
  const bin = arg('rupal', '');
  const settings = arg('settings', '');
  if (!bin || !settings) {
    console.error(`usage: node <journey>.js --url <base> --rupal <binary> --settings <settings.toml>`);
    process.exit(2);
  }
  const AXE = axeSource();
  (async () => {
    const browser = await chromium.launch({ args: ['--no-proxy-server'] });
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
    const page = await ctx.newPage();
    const errors = [];
    const core = new Set();
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
    page.on('request', (r) => {
      const u = new URL(r.url());
      if (u.pathname.startsWith('/core/')) core.add(u.pathname);
    });
    let lastResponse = null;
    page.on('response', (r) => {
      if (r.request().isNavigationRequest() && r.request().frame() === page.mainFrame()) lastResponse = r;
    });
    const results = [];
    let axeTotal = 0;

    const rupal = (...args) => execFileSync(bin, ['--settings', settings, ...args], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
    const j = {
      page,
      base,
      rupal,
      // Rows as arrays of strings.
      sql(query) {
        return rupal('sql:query', query).split('\n').filter((l) => l !== '').map((l) => l.split('\t'));
      },
      // The first column of the first row, or null.
      one(query) {
        const rows = j.sql(query);
        return rows.length ? rows[0][0] : null;
      },
      // A config object as JSON, or null when it does not exist.
      config(cname) {
        try {
          return JSON.parse(execFileSync(bin, ['--settings', settings, 'config:get', cname], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }));
        } catch (e) {
          return null;
        }
      },
      async open(url) {
        const resp = await page.goto(base + url, { waitUntil: 'networkidle' });
        lastResponse = resp;
        return resp;
      },
      // Fills fields by name: text inputs and textareas take strings,
      // selects take an option value, checkboxes take true/false.
      async fill(values, scope = 'form') {
        for (const [field, value] of Object.entries(values)) {
          const loc = page.locator(`${scope} [name="${field}"]`).first();
          const tag = await loc.evaluate((el) => `${el.tagName.toLowerCase()}:${el.type || ''}`);
          if (tag.startsWith('select')) await loc.selectOption(String(value));
          else if (tag === 'input:checkbox' || tag === 'input:radio') {
            if (value) await loc.check(); else await loc.uncheck();
          } else await loc.fill(String(value));
        }
      },
      // Clicks a submit button (by its visible value/text, or a selector)
      // and waits for the page that answers.
      async submit(button) {
        let loc;
        if (!button) loc = page.locator('form #edit-submit, form [type="submit"].button--primary, form [type="submit"].r-button--primary').first();
        else if (/^[#.[]|^form |^input|^button/.test(button)) loc = page.locator(button).first();
        else loc = page.locator(`form input[type="submit"][value="${button}"], form button[type="submit"]:text-is("${button}")`).first();
        await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle', timeout: 60000 }), loc.click()]);
        await page.waitForLoadState('networkidle');
      },
      // The status, warning and error messages of the page as one string.
      async message() {
        return page.evaluate(() => Array.from(document.querySelectorAll('[role="status"], [role="alert"], .r-messages, .messages'))
          .map((m) => m.textContent.replace(/\s+/g, ' ').trim()).filter((t, i, a) => t && a.indexOf(t) === i).join(' | '));
      },
      async text(selector = 'main') {
        return page.evaluate((sel) => {
          const n = document.querySelector(sel) || document.body;
          return n.textContent.replace(/\s+/g, ' ').trim();
        }, selector);
      },
      // The path of the page without a language prefix (`/en/...` on a
      // multilingual site).
      path() {
        return new URL(page.url()).pathname.replace(/^\/[a-z]{2}(?=\/)/, '');
      },
      // One step of the journey: `ok` is the task check; the page the step
      // stands on is audited too (unless `audit: false`, for a step with no
      // new page).
      async step(label, ok, detail = '', opts = {}) {
        const issues = [];
        if (opts.audit !== false) {
          const status = lastResponse ? lastResponse.status() : 0;
          const ni = lastResponse ? lastResponse.headers()['x-rupal-not-implemented'] : '';
          if (status && status !== (opts.status || 200)) issues.push(`status ${status}`);
          if (ni) issues.push(`501 ${ni}`);
          const facts = await page.evaluate(() => {
            const markers = [];
            const w = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
            while (w.nextNode()) {
              const m = w.currentNode.nodeValue.match(/rupal: (no template for \S+|placeholder failed)/);
              if (m) markers.push(m[1]);
            }
            return {
              markers: [...new Set(markers)],
              left: document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length,
              overflow: document.documentElement.scrollWidth - window.innerWidth,
            };
          });
          if (facts.markers.length) issues.push(`markers ${facts.markers.join(',')}`);
          if (facts.left) issues.push(`placeholders left ${facts.left}`);
          if (facts.overflow > 0) issues.push(`overflow ${facts.overflow}px at 1280`);
          const v1280 = await j.axe();
          await page.setViewportSize({ width: 390, height: 844 });
          await page.waitForTimeout(150);
          const phoneOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
          const v390 = await j.axe();
          await page.setViewportSize({ width: 1280, height: 800 });
          await page.waitForTimeout(100);
          if (phoneOverflow > 0) issues.push(`overflow ${phoneOverflow}px at 390`);
          const count = v1280.length + v390.length;
          axeTotal += count;
          for (const v of v1280) issues.push(`axe 1280 ${v.id}:${v.nodes} ${v.targets.join(' | ')}`);
          for (const v of v390) issues.push(`axe 390 ${v.id}:${v.nodes} ${v.targets.join(' | ')}`);
        }
        if (errors.length) issues.push(`js ${errors.join('; ').slice(0, 300)}`);
        if (core.size) issues.push(`/core/ ${[...core].join(',')}`);
        errors.length = 0;
        core.clear();
        const pass = !!ok && issues.length === 0;
        results.push(pass);
        console.log(`${pass ? 'pass' : 'FAIL'} ${label}${detail ? `: ${String(detail).slice(0, 200)}` : ''}${issues.length ? `\n     ${issues.join('\n     ')}` : ''}`);
        return pass;
      },
      async axe() {
        await page.addScriptTag({ content: AXE });
        return page.evaluate(async (tags) => {
          // eslint-disable-next-line no-undef
          const r = await axe.run(document, { runOnly: { type: 'tag', values: tags } });
          return r.violations.map((v) => ({ id: v.id, nodes: v.nodes.length, targets: v.nodes.slice(0, 2).map((n) => n.target.join(' ')) }));
        }, AXE_TAGS);
      },
    };

    let crashed = null;
    try {
      await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
      await page.fill('input[name="name"]', 'admin');
      await page.fill('input[name="pass"]', 'admin');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('form input[type="submit"]#edit-submit, form [type="submit"]')]);
      await body(j);
    } catch (e) {
      crashed = e;
      results.push(false);
      console.log(`FAIL ${name} stopped: ${e.message.split('\n')[0]} (at ${page.url()})`);
    } finally {
      try {
        await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
        const confirm = page.locator('form #edit-submit');
        if (await confirm.count()) await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), confirm.click()]);
      } catch (e) {
        // the server may be gone
      }
      await browser.close();
    }
    const passed = results.filter(Boolean).length;
    console.log(`${name}: ${passed}/${results.length} steps passed, axe violations ${axeTotal}`);
    if (crashed && process.env.JOURNEY_DEBUG) console.error(crashed);
    process.exit(passed === results.length && !crashed ? 0 : 1);
  })().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}

module.exports = { journey, arg };
