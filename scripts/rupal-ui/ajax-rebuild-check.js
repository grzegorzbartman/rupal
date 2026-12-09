// Phase 4 exit (plan: "A form submission with an Ajax rebuild works in a
// real browser test"): the article form of `standard` in Chromium, with
// JavaScript on. Every AJAX step rebuilds the form on the server and swaps
// a part of it without a page load; the final Save must store the rows.
//
// Two client paths, chosen by what the page loads:
//   - Rupal's themes: htmx requests (`HX-Request`), HTML answers
//     with out-of-band swaps. Site: scripts/rupal-ui/site.sh (SQLite).
//   - Drupal's themes (the `drupal-themes` build): Drupal's ajax.js and
//     file.js (`_wrapper_format=drupal_ajax`, JSON commands). Site: a PHP
//     scratch site of `standard` served by `rupal serve --site-root`.
//
//   node scripts/rupal-ui/ajax-rebuild-check.js --url http://127.0.0.1:<port> \
//     (--site <site dir of site.sh> [--rupal <binary>] | --mysql <scratch database>) \
//     [--host <site host name>] [--user admin] [--pass admin]
//
// The legacy path on the default views scratch site (parity/default-views/
// scratch.sh up, then drush php:script ajax_fields.php: the image widget and
// an unlimited `field_notes`), Rupal and PHP on the same database:
//   node scripts/rupal-ui/ajax-rebuild-check.js --url http://127.0.0.1:<rupal port> --mysql vd_scratch
//   node scripts/rupal-ui/ajax-rebuild-check.js --url http://127.0.0.1:<ddev web port> --host vd-scratch --mysql vd_scratch
//
// Steps (as the user of --user): log in; open /node/add/article; type the
// title and a note; choose a PNG in the image widget (the automatic
// upload); "Remove" it; choose it again and type the alternative text; "Add
// another item" twice (when the form has the unlimited `field_notes` of
// Rupal's standard; Drupal's standard has none unless the scratch site adds
// it); Save. After each AJAX step: no page load happened, the request was
// an AJAX request, the typed values are kept and the rebuilt part is there.
// After Save: `node_field_data`, `node__field_notes` (deltas 0 and 1, the
// empty third item dropped), `node__field_image` (fid, alt), the saved file
// permanent with one `file_usage` row, the removed temporary upload deleted
// (`ManagedFile::submit()`). Prints one line per check and "n/n passed"; exit 1 on a
// failure. Scratch sites only: it creates a node and two files.
'use strict';
const path = require('path');
const { execFileSync } = require('child_process');
const { chromium } = require('playwright');

function arg(name, def) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : def;
}
// --host <name>: the site's host name, resolved to the address of --url (a
// sites-subdir PHP site behind DDEV's web port: the same check on PHP).
const host = arg('host', '');
const url = arg('url', 'http://127.0.0.1:8097').replace(/\/$/, '');
const base = host ? url.replace(/\/\/[^/:]+/, `//${host}`) : url;
const site = arg('site', '');
const mysqlDb = arg('mysql', '');
const user = arg('user', 'admin');
const pass = arg('pass', 'admin');
const rupalBin = path.resolve(arg('rupal', path.join(__dirname, '..', '..', 'target', 'debug', 'rupal')));
const sample = path.join(__dirname, 'sample.png');
// --no-image: skip the image widget steps (the legacy path).
const withImage = !process.argv.includes('--no-image');
if (!site && !mysqlDb) {
  console.error('--site <site dir> or --mysql <database> is required (the database checks)');
  process.exit(2);
}

