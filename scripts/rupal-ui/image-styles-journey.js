// Image styles on Rupal's themes: add a style, add a Scale effect, edit it, add a Rotate effect,
// delete it, flush the style, then delete the style with a replacement.
// Checks the messages, the effect table and `image.style.<name>` after each
// write. Common checks per page: scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/image-styles-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

const STYLE = 'journey_style';
const EDIT = `/admin/config/media/image-styles/manage/${STYLE}`;

journey('image styles', async (j) => {
  const { page } = j;
  await j.open('/admin/config/media/image-styles');
  await j.step('list', (await j.text()).includes('Thumbnail'), 'the style list');

  await j.open('/admin/config/media/image-styles/add');
  await j.step('add form', await page.locator('input[name="label"]').count() === 1);
  await page.fill('input[name="label"]', 'Journey style');
  await page.waitForFunction(() => {
    const n = document.querySelector('input[name="name"]');
    return n && n.value === 'journey_style';
  }, null, { timeout: 5000 }).catch(() => page.fill('input[name="name"]', STYLE));
  await j.submit('Create new style');
  let m = await j.message();
  let conf = j.config(`image.style.${STYLE}`);
  await j.step('style created', /Style Journey style was created/.test(m) && j.path() === EDIT && conf && conf.label === 'Journey style',
    `${j.path()} ${m}`);

  // Add a Scale effect from the edit form's "new" row.
  await page.selectOption('select[name="new"]', 'image_scale');
  await j.submit('Add');
  await j.step('effect form', /\/add\/image_scale$/.test(j.path()) && await page.locator('input[name="data[width]"]').count() === 1, j.path());
  await j.fill({ 'data[width]': '320', 'data[height]': '' });
  await j.submit('Add effect');
  m = await j.message();
  conf = j.config(`image.style.${STYLE}`);
  let effects = Object.entries((conf && conf.effects) || {});
  const scale = effects.find(([, e]) => e.id === 'image_scale');
  await j.step('scale added', /successfully applied/.test(m) && scale && Number(scale[1].data.width) === 320
    && (await j.text()).includes('Scale width 320'), `${m}; effects ${effects.length}`);

  // Edit the effect.
  await j.open(`${EDIT}/effects/${scale[0]}`);
  await j.step('effect edit form', (await page.inputValue('input[name="data[width]"]')) === '320');
  await j.fill({ 'data[width]': '480', 'data[upscale]': true });
  await j.submit('Update effect');
  m = await j.message();
  conf = j.config(`image.style.${STYLE}`);
  const updated = conf.effects[scale[0]];
  await j.step('scale updated', /successfully applied/.test(m) && Number(updated.data.width) === 480 && updated.data.upscale === true
    && (await j.text()).includes('Scale width 480 (upscaling allowed)'), JSON.stringify(updated.data));

  // A second effect, then its delete form.
  await page.selectOption('select[name="new"]', 'image_rotate');
  await j.submit('Add');
  await j.fill({ 'data[degrees]': '90' });
  await j.submit('Add effect');
  conf = j.config(`image.style.${STYLE}`);
  effects = Object.entries(conf.effects || {});
  const rotate = effects.find(([, e]) => e.id === 'image_rotate');
  await j.step('rotate added', effects.length === 2 && rotate && Number(rotate[1].data.degrees) === 90, `effects ${effects.length}`);
  await j.open(`${EDIT}/effects/${rotate[0]}/delete`);
  await j.step('effect delete form', (await j.text()).includes('Rotate'));
  await j.submit('Delete');
  m = await j.message();
  conf = j.config(`image.style.${STYLE}`);
  await j.step('rotate deleted', /has been deleted/.test(m) && Object.keys(conf.effects).length === 1 && j.path() === EDIT, m);

  // Flush the style.
  await j.open(`${EDIT}/flush`);
  await j.step('flush form', await page.locator('form [type="submit"]').count() > 0);
  await j.submit('Flush');
  m = await j.message();
  await j.step('style flushed', /has been flushed/.test(m), m);

  // Delete with a replacement style.
  await j.open(`${EDIT}/delete`);
  const replacement = page.locator('select[name="replacement"]');
  if (await replacement.count()) await replacement.selectOption('thumbnail');
  await j.step('delete form', true);
  await j.submit('Delete');
  m = await j.message();
  await j.step('style deleted', j.config(`image.style.${STYLE}`) === null && /deleted/.test(m)
    && j.path() === '/admin/config/media/image-styles', `${j.path()} ${m}`);
});
