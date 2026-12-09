// Browser check of the dialog main content renderers: with JavaScript
// on, `use-ajax` links with `data-dialog-type` load their page as an AJAX response
// (`_wrapper_format=drupal_modal` / `drupal_dialog`) and open it in a dialog.
//
// Usage (as root, from this folder): node dialog.js <base url> <out dir>
// For each case: open the page, click the link, keep the AJAX request (fields) and the
// response, wait for the dialog, keep its HTML, close it with Escape. Nothing is submitted.
// The session is closed through the logout confirm form in `finally`.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const base = process.argv[2];
const out = process.argv[3];
fs.mkdirSync(out, { recursive: true });

const CASES = [
  ['node-delete', '/node/1/edit', '#edit-delete'],
  ['block-place', '/admin/structure/block', '#edit-blocks-region-header-title'],
];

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

(async () => {
  fs.writeFileSync(path.join(out, 'steps.txt'), '');
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const context = await browser.newContext();
  const page = await context.newPage();
  const errors = [];
  page.on('dialog', (d) => { errors.push('alert: ' + d.message()); d.dismiss().catch(() => {}); });
  await page.goto(base + '/user/login');
  await page.fill('#edit-name', 'admin');
  await page.fill('#edit-pass', 'admin');
  await submit(page, '#edit-submit');
  await settle(page);
  fs.appendFileSync(path.join(out, 'sessions.txt'), (await context.cookies()).map((c) => c.name + '=' + c.value).join('\n') + '\n');
  try {
    for (const [name, url, selector] of CASES) {
      await page.goto(base + url);
      await settle(page);
      const [response] = await Promise.all([
        page.waitForResponse((r) => r.url().includes('_wrapper_format=drupal_'), { timeout: 20000 }),
        page.click(selector),
      ]);
      const req = response.request();
      const body = await response.text();
      fs.writeFileSync(path.join(out, name + '.request.json'), JSON.stringify({
        method: req.method(),
        url: req.url().replace(base, ''),
        post: req.postData(),
        status: response.status(),
        contentType: response.headers()['content-type'],
        notImplemented: response.headers()['x-rupal-not-implemented-reason'] || '',
      }, null, 1));
      fs.writeFileSync(path.join(out, name + '.response.json'), body);
      let opened = 'no dialog';
      try {
        await page.waitForSelector('.ui-dialog .ui-dialog-content', { timeout: 10000 });
        await page.waitForTimeout(500);
        const html = await page.$eval('.ui-dialog', (e) => e.outerHTML);
        fs.writeFileSync(path.join(out, name + '.dialog.html'), html);
        opened = 'dialog open: ' + (await page.$eval('.ui-dialog-title', (e) => e.textContent));
        await page.keyboard.press('Escape');
        await page.waitForTimeout(300);
      } catch (e) {
        opened = 'no dialog: ' + e.message.split('\n')[0];
      }
      fs.appendFileSync(path.join(out, 'steps.txt'), `${name} ${response.status()} ${opened} ${errors.join(' | ')}\n`);
      errors.length = 0;
    }
  } catch (e) {
    console.error('step failed:', e);
    process.exitCode = 1;
  } finally {
    await page.waitForLoadState('load').catch(() => {});
    await settle(page).catch(() => {});
    await page.goto(base + '/user/logout/confirm');
    await settle(page);
    if (await page.$('#edit-submit')) await submit(page, '#edit-submit');
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
