// Browser journey for file uploads: the user picture of admin on
// /user/1/edit, submitted by Chromium as multipart/form-data.
//
// Usage (as root, from this folder, `rupal serve` running for the Rupal side):
//   node journey.js <base url> <out dir> <after fid>
// Part 1 (JavaScript off, so the browser posts the whole form: no AJAX upload button):
//   upload upl-picture.png and Save; open the edit form again (file link, Remove button,
//   preview with the image style URL); Remove (form rebuild); Save.
// Part 2 (JavaScript on): change admin's time zone to Europe/Berlin and Save, then to UTC
//   and Save (the form is multipart because of the picture field).
// Row dumps after each step come from rows.py. The session is closed through the logout
// confirm form in `finally`.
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

function main(html) {
  const m = html.match(/<main\b[\s\S]*?<\/main>/);
  return (m ? m[0] : html)
    .replace(/name="form_build_id" value="[^"]*"/g, 'name="form_build_id" value="X"')
    .replace(/data-drupal-selector="form-[a-z0-9-]+"/g, 'data-drupal-selector="form-X"')
    .replace(/name="form_token" value="[^"]*"/g, 'name="form_token" value="X"');
}

async function save(page, name, response) {
  const html = await page.content();
  const body = response ? await response.text().catch(() => html) : html;
  fs.writeFileSync(path.join(out, `${name}.html`), body);
  fs.writeFileSync(path.join(out, `${name}.main.html`), main(body));
  const status = response ? response.status() : 'none';
  const ni = response ? response.headers()['x-rupal-not-implemented-reason'] || '' : '';
  fs.appendFileSync(path.join(out, 'steps.txt'), `${name} ${status} ${page.url().replace(base, '')} ${ni}\n`);
}

async function submit(page, selector) {
  const [response] = await Promise.all([
    page.waitForNavigation({ waitUntil: 'load' }),
    page.click(selector),
  ]);
  return response;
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

// BigPipe's <noscript> refresh sends a browser without JavaScript to /big_pipe/no-js once
// (the cookie big_pipe_nojs); wait until the page stays.
async function settle(page) {
  for (let i = 0; i < 10; i++) {
    const url = page.url();
    await page.waitForTimeout(500);
    await page.waitForLoadState('load');
    if (page.url() === url) return;
  }
}

async function logout(page) {
  await settle(page);
  await page.goto(base + '/user/logout/confirm');
  await settle(page);
  if (await page.$('#edit-submit')) await submit(page, '#edit-submit');
}

(async () => {
  fs.writeFileSync(path.join(out, 'steps.txt'), '');
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  try {
    // Part 1: no JavaScript.
    let context = await browser.newContext({ javaScriptEnabled: false });
    // What BigPipe's /big_pipe/no-js route sets for a browser without JavaScript: without it the
    // <noscript> refresh of the first BigPipe page navigates away while the page is read.
    await context.addCookies([{ name: 'big_pipe_nojs', value: '1', url: base + '/' }]);
    let page = await context.newPage();
    await login(page);
    try {
      // Visit once so that BigPipe's no-js cookie is set before the captured requests.
      await page.goto(base + '/user/1');
      await settle(page);
      let r = await page.goto(base + '/user/1/edit');
      await save(page, '01-edit-empty', r);
      await page.setInputFiles('#edit-user-picture-0-upload', path.join(__dirname, 'upl-picture.png'));
      r = await submit(page, '#edit-submit');
      await save(page, '02-saved-with-file', r);
      rows('02', ['files', afterFid, '1']);
      r = await page.goto(base + '/user/1/edit');
      await save(page, '03-edit-with-file', r);
      const preview = await page.$eval('.image-preview img, img.image-style-thumbnail', (e) => e.getAttribute('src')).catch(() => null);
      const link = await page.$eval('.file--image a, span.file a, span.r-file a', (e) => e.getAttribute('href')).catch(() => null);
      fs.writeFileSync(path.join(out, 'urls.json'), JSON.stringify({ preview, link }, null, 1));
      r = await submit(page, 'input[name="user_picture_0_remove_button"]');
      await save(page, '04-removed-rebuild', r);
      rows('04', ['files', afterFid, '1']);
      r = await submit(page, '#edit-submit');
      await save(page, '05-saved-without-file', r);
      rows('05', ['files', afterFid, '1']);
    } catch (e) {
      console.error('step failed:', e);
      process.exitCode = 1;
    } finally {
      await page.waitForLoadState('load').catch(() => {});
      await logout(page);
      await context.close();
    }
    // Part 2: JavaScript on, time zone change.
    context = await browser.newContext();
    page = await context.newPage();
    await login(page);
    try {
      let r = await page.goto(base + '/user/1/edit');
      await page.selectOption('#edit-timezone--2, select[name="timezone"]', 'Europe/Berlin');
      r = await submit(page, '#edit-submit');
      await save(page, '06-timezone-berlin', r);
      rows('06', ['users', '1']);
      r = await page.goto(base + '/user/1/edit');
      await page.selectOption('select[name="timezone"]', 'UTC');
      r = await submit(page, '#edit-submit');
      await save(page, '07-timezone-utc', r);
      rows('07', ['users', '1']);
    } catch (e) {
      console.error('step failed:', e);
      process.exitCode = 1;
    } finally {
      await page.waitForLoadState('load').catch(() => {});
      await logout(page);
      await context.close();
    }
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
