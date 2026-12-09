// The media library view's AJAX inside the dialog on the media scratch site.
//
//   node views.js <side> <base> <out dir>
//
// As admin on /node/add/article: "Add media" (openMediaLibrary), then
// "Apply filters" of the exposed form with the name `pixel` and the sort
// "Name (A-Z)" (views/ajax: the view replaced), then the "Table" display
// link (the `widget_table` page display with `drupal_ajax`: the view of
// the dialog), then
// "Apply filters" of the table display with the name `Red`. Writes the AJAX
// responses <side>-{open,filter,table,tablefilter}.json and
// <side>-steps.json. Compare with `compare.py <out> open filter table
// tablefilter`. Logs out in `finally`.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const [side, base, out] = process.argv.slice(2);
const HOST = process.env.JOURNEY_HOST || 'media-scratch';
const SITE = `http://${HOST}:${new URL(base).port || '80'}`;

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({
    args: ['--no-proxy-server', `--host-resolver-rules=MAP ${HOST} 127.0.0.1`],
  });
  const page = await (await browser.newContext()).newPage();
  const steps = [];
  const ajaxResp = (part) => page.waitForResponse(
    (r) => r.url().includes(part) && r.url().includes('_wrapper_format=drupal_ajax'),
    { timeout: 30000 },
  );
  const save = async (name, resp) => {
    const r = await resp;
    steps.push([name, r.status()]);
    fs.writeFileSync(path.join(out, `${side}-${name}.json`), await r.text());
    return r;
  };
  const modal = '.media-library-widget-modal';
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
    const open = ajaxResp('/node/add/article');
    await page.click('[name="field_media-media-library-open-button"]');
    await save('open', open);
    await page.waitForSelector(`${modal} #media-library-wrapper`, { timeout: 15000 });

    await page.fill(`${modal} input[name="name"]`, 'pixel');
    await page.selectOption(`${modal} select[name="sort_by"]`, 'name');
    const filter = ajaxResp('/views/ajax');
    await page.click(`${modal} .views-exposed-form input[type="submit"]`);
    await save('filter', filter);
    await page.waitForTimeout(500);
    steps.push(['items', await page.locator(`${modal} .js-media-library-item`).count()]);

    const table = ajaxResp('/admin/content/media-widget-table/');
    await page.click(`${modal} a.views-display-link-widget_table`);
    await save('table', table);
    await page.waitForSelector(`${modal} table`, { timeout: 15000 });

    await page.fill(`${modal} input[name="name"]`, 'Red');
    const tablefilter = ajaxResp('/views/ajax');
    await page.click(`${modal} .views-exposed-form input[type="submit"]`);
    await save('tablefilter', tablefilter);
    await page.waitForTimeout(500);
    steps.push(['rows', await page.locator(`${modal} table tbody tr`).count()]);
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
