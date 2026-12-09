// Configuration synchronization on Rupal's themes (modules/system/src/config_{export,import,sync}.rs):
// a single export (a type, then an item), a single import
// of `system.site` with a new name through its confirm form, the full
// export archive (a download), the archive's upload into the sync
// directory, a change of the active config (the site information form),
// the sync overview with the changed item and its diff, and "Import all"
// through the batch pages, which brings the archive's value back. Checks
// `system.site` after each write; the site name is restored at the end.
// Needs `config_sync_directory` in settings.toml (scripts/rupal-ui/journeys.sh
// adds it). Common checks per page: scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/config-sync-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');
const fs = require('fs');
const os = require('os');
const path = require('path');

const CONFIG = '/admin/config/development/configuration';

async function siteName(j, name) {
  await j.open('/admin/config/system/site-information');
  await j.fill({ site_name: name });
  await j.submit('Save configuration');
}

journey('config sync', async (j) => {
  const { page } = j;
  const original = j.config('system.site').name;

  // Single export (the form's no-JS "Show" button, like PHP's selects
  // without htmx): a type lists its items, an item fills the textarea.
  await j.open(`${CONFIG}/single/export`);
  await page.selectOption('select[name="config_type"]', 'image_style');
  await j.submit('Show');
  await j.step('single export type', /\/single\/export\/image_style/.test(j.path())
    && await page.locator('select[name="config_name"] option[value="large"]').count() === 1, j.path());
  await page.selectOption('select[name="config_type"]', 'system.simple');
  await j.submit('Show');
  await page.selectOption('select[name="config_name"]', 'system.site');
  await j.submit('Show');
  const exported = await page.inputValue('textarea[name="export"]');
  await j.step('single export', new RegExp(`^name: '?${original}'?$`, 'm').test(exported) && /system\.site\.yml/.test(await j.text()),
    exported.split('\n').slice(0, 3).join(' / '));

  // Single import of system.site with a new name.
  const changed = exported.replace(/^name: .*$/m, "name: 'Journey site'");
  await j.open(`${CONFIG}/single/import`);
  await j.fill({ config_type: 'system.simple' });
  await j.fill({ config_name: 'system.site', import: changed });
  await j.step('single import form', true);
  await j.submit('Import');
  await j.step('single import confirm', /update the system\.site/i.test(await j.text()), (await j.text()).slice(0, 120));
  await j.submit('Confirm');
  let m = await j.message();
  await j.step('single import done', /imported successfully/.test(m) && j.config('system.site').name === 'Journey site', m);

  // The full export archive.
  await j.open(`${CONFIG}/full/export`);
  await j.step('full export form', true);
  const [download] = await Promise.all([page.waitForEvent('download'), page.click('form [type="submit"]')]);
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'rupal-config-sync-'));
  const archive = path.join(tmp, download.suggestedFilename());
  await download.saveAs(archive);
  const size = fs.statSync(archive).size;
  await j.step('full export download', /^config-.*\.tar\.gz$/.test(download.suggestedFilename()) && size > 1000,
    `${download.suggestedFilename()} ${size} bytes`, { audit: false });

  // Upload it into the sync directory.
  await j.open(`${CONFIG}/full/import`);
  await page.setInputFiles('input[name="files[import_tarball]"]', archive);
  await j.submit('Upload');
  m = await j.message();
  await j.step('archive uploaded', /successfully uploaded/.test(m) && j.path() === CONFIG, `${j.path()} ${m}`);
  const synced = await j.text();
  await j.step('no changes yet', /staged configuration is identical to the active configuration/.test(synced), synced.slice(-90), { audit: false });

  // Change the active config, then synchronize it back.
  await siteName(j, 'Changed site');
  await j.open(CONFIG);
  const row = page.locator('main tr', { hasText: 'system.site' });
  await j.step('sync overview lists the change', await row.count() === 1 && j.config('system.site').name === 'Changed site');
  const diff = row.locator('a').first();
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), diff.click()]);
  const diffText = await j.text();
  await j.step('diff page', /\/sync\/diff\/system\.site/.test(j.path()) && diffText.includes('Journey site') && diffText.includes('Changed site'), j.path());
  await j.open(CONFIG);
  await page.click('form [type="submit"][value="Import all"]');
  await page.waitForURL((u) => new URL(u).pathname === CONFIG && !/batch/.test(u), { timeout: 60000 });
  await page.waitForLoadState('networkidle');
  m = await j.message();
  await j.step('import all', /imported successfully/.test(m) && j.config('system.site').name === 'Journey site', m);

  await siteName(j, original);
  fs.rmSync(tmp, { recursive: true, force: true });
  await j.step('site name restored', j.config('system.site').name === original, '', { audit: false });
});
