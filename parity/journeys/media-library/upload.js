// The media library's add form in a browser (docs/guides/modules/media_library.md) on the media scratch site
// (parity/journeys/media/scratch.sh up).
//
//   node upload.js <side> <base> <out dir> [image|document|remote_video]
//
// side: php or rupal. base: as in journey.js (the PHP web container port or
// the Rupal server; the host name is mapped to 127.0.0.1).
//
// As admin, on /node/add/article: title "ML upload <side>", "Add media"
// (openMediaLibrary), for `document` and `remote_video` the type's tab of
// the dialog (the tab switch: `media_library_content=1`), the file input of
// the add form with `upload-<side>.<ext>` (drupal.file uploads on change:
// the Upload button's AJAX POST to /media-library) or, for `remote_video`,
// the URL of the recorded oEmbed fixture and "Add" (the scratch site needs
// `oembed_fixture_server.py` and `remote_video` in the field's target
// bundles, see db_upload.py), for `image` the alt text,
// "Save" (`updateLibrary`: the library with the new item selected),
// "Insert selected", the widget update, "Save" of the node. Writes the AJAX
// responses <side>-<step>.json (open, tab, upload, save, insert, update),
// <side>-steps.json and <side>-ajax.json. Compare with compare.py <out>
// upload (responses) and db_upload.py (rows).
// Logs out through /user/logout/confirm in `finally`.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const [side, base, out, type = 'image'] = process.argv.slice(2);
const HOST = process.env.JOURNEY_HOST || 'media-scratch';
const SITE = `http://${HOST}:${new URL(base).port || '80'}`;
const DRUPAL = process.env.RUPAL_DRUPAL_ROOT || require('path').resolve(__dirname, '../../../tmp/drupal');

(async () => {
  fs.mkdirSync(out, { recursive: true });
  // The upload: a copy of core's test image (or a text file) named after
  // the side, so the two sides' files do not collide. Not in the system
  // temporary directory: that is Rupal's `temporary://`, and a file of the
  // same name there makes the upload `upload-rupal_0.png`.
  const ext = type === 'image' ? 'png' : 'txt';
  fs.mkdirSync(path.join(out, 'upload'), { recursive: true });
  const upload = path.join(out, 'upload', `upload-${side}.${ext}`);
  if (type === 'image') {
    fs.copyFileSync(path.join(DRUPAL, 'core/tests/fixtures/files/image-test.png'), upload);
  } else {
    fs.writeFileSync(upload, 'Media library upload journey.\n');
  }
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
  const ajaxResp = (part, method = 'POST') => page.waitForResponse(
    (r) => r.url().includes(part) && r.url().includes('_wrapper_format=drupal_ajax') && r.request().method() === method,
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
    await page.fill('#edit-title-0-value', `ML upload ${side}`);
    const open = ajaxResp('/node/add/article');
    await page.click('[name="field_media-media-library-open-button"]');
    await save('open', open);
    await page.waitForSelector(`${modal} #media-library-wrapper`, { timeout: 15000 });

    const TAB = { document: 'Document', remote_video: 'Remote video' };
    if (type !== 'image') {
      // The type tab: media_library.ui.js loads the tab's content with
      // `Drupal.ajax({url: tab href}).execute()`, a POST of the tab URL
      // (`media_library_content=1`).
      const tab = ajaxResp('media_library_content=1');
      await page.click(`${modal} .js-media-library-menu a[data-title="${TAB[type]}"]`);
      await save('tab', tab);
      await page.waitForSelector(`${modal} .js-media-library-add-form`, { timeout: 15000 });
    }

    const uploaded = ajaxResp('/media-library?');
    if (type === 'remote_video') {
      await page.fill(`${modal} input[name="url"]`, 'https://www.youtube.com/watch?v=jNQXAC9IVRw');
      await page.click(`${modal} .media-library-add-form-oembed-submit`);
    } else {
      await page.setInputFiles(`${modal} input[type="file"][name^="files[upload]"]`, upload);
    }
    await save('upload', uploaded);
    await page.waitForSelector(`${modal} .js-media-library-add-form-added-media`, { timeout: 15000 });
    if (type === 'image') {
      const alt = `${modal} input[name="media[0][fields][field_media_image][0][alt]"]`;
      await page.fill(alt, `Alt ${side}`);
    }
    const saved = ajaxResp('/media-library?');
    await page.click(`${modal} .ui-dialog-buttonpane button:has-text("Save")`);
    await save('save', saved);
    await page.waitForSelector(`${modal} .js-media-library-view`, { timeout: 15000 });
    steps.push(['selection', await page.inputValue('#media-library-modal-selection').catch(() => '')]);

    const insert = ajaxResp('/media-library?');
    const update = ajaxResp('/node/add/article');
    await page.click(`${modal} .ui-dialog-buttonpane button:has-text("Insert selected")`);
    await save('insert', insert);
    await save('update', update);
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
