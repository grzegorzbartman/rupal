// Screenshots of the Views UI "add a field" flow, PHP Drupal and Rupal side by side
// (docs/screenshots/views-add-field/).
//
// Usage (from the repository root):
//   node scripts/screenshots-views-add-field.js --php <url> --rupal <url> [options]
// Options:
//   --php <url>        PHP base URL, e.g. http://127.0.0.1:25241 (the DDEV web container port)
//   --rupal <url>      Rupal base URL, e.g. http://127.0.0.1:8095 (`rupal serve` on the same DB)
//   --host <name> scratch site name (sites/<name>). The browser resolves <name> to
//                      the host of each URL (`--host-resolver-rules`), so both sides get
//                      `Host: <name>:<port>` and PHP finds sites/<name>. Default: no mapping.
//   --view <id>        view to edit (default content)
//   --display <id>     display (default page_1)
//   --search <text>    text typed into the dialog's search box (default "ID")
//   --field <table.f>  checkbox of the field to add (default node_field_data.nid)
//   --label <text>     admin label of the field in the Fields list (default "Content: ID")
//   --search2 <text>   search text of the second field (default "authored on")
//   --field2 <table.f> the second field: added, configured, then the edit page's Cancel
//                      (default node_field_data.created, "Content: Authored on")
//   --quantize no      keep the 24-bit PNGs (default: 256 colors with python3 + Pillow)
//   --only php|rupal   run one side only
//   --out <dir>        output folder (default docs/screenshots/views-add-field)
//   --user/--pass      admin login (default admin/admin)
//
// Each side: log in, the edit page, the no-JS "Add fields" page, the "Add fields" dialog,
// search and select the field, "Add and configure fields", "Apply", "Save", then the field is
// removed again through its dialog ("Remove") and the view saved, so the view's config is as
// before. Then a second field is selected and configured and the edit page's "Cancel" drops it. Log out through /user/logout/confirm in `finally`. The two sides must not
// run at the same time on one database (shared tempstore). The flow saves the view twice:
// run it on a scratch site only, never on the shared reference site. Afterwards delete
// Rupal's cache rows if the database is kept.
//
// Writes NN-<step>-php.png / NN-<step>-rupal.png and steps.json (statuses of each step: the
// page's HTTP status and the status of each AJAX request of the step, with
// X-Rupal-Not-Implemented).
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');

function args() {
  const a = {
    php: null,
    rupal: null,
    host: null,
    view: 'content',
    display: 'page_1',
    search: 'ID',
    field: 'node_field_data.nid',
    label: 'Content: ID',
    search2: 'authored on',
    field2: 'node_field_data.created',
    quantize: 'yes',
    only: null,
    out: path.join(__dirname, '..', 'docs', 'screenshots', 'views-add-field'),
    user: 'admin',
    pass: 'admin',
  };
  const argv = process.argv.slice(2);
  for (let i = 0; i < argv.length; i += 2) {
    const k = argv[i].replace(/^--/, '');
    if (!(k in a)) throw new Error('unknown option ' + argv[i]);
    a[k] = argv[i + 1];
  }
  if (!a.php && a.only !== 'rupal') throw new Error('--php <url> is required');
  if (!a.rupal && a.only !== 'php') throw new Error('--rupal <url> is required');
  return a;
}

const opt = args();
fs.mkdirSync(opt.out, { recursive: true });

// http://127.0.0.1:25241 → http://<host>:25241 when --host is given.
function base(url) {
  if (!opt.host) return url.replace(/\/$/, '');
  const u = new URL(url);
  u.hostname = opt.host;
  return u.toString().replace(/\/$/, '');
}

// The search box of the add handler form (`override[controls_options_search]`).
const SEARCH = 'input[type="text"][name^="override[controls"]';

const NO_MOTION =
  '*, *::before, *::after { transition: none !important; animation: none !important; caret-color: transparent !important; }';

async function settle(page) {
  try {
    await page.waitForLoadState('networkidle', { timeout: 15000 });
  } catch (e) {
    // A long poll or a hanging request: take the screenshot anyway.
  }
  try {
    await page.addStyleTag({ content: NO_MOTION });
  } catch (e) {
    // No document.
  }
  await page.waitForTimeout(400);
}

