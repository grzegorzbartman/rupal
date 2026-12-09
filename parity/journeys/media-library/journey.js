// The media library widget in a browser (docs/guides/modules/media_library.md) on the media scratch site
// (parity/journeys/media/scratch.sh up).
//
//   node journey.js <side> <base> <out dir>
//
// side: php or rupal. base: the PHP web container (http://127.0.0.1:<port of
// 80/tcp of `docker port ddev-rupal-ref-web`) or the Rupal server
// (http://127.0.0.1:<port>). The browser opens http://media-scratch:<port>,
// with the host name mapped to 127.0.0.1.
//
// As admin, on /node/add/article: title "ML journey <side>", "Add media"
// (openMediaLibrary: the modal dialog), check media 2 in the grid, "Insert
// selected" (the AJAX POST of the views form to /media-library), the
// mousedown on the hidden "Update widget" button that it triggers
// (updateWidget: the rebuilt widget), "Save". Writes <out>/<side>-open.json,
// <side>-insert.json, <side>-update.json (the three AJAX responses),
// <side>-steps.json (with the new node path) and <side>-ajax.json. Compare
// with compare.py (responses, then the database rows of the two nodes).
// Logs out through /user/logout/confirm in `finally`.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const [side, base, out] = process.argv.slice(2);
const HOST = process.env.JOURNEY_HOST || 'media-scratch';
const SITE = `http://${HOST}:${new URL(base).port || '80'}`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  // The site's host name resolves to the server of <base> (its port stays
  // in the Host header: PHP's sites.php lookup tries `<port>.<host>`, then
  // `<host>`).
  const browser = await chromium.launch({
    args: ['--no-proxy-server', `--host-resolver-rules=MAP ${HOST} 127.0.0.1`],
  });
  const context = await browser.newContext();
  const page = await context.newPage();
  const steps = [];
  const ajax = [];
  page.on('response', async (resp) => {
    if (!resp.url().includes('_wrapper_format=drupal_ajax')) return;
    let body = '';
    try {
      body = await resp.text();
    } catch (e) {
      body = '';
    }
    ajax.push({ url: resp.url().replace(SITE, ''), status: resp.status(), body });
  });
  const ajaxPost = (part) => page.waitForResponse(
    (r) => r.url().includes(part) && r.url().includes('_wrapper_format=drupal_ajax') && r.request().method() === 'POST',
    { timeout: 20000 },
  );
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
    await page.fill('#edit-title-0-value', `ML journey ${side}`);
    const open = ajaxPost('/node/add/article');
    await page.click('[name="field_media-media-library-open-button"]');
    const openResp = await open;
    steps.push(['open', openResp.status()]);
    fs.writeFileSync(path.join(out, `${side}-open.json`), await openResp.text());
    await page.waitForSelector('.media-library-widget-modal #media-library-wrapper', { timeout: 15000 });
    steps.push(['dialog', await page.locator('.media-library-widget-modal .ui-dialog-title').innerText()]);

    await page.check('.media-library-widget-modal input[name="media_library_select_form[2]"]');
    steps.push(['selection', await page.inputValue('#media-library-modal-selection')]);
    const insert = ajaxPost('/media-library?');
    const update = ajaxPost('/node/add/article');
    await page.click('.media-library-widget-modal .ui-dialog-buttonpane button:has-text("Insert selected")');
    const insertResp = await insert;
    steps.push(['insert', insertResp.status()]);
    fs.writeFileSync(path.join(out, `${side}-insert.json`), await insertResp.text());
    const updateResp = await update;
    steps.push(['update widget', updateResp.status()]);
    fs.writeFileSync(path.join(out, `${side}-update.json`), await updateResp.text());
    await page.waitForSelector('#field_media-media-library-wrapper [data-media-library-item-delta="0"]', { timeout: 15000 });
    steps.push(['selected items', await page.locator('#field_media-media-library-wrapper .js-media-library-item').count()]);

    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    steps.push(['saved', page.url().replace(SITE, '')]);
    steps.push(['message', (await page.locator('[data-drupal-messages] ').first().innerText().catch(() => '')).trim()]);
  } catch (e) {
    steps.push(['error', String(e).split('\n')[0]]);
  } finally {
    fs.writeFileSync(path.join(out, `${side}-steps.json`), JSON.stringify(steps, null, 1));
    fs.writeFileSync(path.join(out, `${side}-ajax.json`), JSON.stringify(ajax, null, 1));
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
