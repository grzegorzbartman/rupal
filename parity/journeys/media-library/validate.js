// The media library widget's validateItems() error in a browser on the media scratch site.
//
//   node validate.js <side> <base> <out dir> <media id>
//
// As admin on /node/add/article: the widget's hidden selection gets
// <media id> (a media item of a type the field does not allow, e.g. an
// `audio` item: see the README of this directory) and the hidden "Update
// widget" button is pressed the way the opener's response does it after
// "Insert selected" (getSelectionResponse()'s commands). Writes the AJAX response <side>-invalid.json (the
// widget with the error) and <side>-steps.json. Compare with
// `compare.py <out> invalid`. Logs out in `finally`.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const [side, base, out, mediaId] = process.argv.slice(2);
const HOST = process.env.JOURNEY_HOST || 'media-scratch';
const SITE = `http://${HOST}:${new URL(base).port || '80'}`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({
    args: ['--no-proxy-server', `--host-resolver-rules=MAP ${HOST} 127.0.0.1`],
  });
  const page = await (await browser.newContext()).newPage();
  const steps = [];
  let loggedIn = false;
  try {
    await page.goto(`${SITE}/user/login`);
    await page.fill('#edit-name', 'admin');
    await page.fill('#edit-pass', 'admin');
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    loggedIn = true;
    steps.push(['login', page.url().replace(SITE, '')]);
    await page.goto(`${SITE}/node/add/article`);
    steps.push(['node add', await page.title()]);
    const resp = page.waitForResponse(
      (r) => r.url().includes('/node/add/article') && r.url().includes('_wrapper_format=drupal_ajax'),
      { timeout: 30000 },
    );
    await page.evaluate((id) => {
      // MediaLibraryFieldWidgetOpener::getSelectionResponse(): `val` on
      // the widget value, `trigger('mousedown')` on the update button.
      const $ = window.jQuery;
      $('[data-media-library-widget-value="field_media"]').val(id);
      $('[data-media-library-widget-update="field_media"]').trigger('mousedown');
    }, mediaId);
    const r = await resp;
    steps.push(['invalid', r.status()]);
    fs.writeFileSync(path.join(out, `${side}-invalid.json`), await r.text());
    await page.waitForSelector('#field_media-media-library-wrapper [role="alert"], #field_media-media-library-wrapper .messages--error, #field_media-media-library-wrapper .form-item--error-message', { timeout: 15000 }).catch(() => {});
    steps.push(['error shown', await page.locator('#field_media-media-library-wrapper').innerText().catch(() => '')]);
  } catch (e) {
    steps.push(['error', String(e).split('\n')[0]]);
  } finally {
    fs.writeFileSync(path.join(out, `${side}-steps.json`), JSON.stringify(steps, null, 1));
    if (loggedIn) {
      try {
        await page.goto(`${SITE}/user/logout/confirm`);
        await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
      } catch (e) {
        console.error(`logout failed: ${e}`);
      }
    }
    await browser.close();
  }
  console.log(JSON.stringify(steps));
})();