// 256-color PNGs (about a third of the size; Pillow, if python3 has it).
function quantize() {
  const files = fs
    .readdirSync(opt.out)
    .filter((f) => /^\d\d-.*-(php|rupal)\.png$/.test(f))
    .map((f) => path.join(opt.out, f));
  const code =
    'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n' +
    '    im = Image.open(f)\n' +
    "    if im.mode != 'P':\n" +
    "        im.convert('RGB').quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(f, optimize=True)\n";
  const r = spawnSync('python3', ['-I', '-c', code, ...files], { stdio: 'inherit' });
  if (r.status !== 0) console.log('quantize skipped (python3 with Pillow needed)');
}

(async () => {
  const sides = [];
  if (opt.only !== 'rupal') sides.push(['php', base(opt.php)]);
  if (opt.only !== 'php') sides.push(['rupal', base(opt.rupal)]);
  const launch = { args: ['--no-proxy-server'] };
  if (opt.host) launch.args.push(`--host-resolver-rules=MAP ${opt.host} 127.0.0.1`);
  const browser = await chromium.launch(launch);
  const resultFile = path.join(opt.out, 'steps.json');
  let results = {};
  try {
    results = JSON.parse(fs.readFileSync(resultFile, 'utf8'));
  } catch (e) {
    results = {};
  }
  const v = opt.view;
  const d = opt.display;
  const editPath = `/admin/structure/views/view/${v}/edit/${d}`;

  for (const [side, url] of sides) {
    const context = await browser.newContext({
      viewport: { width: 1280, height: 900 },
      deviceScaleFactor: 2,
    });
    const page = await context.newPage();
    // Statuses of the requests of the current step.
    let ajax = [];
    page.on('response', (r) => {
      const u = r.url();
      if (r.request().resourceType() === 'document' || /\/(ajax|nojs)\/|_wrapper_format/.test(u)) {
        const h = r.headers()['x-rupal-not-implemented'];
        ajax.push({
          method: r.request().method(),
          url: u.replace(url, ''),
          status: r.status() + (h ? ` (not implemented: ${h})` : ''),
        });
      }
    });
    let n = 0;
    async function step(name, title, fn, full = true) {
      n += 1;
      const key = `${String(n).padStart(2, '0')}-${name}`;
      ajax = [];
      let error = null;
      try {
        await fn();
      } catch (e) {
        error = e.message.split('\n')[0];
        console.log(`${side} ${key}: ${error}`);
      }
      await settle(page);
      // A full-page screenshot of a scrolled page draws the fixed sidebar in the middle.
      if (full) await page.evaluate(() => window.scrollTo(0, 0)).catch(() => {});
      await page.waitForTimeout(200);
      await page.screenshot({ path: path.join(opt.out, `${key}-${side}.png`), fullPage: full });
      results[key] = results[key] || { title };
      results[key][side] = { url: page.url().replace(url, ''), requests: [...ajax], error };
      console.log(`${side} ${key}: ${page.url()} ${JSON.stringify(ajax)}`);
    }
    const dialog = '.ui-dialog:visible';
    const button = (label) =>
      page.locator(`${dialog} .ui-dialog-buttonpane button`, { hasText: label }).first();

    await page.goto(url + '/user/login');
    await page.fill('#edit-name', opt.user);
    await page.fill('#edit-pass', opt.pass);
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    try {
      await step('edit-page', 'The view edit page', async () => {
        await page.goto(url + editPath, { waitUntil: 'networkidle' });
      });
      await step('add-nojs', 'The no-JS "Add fields" page', async () => {
        await page.goto(url + `/admin/structure/views/nojs/add-handler/${v}/${d}/field`, {
          waitUntil: 'networkidle',
        });
      });
      await step(
        'add-dialog',
        'Fields → "Add": the "Add fields" dialog',
        async () => {
          await page.goto(url + editPath, { waitUntil: 'networkidle' });
          await page.click('#views-add-field');
          await page.waitForSelector(`${dialog} ${SEARCH}`, {
            timeout: 20000,
          });
        },
        false,
      );
      await step(
        'select-field',
        `Search "${opt.search}", select "${opt.label}"`,
        async () => {
          // views-admin.js filters the list on keyup: type the text key by key.
          await page.locator(`${dialog} ${SEARCH}`).pressSequentially(opt.search, { delay: 50 });
          // Drupal's formUpdated event fires 300 ms after the last key.
          await page.waitForTimeout(1000);
          await page.check(`${dialog} input[name="name[${opt.field}]"]`);
          await page.waitForTimeout(300);
        },
        false,
      );
      await step(
        'configure',
        '"Add and configure fields": the field configuration form',
        async () => {
          await button('Add and configure').click();
          await page.waitForSelector(`${dialog} .ui-dialog-buttonpane button:has-text("Apply")`, {
            timeout: 20000,
          });
        },
        false,
      );
      await step('applied', '"Apply": the edit page with the new field (not saved)', async () => {
        await button('Apply').click();
        await page.waitForSelector(dialog, { state: 'detached', timeout: 20000 });
        await page.waitForSelector(`.views-display-column a:has-text("${opt.label}")`, {
          timeout: 20000,
        });
      });
      await step('saved', '"Save": the saved view', async () => {
        await Promise.all([
          page.waitForNavigation({ timeout: 30000 }),
          page.click('[data-drupal-selector="edit-actions-submit"]'),
        ]);
      });
      await step(
        'remove-dialog',
        'Restore: click the new field, its dialog',
        async () => {
          await page.click(`.views-display-column a:has-text("${opt.label}")`);
          await page.waitForSelector(`${dialog} .ui-dialog-buttonpane button:has-text("Remove")`, {
            timeout: 20000,
          });
        },
        false,
      );
      await step('removed', '"Remove": the field is gone (not saved)', async () => {
        await button('Remove').click();
        await page.waitForSelector(dialog, { state: 'detached', timeout: 20000 });
      });
      await step('restored', '"Save": the view as before', async () => {
        await Promise.all([
          page.waitForNavigation({ timeout: 30000 }),
          page.click('[data-drupal-selector="edit-actions-submit"]'),
        ]);
      });
      // A second field whose options form Rupal may not port (the `timestamp` formatter of
      // "Authored on"), then Cancel on the edit page.
      await step(
        'second-select',
        `A second field: search "${opt.search2}", select it`,
        async () => {
          await page.goto(url + editPath, { waitUntil: 'networkidle' });
          await page.click('#views-add-field');
          await page.waitForSelector(`${dialog} ${SEARCH}`, { timeout: 20000 });
          await page.locator(`${dialog} ${SEARCH}`).pressSequentially(opt.search2, { delay: 50 });
          await page.waitForTimeout(1000);
          await page.check(`${dialog} input[name="name[${opt.field2}]"]`);
          await page.waitForTimeout(300);
        },
        false,
      );
      await step(
        'second-configure',
        '"Add and configure fields" for the second field',
        async () => {
          await button('Add and configure').click();
          await page.waitForSelector(`${dialog} .ui-dialog-buttonpane button:has-text("Apply")`, {
            timeout: 20000,
          });
        },
        false,
      );
      await step('second-cancel', '"Cancel" on the edit page: the view as before', async () => {
        await page.goto(url + editPath, { waitUntil: 'networkidle' });
        await Promise.all([
          page.waitForNavigation({ timeout: 30000 }),
          page.click('[data-drupal-selector="edit-actions-cancel"]'),
        ]);
        await page.goto(url + editPath, { waitUntil: 'networkidle' });
      });
    } finally {
      // A failed step may leave the view in the tempstore: cancel it, then log out.
      try {
        await page.goto(url + editPath, { waitUntil: 'networkidle' });
        const cancel = await page.$('[data-drupal-selector="edit-actions-cancel"]');
        if (cancel && (await page.locator('.view-changed:visible').count()) > 0) {
          console.log(`${side}: unsaved changes left, Cancel`);
          await Promise.all([page.waitForNavigation(), cancel.click()]);
        }
      } catch (e) {
        console.log(`${side}: cancel failed: ${e.message.split('\n')[0]}`);
      }
      await page.goto(url + '/user/logout/confirm');
      const out = await page.$('#edit-submit');
      if (out) await Promise.all([page.waitForNavigation(), out.click()]);
      await context.close();
    }
  }
  await browser.close();
  fs.writeFileSync(resultFile, JSON.stringify(results, null, 2) + '\n');
  if (opt.quantize !== 'no') quantize();
})();
