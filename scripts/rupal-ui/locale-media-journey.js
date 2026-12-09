// The browser journey of the interface translation import/export forms and
// the media type form on Rupal's themes: on the demo site of scripts/rupal-ui/demo-site.sh,
// as admin, (1) a new media type: name, the source select's AJAX swap
// (htmx) of the source settings and field mapping, Save; (2) its edit form;
// (3) a `.po` upload into Spanish through the batch pages; (4) the export of
// Spanish as a download. Each step checks the status message (or the
// download), 0 JS errors, 0 requests below /core/ and no
// `<!-- rupal: no template for X -->` marker. Writes config and
// translations: scratch sites only.
//
//   node scripts/rupal-ui/locale-media-journey.js --url http://127.0.0.1:<port>
'use strict';
const { chromium } = require('playwright');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const PO = path.join(__dirname, '..', '..', 'parity', 'journeys', 'locale-media', 'es.po');

async function message(page) {
  return page.evaluate(() => Array.from(document.querySelectorAll('[role="status"], [role="alert"], .r-messages, .messages'))
    .map((m) => m.textContent.replace(/\s+/g, ' ').trim()).join(' | '));
}

async function markers(page) {
  return page.evaluate(() => {
    const out = [];
    const w = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
    while (w.nextNode()) if (/rupal: (no template for|placeholder failed)/.test(w.currentNode.nodeValue)) out.push(w.currentNode.nodeValue.trim());
    return out;
  });
}

async function main() {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, acceptDownloads: true });
  const page = await context.newPage();
  const errors = [];
  const core = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('request', (r) => { if (new URL(r.url()).pathname.startsWith('/core/')) core.push(r.url()); });
  const results = [];
  const check = async (name, ok, detail) => {
    const m = await markers(page);
    const pass = ok && m.length === 0 && errors.length === 0 && core.length === 0;
    results.push(pass);
    console.log(`${pass ? 'pass' : 'FAIL'} ${name}: ${detail}${m.length ? ` markers ${m}` : ''}${errors.length ? ` errors ${errors}` : ''}${core.length ? ` /core/ ${core}` : ''}`);
    errors.length = 0;
    core.length = 0;
  };
  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);

    // (1) A new media type through the AJAX source select.
    await page.goto(`${base}/admin/structure/media/add`, { waitUntil: 'networkidle' });
    await page.fill('input[name="label"]', 'Journey photo');
    await page.fill('input[name="id"]', 'journey_photo').catch(() => {});
    await page.selectOption('select[name="source"]', 'image');
    await page.waitForSelector('select[name="field_map[width]"]', { timeout: 15000 });
    const swapped = await page.locator('[name="source_configuration[source_field]"]').count();
    await check('source AJAX', swapped === 1, `source settings ${swapped}, field map shown`);
    await page.selectOption('select[name="field_map[name]"]', 'name');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('form #edit-submit')]);
    let m = await message(page);
    await check('media type add', /has been added/.test(m) && page.url().endsWith('/admin/structure/media'), `${page.url()} ${m}`);

    // (2) Its edit form.
    await page.goto(`${base}/admin/structure/media/manage/journey_photo`, { waitUntil: 'networkidle' });
    await page.fill('textarea[name="description"]', 'Photos of the journey.');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('form #edit-submit')]);
    m = await message(page);
    await check('media type edit', /has been updated/.test(m), m);

    // (3) A .po upload into Spanish (the batch pages refresh themselves).
    await page.goto(`${base}/admin/config/regional/translate/import`, { waitUntil: 'networkidle' });
    await page.setInputFiles('input[name="files[file]"]', PO);
    await page.selectOption('select[name="langcode"]', 'es');
    await page.click('form #edit-submit');
    await page.waitForURL(/\/admin\/config\/regional\/translate(\?|$)/, { timeout: 60000 });
    await page.waitForLoadState('networkidle');
    m = await message(page);
    await check('import', /translation file imported/.test(m), m);

    // (4) The export of Spanish: a download from the form submit.
    await page.goto(`${base}/admin/config/regional/translate/export`, { waitUntil: 'networkidle' });
    await page.selectOption('select[name="langcode"]', 'es');
    const [download] = await Promise.all([page.waitForEvent('download'), page.click('form #edit-submit')]);
    const file = await download.path();
    const text = require('fs').readFileSync(file, 'utf8');
    await check('export', download.suggestedFilename() === 'es.po' && /^# Spanish translation of /.test(text) && text.includes('msgstr "Iniciar sesión"'),
      `${download.suggestedFilename()} ${text.length} bytes`);
  } finally {
    await browser.close();
  }
  const passed = results.filter(Boolean).length;
  console.log(`${passed}/${results.length} passed`);
  process.exit(passed === results.length ? 0 : 1);
}

main().catch((e) => { console.error(e); process.exit(1); });
