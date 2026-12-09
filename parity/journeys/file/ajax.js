// Browser journey for the AJAX file upload: the user picture of admin
// on /user/1/edit with JavaScript ON. Chromium's file.js uploads the picture as soon as the
// file is chosen (the hidden "Upload" button, `?ajax_form=1&_wrapper_format=drupal_ajax`) and
// the AJAX response replaces the widget with the preview; Remove is an AJAX request too.
//
// Usage (as root, from this folder, `rupal serve` running for the Rupal side):
//   node ajax.js <base url> <out dir> <after fid>
// Steps: open the edit form (drupalSettings.ajax, ajaxTrustedUrl); choose upl-picture.png
// (AJAX upload: request fields, response commands); the preview must appear without a page
// load; Save; open the form again; Remove (AJAX); Save. Row dumps after the saves (rows.py).
// The session is closed through the logout confirm form in `finally`.
'use strict';
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const base = process.argv[2];
const out = process.argv[3];
const afterFid = process.argv[4];
fs.mkdirSync(out, { recursive: true });

function rows(name, args) {
  const json = execFileSync('python3', ['-I', path.join(__dirname, 'rows.py'), ...args]);
  fs.writeFileSync(path.join(out, `rows-${name}.json`), json);
}

function log(line) {
  fs.appendFileSync(path.join(out, 'steps.txt'), line + '\n');
}

// The fields of a multipart body (file contents replaced by their size).
function fields(buf, contentType) {
  const m = /boundary=(.+)$/.exec(contentType || '');
  if (!buf || !m) return null;
  const parts = buf.toString('latin1').split('--' + m[1]);
  const outFields = [];
  for (const p of parts) {
    const i = p.indexOf('\r\n\r\n');
    if (i < 0) continue;
    const head = p.slice(0, i);
    const body = p.slice(i + 4, p.length - 2);
    const name = /name="([^"]*)"/.exec(head);
    const file = /filename="([^"]*)"/.exec(head);
    if (!name) continue;
    outFields.push([name[1], file ? `<file ${file[1]} ${body.length} bytes>` : body]);
  }
  return outFields;
}

async function submit(page, selector) {
  const [response] = await Promise.all([
    page.waitForNavigation({ waitUntil: 'load' }),
    page.click(selector),
  ]);
  return response;
}

async function settle(page) {
  for (let i = 0; i < 10; i++) {
    const url = page.url();
    await page.waitForTimeout(500);
    await page.waitForLoadState('load');
    if (page.url() === url) return;
  }
}

async function login(page) {
  await page.goto(base + '/user/login');
  await page.fill('#edit-name', 'admin');
  await page.fill('#edit-pass', 'admin');
  await submit(page, '#edit-submit');
  await settle(page);
  const cookies = await page.context().cookies();
  fs.appendFileSync(path.join(out, 'sessions.txt'), cookies.map((c) => c.name + '=' + c.value).join('\n') + '\n');
}

async function logout(page) {
  await settle(page);
  await page.goto(base + '/user/logout/confirm');
  await settle(page);
  if (await page.$('#edit-submit')) await submit(page, '#edit-submit');
}

// Waits for the AJAX request that `action` starts and writes its fields and response.
async function ajax(page, name, action) {
  const [response] = await Promise.all([
    page.waitForResponse((r) => r.url().includes('ajax_form=1'), { timeout: 20000 }),
    action(),
  ]);
  const req = response.request();
  const body = await response.text();
  fs.writeFileSync(path.join(out, `${name}.request.json`), JSON.stringify({
    method: req.method(),
    url: req.url().replace(base, ''),
    accept: req.headers()['accept'],
    fields: fields(req.postDataBuffer(), req.headers()['content-type']),
    headers: Object.fromEntries(Object.entries(response.headers()).filter(([k]) =>
      !['date', 'set-cookie', 'x-drupal-cache', 'server', 'content-length', 'expires'].includes(k)).sort()),
  }, null, 1));
  fs.writeFileSync(path.join(out, `${name}.response.json`), body);
  let pretty = body;
  try { pretty = JSON.stringify(JSON.parse(body), null, 1); } catch (e) { /* not JSON */ }
  fs.writeFileSync(path.join(out, `${name}.response.pretty.json`), pretty);
  log(`${name} ${response.status()} ${response.headers()['content-type']} ${response.headers()['x-rupal-not-implemented-reason'] || ''}`);
  return response;
}

async function settings(page, name) {
  const s = await page.evaluate(() => ({
    ajax: window.drupalSettings && window.drupalSettings.ajax,
    ajaxTrustedUrl: window.drupalSettings && window.drupalSettings.ajaxTrustedUrl,
    ajaxPageState: window.drupalSettings && window.drupalSettings.ajaxPageState,
  }));
  fs.writeFileSync(path.join(out, `${name}.settings.json`), JSON.stringify(s, null, 1));
}

async function widget(page, name) {
  const html = await page.$eval('#edit-user-picture-wrapper, [data-drupal-selector="edit-user-picture-wrapper"]',
    (e) => e.outerHTML).catch(() => '');
  fs.writeFileSync(path.join(out, `${name}.widget.html`), html);
}

(async () => {
  fs.writeFileSync(path.join(out, 'steps.txt'), '');
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const context = await browser.newContext();
  const page = await context.newPage();
  const navigations = [];
  page.on('framenavigated', (f) => { if (f === page.mainFrame()) navigations.push(f.url().replace(base, '')); });
  await login(page);
  try {
    let r = await page.goto(base + '/user/1/edit');
    fs.writeFileSync(path.join(out, '01-edit.html'), await r.text());
    await settle(page);
    await settings(page, '01-edit');
    await widget(page, '01-edit');
    const before = navigations.length;
    await ajax(page, '02-upload', () =>
      page.setInputFiles('#edit-user-picture-0-upload', path.join(__dirname, 'upl-picture.png')));
    await page.waitForSelector('.image-preview img, img.image-style-thumbnail', { timeout: 20000 });
    await page.waitForTimeout(500);
    log(`02-upload page loads during upload: ${navigations.length - before}`);
    await widget(page, '02-upload');
    await settings(page, '02-upload');
    rows('02', ['files', afterFid, '1']);
    r = await submit(page, '#edit-submit');
    log(`03-save ${r.status()} ${page.url().replace(base, '')}`);
    rows('03', ['files', afterFid, '1']);
    r = await page.goto(base + '/user/1/edit');
    fs.writeFileSync(path.join(out, '04-edit-with-file.html'), await r.text());
    await settle(page);
    await widget(page, '04-edit-with-file');
    const before2 = navigations.length;
    await ajax(page, '05-remove', () => page.click('input[name="user_picture_0_remove_button"]'));
    await page.waitForSelector('input[name="files[user_picture_0]"]', { timeout: 20000 });
    await page.waitForTimeout(500);
    log(`05-remove page loads during remove: ${navigations.length - before2}`);
    await widget(page, '05-remove');
    rows('05', ['files', afterFid, '1']);
    r = await submit(page, '#edit-submit');
    log(`06-save ${r.status()} ${page.url().replace(base, '')}`);
    rows('06', ['files', afterFid, '1']);
  } catch (e) {
    console.error('step failed:', e);
    process.exitCode = 1;
  } finally {
    await page.waitForLoadState('load').catch(() => {});
    await logout(page);
    await context.close();
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
