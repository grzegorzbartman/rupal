// Browser check of the Field UI plugin settings AJAX: with JavaScript on,
// the gear button of a row of a display form (default: the article form display, row `title`) (`<field>_settings_edit`,
// `#ajax` callback `::multistepAjax`) replaces the table with the row's settings form; Cancel
// (AJAX) restores it. Nothing is saved (no config change).
//
// Usage (as root, from this folder): node fieldui_ajax.js <base url> <out dir> [field name] [display path]
// The session is closed through the logout confirm form in `finally`.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const base = process.argv[2];
const out = process.argv[3];
const field = process.argv[4] || 'title';
const display = process.argv[5] || '/admin/structure/types/manage/article/form-display';
fs.mkdirSync(out, { recursive: true });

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

async function ajax(page, name, action) {
  const [response] = await Promise.all([
    page.waitForResponse((r) => r.url().includes('ajax_form=1'), { timeout: 20000 }),
    action(),
  ]);
  const req = response.request();
  fs.writeFileSync(path.join(out, name + '.request.json'), JSON.stringify({
    method: req.method(),
    url: req.url().replace(base, ''),
    post: req.postData(),
    status: response.status(),
    contentType: response.headers()['content-type'],
    notImplemented: response.headers()['x-rupal-not-implemented-reason'] || '',
  }, null, 1));
  fs.writeFileSync(path.join(out, name + '.response.json'), await response.text());
  fs.appendFileSync(path.join(out, 'steps.txt'), `${name} ${response.status()} ${response.headers()['x-rupal-not-implemented-reason'] || ''}\n`);
  await page.waitForTimeout(1000);
}

(async () => {
  fs.writeFileSync(path.join(out, 'steps.txt'), '');
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const context = await browser.newContext();
  const page = await context.newPage();
  page.on('dialog', (d) => { fs.appendFileSync(path.join(out, 'steps.txt'), 'alert: ' + d.message().slice(0, 300) + '\n'); d.dismiss().catch(() => {}); });
  await page.goto(base + '/user/login');
  await page.fill('#edit-name', 'admin');
  await page.fill('#edit-pass', 'admin');
  await submit(page, '#edit-submit');
  await settle(page);
  fs.appendFileSync(path.join(out, 'sessions.txt'), (await context.cookies()).map((c) => c.name + '=' + c.value).join('\n') + '\n');
  try {
    await page.goto(base + display);
    await settle(page);
    await ajax(page, '01-edit', () => page.click(`input[name="${field}_settings_edit"]`));
    const form = await page.$eval('#field-display-overview-wrapper', (e) => e.outerHTML).catch(() => '');
    fs.writeFileSync(path.join(out, '01-edit.table.html'), form);
    const cancel = await page.$(`input[name="${field}_plugin_settings_cancel"]`);
    fs.appendFileSync(path.join(out, 'steps.txt'), `settings form shown: ${!!cancel}\n`);
    if (cancel) {
      await ajax(page, '02-cancel', () => page.click(`input[name="${field}_plugin_settings_cancel"]`));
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