// One line per row, the columns tab separated.
function sqlRows(sql) {
  let text;
  if (site) {
    text = execFileSync(rupalBin, ['--settings', path.join(path.resolve(site), 'settings.toml'), 'sql:query', sql], { encoding: 'utf8' });
  } else {
    text = execFileSync('docker', ['exec', 'ddev-rupal-ref-db', 'mysql', '-uroot', '-proot', '-N', mysqlDb, '-e', sql], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  }
  return text.split('\n').map((l) => l.trim()).filter((l) => l !== '').map((l) => l.split(/\t|\s*\|\s*/).join('\t'));
}

let passed = 0;
let failed = 0;
function expect(ok, what) {
  if (ok) passed += 1;
  else failed += 1;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`);
}

(async () => {
  const args = ['--no-proxy-server'];
  if (host) args.push(`--host-resolver-rules=MAP ${host} ${new URL(url).hostname}`);
  const browser = await chromium.launch({ args });
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage();
  const jsErrors = [];
  page.on('pageerror', (e) => jsErrors.push(String(e)));
  let loads = 0;
  page.on('framenavigated', (f) => {
    if (f === page.mainFrame()) loads += 1;
  });
  const ajax = [];
  page.on('response', (r) => {
    if (r.request().method() === 'POST' && r.status() >= 400) console.log(`HTTP ${r.status()} POST ${r.url()}`);
    if (process.env.AJAX_CHECK_DEBUG && r.request().method() === 'POST') {
      r.text().then((t) => console.log(`response ${r.status()} ${r.url()}\n${t.slice(0, 4000)}`), () => {});
    }
  });
  page.on('request', (r) => {
    if (process.env.AJAX_CHECK_DEBUG && r.method() === 'POST') console.log(`request POST ${r.url()}`);
    const h = r.headers();
    if (h['hx-request'] || /[?&]_wrapper_format=drupal_ajax/.test(r.url()) || /[?&]ajax_form=1/.test(r.url())) {
      ajax.push(`${r.method()} ${new URL(r.url()).pathname}${h['hx-request'] ? ' (htmx)' : ' (drupal_ajax)'}`);
    }
  });
  // An AJAX step: no page load, at least one AJAX POST.
  async function ajaxStep(name, action, ready) {
    const before = { loads, ajax: ajax.length };
    await action();
    await page.waitForSelector(ready, { timeout: 20000 });
    await page.waitForLoadState('networkidle');
    const posts = ajax.slice(before.ajax).filter((a) => a.startsWith('POST'));
    expect(loads === before.loads, `${name}: no page load`);
    expect(posts.length >= 1, `${name}: AJAX request (${posts.join(', ') || 'none'})`);
  }
  const value = (name) => page.inputValue(`[name="${name}"]`);
  const title = `AJAX rebuild check ${Date.now()}`;
  let loggedIn = false;
  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', user);
    await page.fill('input[name="pass"]', pass);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);
    loggedIn = !/\/user\/login/.test(page.url());
    expect(loggedIn, `logged in as ${user} (${new URL(page.url()).pathname})`);
    if (!loggedIn) throw new Error('login failed');

    const resp = await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    expect(resp.status() === 200, `/node/add/article: ${resp.status()}`);
    // Drupal's pages may load core's htmx too: Drupal.ajax decides.
    const client = await page.evaluate(() => (window.Drupal && window.Drupal.ajax ? 'drupal_ajax' : window.htmx ? 'htmx' : 'none'));
    console.log(`client: ${client}`);
    expect(client !== 'none', 'the page loads an AJAX client (htmx or Drupal.ajax)');
    await page.fill('input[name="title[0][value]"]', title);
    // Rupal's standard: the required `field_category` select (kept by the
    // rebuilds below).
    const category = (await page.locator('select[name="field_category"]').count()) > 0;
    if (category) await page.selectOption('select[name="field_category"]', 'guide');

    const hasNotes = (await page.locator('input[name="field_notes_add_more"]').count()) > 0;
    if (hasNotes) await page.fill('input[name="field_notes[0][value]"]', 'First note');

    // The image widget: the upload starts when the file is chosen. The
    // uploads come before "Add another item": on PHP 12.0.0-rc1 (Claro), a
    // file chosen after an "Add another item" rebuild is not received (the
    // upload answers the empty widget).
    let fid = 0;
    let removedFid = 0;
    if (withImage) {
      const fileInput = 'input[type="file"][name="files[field_image_0]"]';
      await ajaxStep('Upload (1)', () => page.setInputFiles(fileInput, sample), 'input[name="field_image[0][alt]"]');
      removedFid = Number(await page.inputValue('input[name="field_image[0][fids]"]'));
      expect(removedFid > 0, `uploaded file id ${removedFid}`);
      expect((await value('title[0][value]')) === title, 'title kept after the upload');
      if (hasNotes) expect((await value('field_notes[0][value]')) === 'First note', 'note 0 kept after the upload');
      expect(sqlRows(`SELECT status FROM file_managed WHERE fid = ${removedFid}`).join() === '0', `file ${removedFid} is temporary`);

      await ajaxStep('Remove', () => page.click('input[name="field_image_0_remove_button"]'), fileInput);
      expect((await page.locator('input[name="field_image[0][alt]"]').count()) === 0, 'alt field gone after Remove');
      expect((await value('title[0][value]')) === title, 'title kept after Remove');

      await ajaxStep('Upload (2)', () => page.setInputFiles(fileInput, sample), 'input[name="field_image[0][alt]"]');
      fid = Number(await page.inputValue('input[name="field_image[0][fids]"]'));
      expect(fid > removedFid, `second upload: a new file id ${fid}`);
      await page.fill('input[name="field_image[0][alt]"]', 'A gradient');
    } else {
      console.log('skip: --no-image (Upload, Remove)');
    }

    if (hasNotes) {
      await ajaxStep('Add another item (1)', () => page.click('input[name="field_notes_add_more"]'), 'input[name="field_notes[1][value]"]');
      expect((await value('field_notes[0][value]')) === 'First note', 'note 0 kept after the rebuild');
      expect((await value('title[0][value]')) === title, 'title kept after the rebuild');
      if (withImage) expect((await value('field_image[0][alt]')) === 'A gradient' && Number(await value('field_image[0][fids]')) === fid, 'image and its alt text kept after the rebuild');
      await page.fill('input[name="field_notes[1][value]"]', 'Second note');
      await ajaxStep('Add another item (2)', () => page.click('input[name="field_notes_add_more"]'), 'input[name="field_notes[2][value]"]');
      expect((await value('field_notes[0][value]')) === 'First note' && (await value('field_notes[1][value]')) === 'Second note', 'notes 0 and 1 kept after the second rebuild');
      expect((await value('field_notes[2][value]')) === '', 'note 2 is a new empty item');
    } else {
      console.log('skip: the form has no field_notes (Add another item)');
    }
    if (category) expect((await page.inputValue('select[name="field_category"]')) === 'guide', 'category kept after the rebuilds');

    const navigations = loads;
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const m = /\/node\/(\d+)$/.exec(new URL(page.url()).pathname);
    expect(m !== null && loads > navigations, `Save: a page load to the node (${new URL(page.url()).pathname})`);
    if (!m) {
      const errors = await page.locator('[role="alert"], .messages--error, .r-messages--error').allInnerTexts();
      throw new Error(`not saved: ${errors.join(' ; ').replace(/\s+/g, ' ') || 'no error message'}`);
    }
    const nid = Number(m[1]);
    expect(sqlRows(`SELECT title FROM node_field_data WHERE nid = ${nid}`).join() === title, `node ${nid}: node_field_data title`);
    if (hasNotes) {
      const notes = sqlRows(`SELECT delta, field_notes_value FROM node__field_notes WHERE entity_id = ${nid} ORDER BY delta`);
      expect(notes.join('|') === '0\tFirst note|1\tSecond note', `node__field_notes: ${notes.join(' | ')}`);
    }
    if (withImage) {
      const image = sqlRows(`SELECT delta, field_image_target_id, field_image_alt FROM node__field_image WHERE entity_id = ${nid}`);
      expect(image.join('|') === `0\t${fid}\tA gradient`, `node__field_image: ${image.join(' | ')}`);
      expect(sqlRows(`SELECT status FROM file_managed WHERE fid = ${fid}`).join() === '1', `file ${fid} is permanent`);
      const usage = sqlRows(`SELECT module, type, id, count FROM file_usage WHERE fid = ${fid}`);
      expect(usage.join('|') === `file\tnode\t${nid}\t1`, `file_usage of ${fid}: ${usage.join(' | ')}`);
      // ManagedFile::submit(): "Remove" deletes a temporary file at once.
      expect(sqlRows(`SELECT COUNT(*) FROM file_managed WHERE fid = ${removedFid}`).join() === '0', `removed temporary file ${removedFid} deleted`);
      expect(sqlRows(`SELECT COUNT(*) FROM file_usage WHERE fid = ${removedFid}`).join() === '0', `removed file ${removedFid} has no usage`);
      await page.goto(`${base}/node/${nid}`, { waitUntil: 'networkidle' });
      expect((await page.locator('img[alt="A gradient"]').count()) === 1, 'the node page shows the image');
    }
    // Rupal's own client must not throw; the errors of Drupal's JS (PHP's
    // Olivero throws two on 12.0.0-rc1) are printed only.
    const jsText = `JS errors: ${jsErrors.length}${jsErrors.length ? ' ' + jsErrors.join(' ; ') : ''}`;
    if (client === 'htmx') expect(jsErrors.length === 0, jsText);
    else console.log(`info ${jsText}`);
    console.log(`AJAX requests: ${ajax.length} (${[...new Set(ajax)].join(', ')})`);
  } catch (e) {
    expect(false, `aborted: ${e.message.split('\n')[0]}`);
    if (process.env.AJAX_CHECK_DEBUG) {
      console.log(await page.locator('form').first().innerHTML().catch(() => '(no form)'));
    }
  } finally {
    // Close the session through the confirm form.
    if (loggedIn) {
      try {
        await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
        await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
      } catch (e) {
        console.log(`logout failed: ${e.message.split('\n')[0]}`);
      }
    }
    await browser.close();
  }
  console.log(`${passed}/${passed + failed} passed`);
  process.exit(failed ? 1 : 0);
})();
