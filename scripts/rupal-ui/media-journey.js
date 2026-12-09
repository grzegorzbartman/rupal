// Media items on Rupal's themes (modules/media): from the media list, "Add media" of the Image type, the
// image upload (the widget's htmx upload), the alt text and name, Save;
// the new item in the media list and its rows (`media_field_data`,
// `media__field_media_image`, `file_managed`, `file_usage`); its edit form
// (a new name); its delete form. On the demo site
// (scripts/rupal-ui/demo-site.sh). The media type forms have their own
// journey: scripts/rupal-ui/locale-media-journey.js. Common checks per page:
// scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/media-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');
const path = require('path');

// The upload comes from the repository, not /tmp.
const SAMPLE = path.join(__dirname, 'sample.png');

journey('media', async (j) => {
  const { page } = j;
  await j.open('/admin/content/media');
  await j.step('media list', await page.locator('main table').count() > 0);
  const before = Number(j.one('SELECT COUNT(*) FROM media'));

  await j.open('/media/add');
  await j.step('add media type choice', await page.locator('main a[href$="/media/add/image"]').count() === 1);
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.locator('main a[href$="/media/add/image"]').click()]);
  await j.step('image media form', j.path() === '/media/add/image', j.path());

  await page.setInputFiles('input[name="files[field_media_image_0]"]', SAMPLE);
  await page.waitForSelector('input[name="field_media_image[0][alt]"]', { timeout: 20000 });
  await page.waitForLoadState('networkidle');
  const fid = Number(await page.inputValue('input[name="field_media_image[0][fids]"]'));
  await j.step('image uploaded', fid > 0, `fid ${fid}`);
  await page.fill('input[name="field_media_image[0][alt]"]', 'A journey gradient');
  await page.fill('input[name="name[0][value]"]', 'Journey picture');
  await j.submit('Save');
  const m = await j.message();
  const mid = j.one("SELECT mid FROM media_field_data WHERE name = 'Journey picture'");
  const rows = mid ? j.sql(`SELECT i.field_media_image_target_id, i.field_media_image_alt, f.status, u.module, u.type
    FROM media__field_media_image i JOIN file_managed f ON f.fid = i.field_media_image_target_id
    JOIN file_usage u ON u.fid = f.fid WHERE i.entity_id = ${mid}`) : [];
  await j.step('media saved', /Image Journey picture has been created/.test(m) && Number(j.one('SELECT COUNT(*) FROM media')) === before + 1
    && rows.length === 1 && Number(rows[0][0]) === fid && rows[0][1] === 'A journey gradient' && rows[0][2] === '1'
    && rows[0][3] === 'file' && rows[0][4] === 'media', `${m}; ${JSON.stringify(rows)}`);

  await j.open('/admin/content/media');
  await j.step('listed', (await j.text()).includes('Journey picture'));

  await j.open(`/media/${mid}/edit`);
  await j.step('edit form', (await page.inputValue('input[name="name[0][value]"]')) === 'Journey picture');
  await page.fill('input[name="name[0][value]"]', 'Journey picture, renamed');
  await j.submit('Save');
  await j.step('media renamed', j.one(`SELECT name FROM media_field_data WHERE mid = ${mid}`) === 'Journey picture, renamed'
    && /has been updated/.test(await j.message()), await j.message());

  await j.open(`/media/${mid}/delete`);
  await j.step('delete form', /Journey picture, renamed/.test(await j.text()));
  await j.submit('Delete');
  await j.step('media deleted', j.one(`SELECT COUNT(*) FROM media WHERE mid = ${mid}`) === '0' && /has been deleted/.test(await j.message()),
    await j.message());
});
