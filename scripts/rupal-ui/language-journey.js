// Languages on Rupal's themes (modules/language): add French from the predefined list (through locale's
// translation update batch), rename it, turn on the session detection
// method for the interface language before "Selected language", turn it
// off again, and open French's delete form (its submit answers 501).
// Checks the messages, `language.entity.fr` and `language.types` after each
// write. On the demo site
// (scripts/rupal-ui/demo-site.sh: language, locale and content_translation
// are on; English and Spanish exist). Common checks per page:
// scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/language-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

const LIST = '/admin/config/regional/language';
const DETECTION = `${LIST}/detection`;

function interfaceMethods(j) {
  const types = j.config('language.types') || {};
  return ((types.negotiation || {}).language_interface || {}).enabled || {};
}

journey('language', async (j) => {
  const { page } = j;
  await j.open(LIST);
  await j.step('language list', /English/.test(await j.text()) && /Spanish/.test(await j.text()));

  // Add French (the predefined list; the batch pages refresh themselves).
  await j.open(`${LIST}/add`);
  await page.selectOption('select[name="predefined_langcode"]', 'fr');
  await j.step('add form', true);
  await page.click('form input[type="submit"][value="Add language"]');
  await page.waitForURL((u) => new URL(u).pathname.replace(/^\/[a-z]{2}(?=\/)/, '') === LIST, { timeout: 60000 });
  await page.waitForLoadState('networkidle');
  let m = await j.message();
  let fr = j.config('language.entity.fr');
  await j.step('French added', /The language French has been created/.test(m) && fr && fr.label === 'French'
    && /French/.test(await j.text()), m);

  // Rename it.
  await j.open(`${LIST}/edit/fr`);
  await j.step('edit form', (await page.inputValue('input[name="label"]')) === 'French');
  await j.fill({ label: 'French (journey)' });
  await j.submit('Save language');
  m = await j.message();
  fr = j.config('language.entity.fr');
  await j.step('French renamed', /has been updated/.test(m) && fr.label === 'French (journey)', m);

  // Detection and selection: the session method first for the interface.
  await j.open(DETECTION);
  const box = page.locator('input[name="language_interface[enabled][language-session]"]');
  await j.step('detection form', await box.count() === 1 && !(await box.isChecked()));
  await box.check();
  // The row weights: tabledrag hides the weight selects behind "Show row
  // weights".
  const toggle = page.locator('button:has-text("Show row weights"), a:has-text("Show row weights")').first();
  if (await toggle.count() && await toggle.isVisible()) await toggle.click();
  await page.selectOption('select[name="language_interface[weight][language-session]"]', '-16');
  await j.submit('Save settings');
  m = await j.message();
  let enabled = interfaceMethods(j);
  const order = Object.entries(enabled).sort((a, b) => a[1] - b[1]).map(([id]) => id);
  await j.step('session detection on, before "selected"', /Language detection configuration saved/.test(m)
    && order.indexOf('language-session') === order.indexOf('language-selected') - 1, `${m}; ${order.join(' ')}`);
  await j.open(DETECTION);
  await page.uncheck('input[name="language_interface[enabled][language-session]"]');
  await j.submit('Save settings');
  enabled = interfaceMethods(j);
  await j.step('session detection off', !('language-session' in enabled), JSON.stringify(enabled));

  // The delete form of French. Its submit is not ported (501:
  // `ConfigurableLanguage::preDelete()`/`postDelete()` and locale's
  // cleanup), so the journey stops at the form: French stays on the
  // scratch site.
  await j.open(`${LIST}/delete/fr`);
  await j.step('delete form', /French \(journey\)/.test(await j.text()));
});
