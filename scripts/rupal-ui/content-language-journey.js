// The content language settings page on Rupal's themes: the `#states` of the entity type details (states.js) and of the
// "Hide non translatable fields" checkbox, then a save through the form.
//
//   node scripts/rupal-ui/content-language-journey.js --url http://127.0.0.1:<port> [--out <dir>]
//
// On Rupal's demo site (scripts/rupal-ui/demo-site.sh). The save posts the
// form unchanged ("Settings successfully updated."). Prints "n/n passed".
const { chromium } = require('playwright');

const args = process.argv.slice(2);
const opt = (name, def) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : def;
};
const base = opt('--url', 'http://127.0.0.1:8097');
const out = opt('--out', null);
const PAGE = '/admin/config/regional/content-language';

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  const results = [];
  const check = (name, ok, detail) => {
    results.push(ok);
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail ? ': ' + detail : ''}`);
  };
  try {
    await page.goto(base + '/user/login');
    await page.fill('input[name=name]', 'admin');
    await page.fill('input[name=pass]', 'admin');
    await Promise.all([page.waitForNavigation(), page.press('input[name=pass]', 'Enter')]);
    const r = await page.goto(base + PAGE);
    check('page answers 200', r.status() === 200, String(r.status()));
    check('title', (await page.title()).startsWith('Content language and translation'), await page.title());
    const details = (type) => page.locator(`details[data-drupal-selector="edit-settings-${type.replace(/_/g, '-')}"]`);
    check('user details hidden while "User" is unchecked', !(await details('user').isVisible()));
    await page.check('input[name="entity_types[user]"]');
    check('user details shown after checking "User"', await details('user').isVisible());
    await page.uncheck('input[name="entity_types[user]"]');
    check('user details hidden again', !(await details('user').isVisible()));
    await details('node').locator('summary').click();
    const hide = page.locator('input[name="settings[menu_link_content][menu_link_content][settings][content_translation][untranslatable_fields_hide]"]');
    await page.check('input[name="entity_types[menu_link_content]"]');
    await details('menu_link_content').locator('summary').click();
    check('"Hide non translatable fields" hidden while the bundle is not translatable', !(await hide.isVisible()));
    await page.check('input[name="settings[menu_link_content][menu_link_content][translatable]"]');
    check('"Hide non translatable fields" shown for a translatable bundle', await hide.isVisible());
    await page.uncheck('input[name="settings[menu_link_content][menu_link_content][translatable]"]');
    await page.uncheck('input[name="entity_types[menu_link_content]"]');
    if (out) {
      await page.screenshot({ path: `${out}/content-language-1280.png`, fullPage: true });
      await page.setViewportSize({ width: 390, height: 844 });
      await page.screenshot({ path: `${out}/content-language-390.png`, fullPage: true });
      await page.setViewportSize({ width: 1280, height: 900 });
    }
    await Promise.all([page.waitForNavigation(), page.click('input[type=submit][value="Save configuration"], button:has-text("Save configuration")')]);
    const text = await page.textContent('body');
    check('save message', text.includes('Settings successfully updated.'));
    check('no JS errors', errors.length === 0, errors.join('; '));
  } finally {
    await page.goto(base + '/user/logout/confirm').catch(() => {});
    await page.click('input[type=submit], button[type=submit]').catch(() => {});
    await browser.close();
  }
  const passed = results.filter(Boolean).length;
  console.log(`${passed}/${results.length} passed`);
  process.exit(passed === results.length ? 0 : 1);
})();
