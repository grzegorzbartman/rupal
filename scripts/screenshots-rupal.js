// Screenshots, browser journey and axe check of Rupal's own UI: pages rendered by the Rupal themes `rupal_base` and
// `rupal_admin` with Rupal's own templates, CSS and JS. No PHP comparison.
//
// Usage (from the repository root):
//   scripts/rupal-ui/site.sh /tmp/rupal-ui target/debug/rupal
//   scripts/rupal-ui/site.sh /tmp/rupal-ui --serve 8097 target/debug/rupal
//   node scripts/screenshots-rupal.js [--url http://127.0.0.1:8097] [--out docs/screenshots/rupal]
//   node scripts/screenshots-rupal.js --readme-only   (README.md from results.json and trace.md)
//   --site <dir> [--rupal <binary>]: also check the database of the site of
//   scripts/rupal-ui/site.sh (`rupal sql:query`), e.g. the saved deltas of
//   page 24
//
// The journey logs in through the login form, creates an article through
// /node/add/article (text, select, checkboxes), saves the site information
// form, filters /admin/content through its exposed form, then logs out. Each
// page gets a desktop (1280 wide) and a mobile (390 wide) screenshot at
// device scale factor 2, an axe-core check (WCAG 2.x A/AA rules) and a check
// that the browser loaded no file below /core/ (Drupal's CSS, JS, images).
// Pages 15-36 exercise the client side (htmx AJAX, dialogs,
// tabledrag, autocomplete, #states, machine names, vertical tabs, password
// strength, BigPipe); 37-38 the status report and its "Run cron" button;
// each step checks its effect and fails the journey
// otherwise. It writes <out>/NN-<page>.png, NN-<page>-mobile.png, results.json and
// README.md. Needs axe-core: AXE_CORE=<path to axe.min.js> or `npm install
// axe-core` somewhere that require() finds it. Scratch sites only: the
// journey writes content and config.
'use strict';
const { chromium } = require('playwright');
const fillText = require('./rupal-ui/fill-text');
const quantize = require('./rupal-ui/quantize');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const out = path.resolve(arg('out', path.join(__dirname, '..', 'docs', 'screenshots', 'rupal')));
const user = arg('user', 'admin');
const pass = arg('pass', 'admin');
const site = arg('site', '');
const rupalBin = path.resolve(arg('rupal', path.join(__dirname, '..', 'target', 'debug', 'rupal')));

// `rupal sql:query` on the scratch site of --site: one line per row (null
// without --site: the database checks are skipped).
function sqlRows(sql) {
  if (!site) return null;
  const { execFileSync } = require('child_process');
  return execFileSync(rupalBin, ['--settings', path.join(path.resolve(site), 'settings.toml'), 'sql:query', sql], { encoding: 'utf8' })
    .split('\n').map((l) => l.trim()).filter((l) => l !== '');
}

function axeSource() {
  const candidates = [];
  if (process.env.AXE_CORE) candidates.push(process.env.AXE_CORE);
  try {
    candidates.push(require.resolve('axe-core/axe.min.js'));
  } catch (e) {
    // not installed next to the script
  }
  for (const c of candidates) {
    if (c && fs.existsSync(c)) return fs.readFileSync(c, 'utf8');
  }
  throw new Error('axe-core not found: set AXE_CORE=<path to axe.min.js>');
}
const readmeOnly = process.argv.includes('--readme-only');
const AXE = readmeOnly ? '' : axeSource();

const pages = [];
function record(entry) {
  pages.push(entry);
  const v = entry.axe ? entry.axe.violations.length : 'n/a';
  console.log(`${entry.id} ${entry.name} ${entry.path} -> ${entry.status} (axe: ${v}, core files: ${entry.coreRequests.length}, missing templates: ${entry.missingTemplates.length}, JS errors: ${(entry.jsErrors || []).length}, BigPipe placeholders left: ${entry.leftPlaceholders || 0})`);
  for (const e of entry.jsErrors || []) console.log(`   js ${e}`);
  for (const x of entry.axe.violations) console.log(`   axe ${x.id} (${x.impact}): ${x.help} ${x.targets.join(' | ')}`);
}

const pageErrors = [];
async function check(page, id, name, url, notes, status, coreRequests) {
  // BigPipe: no placeholder may be left after the page loaded.
  const leftPlaceholders = await page.evaluate(() => document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length);
  await page.addScriptTag({ content: AXE });
  const axe = await page.evaluate(async () => {
    // eslint-disable-next-line no-undef
    const r = await axe.run(document, {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] },
    });
    return {
      violations: r.violations.map((v) => ({
        id: v.id,
        impact: v.impact,
        help: v.help,
        nodes: v.nodes.length,
        targets: v.nodes.slice(0, 5).map((n) => n.target.join(' ')),
      })),
      passes: r.passes.length,
    };
  });
  const missing = await page.evaluate(() => {
    const out = [];
    const walker = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
    while (walker.nextNode()) {
      const m = walker.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
      if (m) out.push(m[1]);
    }
    return out;
  });
  const file = `${id}-${name}`;
  // A page with an open modal dialog: the viewport (a full-page capture
  // draws the backdrop over the first screen only).
  const dialogOpen = await page.evaluate(() => !!document.querySelector('dialog[open]'));
  await page.screenshot({ path: path.join(out, `${file}.png`), fullPage: !dialogOpen });
  record({ id, name, path: url, status, notes, axe, missingTemplates: missing, coreRequests: [...coreRequests], file, jsErrors: pageErrors.splice(0), leftPlaceholders });
  if (leftPlaceholders) throw new Error(`${id} ${name}: ${leftPlaceholders} BigPipe placeholder(s) left after load`);
}

async function main() {
  fs.mkdirSync(out, { recursive: true });
  // Numbers 39-49 belong to scripts/rupal-ui/editor-journey.js, 50 and up to
  // scripts/screenshots-rupal-front.js.
  for (const f of fs.readdirSync(out)) {
    if (f.endsWith('.png') && Number(f.slice(0, 2)) < 39) fs.unlinkSync(path.join(out, f));
  }
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const desktop = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
  const page = await desktop.newPage();
  page.on('pageerror', (e) => pageErrors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') pageErrors.push(m.text()); });
  const coreRequests = new Set();
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) coreRequests.add(u.pathname);
  });
  let status = 0;
  page.on('response', (r) => {
    if (r.request().isNavigationRequest() && r.request().frame() === page.mainFrame()) status = r.status();
  });
  const visit = async (id, name, url, notes) => {
    coreRequests.clear();
    await page.goto(base + url, { waitUntil: 'networkidle' });
    await check(page, id, name, url, notes, status, coreRequests);
  };

  try {
    // Anonymous pages.
    await visit('01', 'user-login', '/user/login', 'Login form (front-end theme rupal_front).');
    await visit('02', 'not-found-404', '/this-page-does-not-exist', '404 page (system.404) in rupal_front.');
    await visit('03', 'access-denied-403', '/admin', '403 page (system.403) for an anonymous visitor.');

    // Journey 1: log in through the form.
    coreRequests.clear();
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', user);
    await page.fill('input[name="pass"]', pass);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);
    if (!/\/user\/1/.test(page.url())) throw new Error(`login failed: ${page.url()}`);
    await check(page, '04', 'user-page-after-login', '/user/1', 'The account page after logging in through the form.', status, coreRequests);

    await visit('05', 'admin', '/admin', 'Administration index (system.admin) in rupal_admin.');
    // The logout link's CSRF token belongs to the session: a second session
    // gets another token (regression: the Rupal `link()` printed the
    // placeholder, the same for every session).
    {
      const other = await (await browser.newContext()).newPage();
      await other.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
      await other.fill('input[name="name"]', user);
      await other.fill('input[name="pass"]', pass);
      await Promise.all([other.waitForNavigation({ waitUntil: 'networkidle' }), other.click('input[type="submit"]#edit-submit')]);
      await other.goto(`${base}/admin`, { waitUntil: 'networkidle' });
      const token = async (p) => (await p.locator('a[href*="/user/logout?token="]').first().getAttribute('href')) || '';
      const [a, b] = [await token(page), await token(other)];
      if (!a || !b || a === b) throw new Error(`logout tokens of two sessions: ${a} / ${b}`);
      // In rupal_admin the account links are in the sidebar's account flyout: open it first.
      const logout = other.locator('a[href*="/user/logout?token="]').first();
      if (!(await logout.isVisible())) await other.click('summary:has(.r-icon--user-page)');
      await Promise.all([other.waitForNavigation({ waitUntil: 'networkidle' }), logout.click()]);
      if ((await other.goto(`${base}/admin`)).status() !== 403) throw new Error('logout through the account menu link failed');
      await other.context().close();
    }

    // Journey 2: create an article (text, select, checkboxes).
    await visit('06', 'node-add-article', '/node/add/article', 'Node form: title, body (Rupal\'s rich text editor), select, checkboxes, side settings.');
    coreRequests.clear();
    await page.fill('input[name="title[0][value]"]', 'Rupal renders its own templates');
    await fillText(page, 'textarea[name="body[0][value]"]', '<p>This article was created by the screenshot journey through the node form of the Rupal admin theme.</p>');
    await page.selectOption('select[name="field_category"]', 'news');
    await page.check('input[name="field_topics[rust]"]');
    await page.check('input[name="field_topics[accessibility]"]');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const nodeUrl = new URL(page.url()).pathname;
    if (!/^\/node\/\d+$/.test(nodeUrl)) throw new Error(`node save failed: ${page.url()}`);
    await check(page, '07', 'node-saved', nodeUrl, 'The article after "Save": status message and the front-end node page in rupal_front.', status, coreRequests);
    // A second article for the content list.
    await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    await page.fill('input[name="title[0][value]"]', 'Release notes 0.1');
    await page.selectOption('select[name="field_category"]', 'release');
    await page.check('input[name="field_topics[performance]"]');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);

    // Journey 3: the content list, filtered through the exposed form.
    await visit('08', 'admin-content', '/admin/content', 'Content view: exposed filters, bulk form, table with sortable headers, operations.');
    coreRequests.clear();
    await page.fill('input[name="title"]', 'Release');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('.r-exposed-form input[type="submit"]')]);
    const rows = await page.locator('table tbody tr').count();
    await check(page, '09', 'admin-content-filtered', new URL(page.url()).pathname + new URL(page.url()).search, `Exposed filter "Title contains Release": ${rows} row(s).`, status, coreRequests);

    await visit('10', 'admin-people', '/admin/people', 'People view (user_admin_people).');

    // Journey 4: the site information form.
    await visit('11', 'site-information', '/admin/config/system/site-information', 'Config form (ConfigFormBase) with details, text fields and the front page field.');
    coreRequests.clear();
    await page.fill('input[name="site_slogan"]', 'Drupal data, Rust runtime');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const saved = await page.locator('.r-message--status').count();
    if (!saved) throw new Error('site information: no status message');
    await check(page, '12', 'site-information-saved', '/admin/config/system/site-information', 'After "Save configuration": the status message.', status, coreRequests);

    await visit('13', 'admin-structure', '/admin/structure', 'An admin overview page (system.admin_structure): admin block content list.');
    await visit('14', 'admin-404', '/admin/does-not-exist', '404 inside the admin area (rupal_admin).');

    // ---------------------------------------------------------------- client behavior
    // Each step uses Rupal's own client (htmx + plain JS of the themes);
    // `expect()` fails the journey when the behavior did not happen.
    const expect = (cond, what) => {
      if (!cond) throw new Error(`client journey: ${what}`);
    };
    const top = async () => page.evaluate(() => window.scrollTo(0, 0));

    // Journey 5: block layout with tabledrag. Keyboard: Up keys move
    // "Powered by" from Footer into Sidebar; its region select follows.
    await visit('15', 'block-layout', '/admin/structure/block', 'Block layout: tabledrag handles, region rows, "Show row weights" (weights hidden by JS, shown without JS).');
    coreRequests.clear();
    const powered = page.locator('tr.draggable', { hasText: 'Powered by' });
    await powered.locator('.r-tabledrag-handle').focus();
    // Up until the row is in Sidebar (rupal_front's footer has the footer
    // menu above "Powered by": three keys there, two in rupal_base).
    for (let i = 0; i < 4 && (await powered.locator('select.block-region-select').inputValue()) !== 'sidebar'; i++) {
      await page.keyboard.press('ArrowUp');
    }
    expect(await powered.locator('select.block-region-select').inputValue() === 'sidebar', 'block moved into sidebar');
    await top();
    await check(page, '16', 'block-layout-dragged', '/admin/structure/block', 'After Up keys on the drag handle of "Powered by": the row is in Sidebar, its region select says Sidebar, the unsaved-changes note shows.', status, coreRequests);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    expect(await page.locator('tr.draggable', { hasText: 'Powered by' }).locator('select.block-region-select').inputValue() === 'sidebar', 'block region saved');
    // Back to Footer without JS semantics: the select itself.
    await page.locator('tr.draggable', { hasText: 'Powered by' }).locator('select.block-region-select').selectOption('footer');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    // "Place block": the block library in a modal <dialog> (htmx request,
    // `_wrapper_format=drupal_modal`).
    coreRequests.clear();
    await page.locator('a.use-ajax', { hasText: 'Place block' }).first().click();
    await page.waitForSelector('dialog.r-dialog[open]');
    await check(page, '17', 'block-place-dialog', '/admin/structure/block', '"Place block": the block library opens in a modal <dialog> (no page load).', status, coreRequests);
    await page.keyboard.press('Escape');

    // Journey 6: menu links, then the menu tree with tabledrag (Right key:
    // "Guides" becomes a child of "Docs"; its parent field follows).
    for (const [title, uri] of [['Docs', '/node'], ['Guides', '/admin'], ['Blog', '/user']]) {
      await page.goto(`${base}/admin/structure/menu/manage/main/add`, { waitUntil: 'networkidle' });
      await page.fill('input[name="title[0][value]"]', title);
      await page.fill('input[name="link[0][uri]"]', uri);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    }
    await visit('18', 'menu-edit', '/admin/structure/menu/manage/main', 'Menu edit form: the link tree with drag handles.');
    coreRequests.clear();
    const guides = page.locator('tr.draggable', { hasText: 'Guides' });
    await guides.locator('.r-tabledrag-handle').focus();
    await page.keyboard.press('ArrowRight');
    expect((await guides.locator('.menu-parent').inputValue()).startsWith('menu_link_content:'), 'menu parent set');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    expect(await page.locator('tr.draggable', { hasText: 'Guides' }).locator('.indentation').count() === 1, 'menu child saved');
    await top();
    await check(page, '19', 'menu-edit-saved', '/admin/structure/menu/manage/main', 'After the Right key on "Guides" and Save: "Guides" is saved as a child of "Docs".', status, coreRequests);

    // Journey 7: tags and the taxonomy overview (Right key: "Performance"
    // becomes a child of "Accessibility").
    for (const name of ['Rust', 'Accessibility', 'Performance']) {
      await page.goto(`${base}/admin/structure/taxonomy/manage/tags/add`, { waitUntil: 'networkidle' });
      await page.fill('input[name="name[0][value]"]', name);
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    }
    await visit('20', 'taxonomy-overview', '/admin/structure/taxonomy/manage/tags/overview', 'Taxonomy overview: terms with drag handles (parent, depth and weight fields hidden by JS).');
    coreRequests.clear();
    const perf = page.locator('tr.draggable', { hasText: 'Performance' });
    await perf.locator('.r-tabledrag-handle').focus();
    await page.keyboard.press('ArrowRight');
    expect(await perf.locator('input[name$="[term][depth]"]').inputValue() === '1', 'term depth set');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    expect(await page.locator('tr.draggable', { hasText: 'Performance' }).locator('.indentation').count() === 1, 'term child saved');
    await top();
    await check(page, '21', 'taxonomy-overview-saved', '/admin/structure/taxonomy/manage/tags/overview', 'After the Right key on "Performance" and Save: the term is a child of "Accessibility".', status, coreRequests);

    // Journey 8: the node form's widgets: "Add another item" (htmx AJAX
    // rebuild), image upload (htmx, progress bar), tag autocomplete.
    await visit('22', 'node-add-widgets', '/node/add/article', 'Node form in two columns (the settings in the side column) with an image field, unlimited tags (autocomplete) and notes.');
    coreRequests.clear();
    await page.fill('input[name="title[0][value]"]', 'Client side on htmx');
    await page.selectOption('select[name="field_category"]', 'guide');
    await page.fill('input[name="field_notes[0][value]"]', 'First note');
    await page.click('input[name="field_notes_add_more"]');
    await page.waitForSelector('input[name="field_notes[1][value]"]');
    expect(await page.inputValue('input[name="field_notes[0][value]"]') === 'First note', 'first note kept after the AJAX rebuild');
    await page.fill('input[name="field_notes[1][value]"]', 'Second note');
    await page.setInputFiles('input[type="file"][name="files[field_image_0]"]', path.join(__dirname, 'rupal-ui', 'sample.png'));
    await page.waitForSelector('input[name="field_image[0][alt]"]');
    await page.fill('input[name="field_image[0][alt]"]', 'A gradient');
    const tag = page.locator('input[name="field_tags[0][target_id]"]');
    await tag.pressSequentially('Ru', { delay: 60 });
    await page.waitForSelector('.r-autocomplete__list li');
    await top();
    await check(page, '23', 'node-add-widgets-used', '/node/add/article', 'After "Add another item" (second note, first kept), the image upload (preview, file link, Remove button, alt text) and typing "Ru" in Tags (the suggestion list).', status, coreRequests);
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Enter');
    expect(/^Rust \(\d+\)$/.test(await tag.inputValue()), 'autocomplete value');
    // A second tag typed without the autocomplete: a bare label matches the
    // term (`matchEntityByTitle()`).
    await page.click('input[name="field_tags_add_more"]');
    await page.waitForSelector('input[name="field_tags[1][target_id]"]');
    expect(/^Rust \(\d+\)$/.test(await tag.inputValue()), 'first tag kept after the AJAX rebuild');
    await page.fill('input[name="field_tags[1][target_id]"]', 'Accessibility');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const articleUrl = new URL(page.url()).pathname;
    expect(/^\/node\/\d+$/.test(articleUrl), `article saved (${page.url()})`);
    // Items added with "Add another item" are saved: the edit form
    // shows both notes and both tags (the article display may hide them)
    // and, with --site, the tables have deltas 0 and 1.
    const nid = Number(articleUrl.split('/').pop());
    await page.goto(`${base}/node/${nid}/edit`, { waitUntil: 'networkidle' });
    expect(await page.inputValue('input[name="field_notes[0][value]"]') === 'First note', 'saved note 1');
    expect(await page.inputValue('input[name="field_notes[1][value]"]') === 'Second note', 'saved note 2 (added with "Add another item")');
    expect(/^Rust \(\d+\)$/.test(await page.inputValue('input[name="field_tags[0][target_id]"]')), 'saved tag 1');
    expect(/^Accessibility \(\d+\)$/.test(await page.inputValue('input[name="field_tags[1][target_id]"]')), 'saved tag 2 (bare label, added with "Add another item")');
    for (const table of ['node__field_notes', 'node__field_tags']) {
      const rows = sqlRows(`SELECT delta FROM ${table} WHERE entity_id = ${nid} ORDER BY delta`);
      if (rows !== null) expect(rows.join(',') === '0,1', `${table} deltas of node ${nid}: ${rows.join(',')}`);
    }
    coreRequests.clear();
    await page.goto(base + articleUrl, { waitUntil: 'networkidle' });
    await check(page, '24', 'node-saved-widgets', articleUrl, 'The saved article: image, both tags (one picked from the autocomplete, one typed as a bare label) and both notes (the second one added with "Add another item").', status, coreRequests);

    // Journey 9: Field UI: the field type cards, the modal dialog with the
    // machine name, the settings form (#states), save.
    await visit('25', 'field-ui-manage-fields', '/admin/structure/types/manage/article/fields', 'Field UI: manage fields of the article type.');
    await visit('26', 'field-ui-add-field', '/admin/structure/types/manage/article/fields/add-field', 'Field UI: the field type choice (links that open a dialog; plain links without JS).');
    coreRequests.clear();
    await page.click('a.field-option:has-text("Plain text")');
    await page.waitForSelector('dialog.r-dialog[open] input[name="label"]');
    await page.fill('dialog.r-dialog input[name="label"]', 'Subtitle');
    expect(await page.inputValue('dialog.r-dialog input[name="field_name"]') === 'subtitle', 'machine name follows the label');
    await page.locator('dialog.r-dialog input[name="field_options_wrapper"]').first().check();
    await check(page, '27', 'field-ui-add-field-dialog', '/admin/structure/types/manage/article/fields/add-field', 'The "Add field: Plain text" dialog: the machine name follows the label ("Machine name: field_subtitle  Edit").', status, coreRequests);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('dialog.r-dialog input[type="submit"]')]);
    coreRequests.clear();
    const cardinality = page.locator('select[name="field_storage[subform][cardinality]"]');
    await cardinality.selectOption('-1');
    expect(!(await page.locator('input[name="field_storage[subform][cardinality_number]"]').isVisible()), '#states hides the number');
    await top();
    await check(page, '28', 'field-ui-field-settings', new URL(page.url()).pathname, 'Field settings: "Unlimited" hides the number of values (#states).', status, coreRequests);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.locator('main form input[type="submit"][value="Save"]').first().click()]);
    expect(await page.locator('.r-message--status').count() > 0, 'field saved');

    // Journey 10: Views UI: "Add fields" dialog, "Add and configure", Apply,
    // then Cancel (the view is not changed).
    await visit('29', 'views-ui-edit', '/admin/structure/views/view/content', 'Views UI edit page: display tab, buckets, settings links.');
    coreRequests.clear();
    await page.locator('section.field .r-dropbutton__main a').first().click();
    await page.waitForSelector('dialog.r-dialog[open]');
    await page.locator('dialog.r-dialog input[name="override[controls_options_search]"]').pressSequentially('ID', { delay: 40 });
    await page.check('dialog.r-dialog input[name="name[node_field_data.nid]"]');
    await check(page, '30', 'views-ui-add-fields-dialog', '/admin/structure/views/view/content', 'The "Add fields" dialog: search "ID" filters the list; "Content: ID" checked.', status, coreRequests);
    await page.locator('dialog.r-dialog input[type="submit"]').first().click();
    await page.waitForSelector('dialog.r-dialog[open] .r-dialog__title:has-text("Configure field")');
    await check(page, '31', 'views-ui-configure-field-dialog', '/admin/structure/views/view/content', '"Add and configure fields": the configure form replaces the dialog content.', status, coreRequests);
    await page.locator('dialog.r-dialog input[type="submit"]').first().click();
    await page.waitForFunction(() => !document.querySelector('dialog.r-dialog[open]'));
    expect((await page.locator('section.field .r-views-setting').allInnerTexts()).some((t) => t.includes('Content: ID')), 'field added to the display');
    await top();
    await check(page, '32', 'views-ui-field-added', '/admin/structure/views/view/content', 'After Apply: the dialog closes and the display tab shows "Content: ID" (replaced by htmx).', status, coreRequests);
    await page.goto(`${base}/admin/structure/views/view/content`, { waitUntil: 'networkidle' });
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.locator('#edit-actions input[value="Cancel"]').click()]);

    // Journey 11: machine name and vertical tabs; password strength.
    await visit('33', 'node-type-add', '/admin/structure/types/add', 'Content type form: machine name, vertical tabs.');
    coreRequests.clear();
    await page.fill('input[name="name"]', 'Press release');
    expect(await page.inputValue('input[name="type"]') === 'press_release', 'type machine name');
    await page.locator('[role="tab"]', { hasText: 'Display settings' }).click();
    await check(page, '34', 'node-type-add-filled', '/admin/structure/types/add', 'Name "Press release": machine name press_release; the "Display settings" tab selected.', status, coreRequests);
    await visit('35', 'user-edit', '/user/1/edit', 'Account form: password confirm.');
    coreRequests.clear();
    await page.fill('input[name="pass[pass1]"]', 'correct horse');
    await page.fill('input[name="pass[pass2]"]', 'correct hors');
    expect((await page.locator('.r-password-confirm').innerText()).includes('no'), 'password mismatch shown');
    await check(page, '36', 'user-edit-password', '/user/1/edit', 'Typing a password: strength meter and hints, "Passwords match: no".', status, coreRequests);

    // Reports: the index links to the status report.
    coreRequests.clear();
    await page.goto(`${base}/admin/reports`, { waitUntil: 'networkidle' });
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('a[href$="/admin/reports/status"] >> nth=-1')]);
    if (!(await page.locator('.r-status-counter').count())) throw new Error('status report: no counters');
    await check(page, '37', 'status-report', '/admin/reports/status', 'Status report (opened from /admin/reports): counters, general information cards (Rupal version, web server, last cron run with "Run cron", runtime, database), rows grouped by severity.', status, coreRequests);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('.r-status-info__run-cron a')]);
    if (!(await page.locator('.r-message--status').count())) throw new Error('status report: no "Cron ran successfully." message');
    await check(page, '38', 'status-report-cron-ran', '/admin/reports/status', '"Run cron": back on the status report with "Cron ran successfully." and a new "Last run".', status, coreRequests);

    // Mobile variants of every page (390 wide).
    const mobile = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
    await mobile.addCookies(await desktop.cookies());
    const m = await mobile.newPage();
    for (const entry of pages) {
      const anon = ['01', '02', '03'].includes(entry.id);
      const ctx = anon ? await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true }) : null;
      const p = ctx ? await ctx.newPage() : m;
      await p.goto(base + entry.path, { waitUntil: 'networkidle' });
      await p.screenshot({ path: path.join(out, `${entry.file}-mobile.png`), fullPage: true });
      if (ctx) await ctx.close();
    }

    // Log out through the confirm form.
    await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
    const confirm = page.locator('#edit-submit');
    if (await confirm.count()) {
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), confirm.click()]);
    }
  } finally {
    await browser.close();
    quantize(fs.readdirSync(out).filter((f) => f.endsWith('.png') && Number(f.slice(0, 2)) < 39).map((f) => path.join(out, f)));
    fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(pages, null, 2) + '\n');
    writeReadme();
  }
}

function writeReadme() {
  const lines = [];
  lines.push('# Rupal UI screenshots (Rupal themes, no Drupal files)');
  lines.push('');
  lines.push('Pages rendered by Rupal\'s own themes `rupal_front` (front end, base theme `rupal_base`) and `rupal_admin`');
  lines.push('(administration) with Rupal\'s own Jinja2 templates, CSS and JS.');
  lines.push('Made by `node scripts/screenshots-rupal.js` on a scratch site from `scripts/rupal-ui/site.sh`');
  lines.push('(`rupal site:install standard` on SQLite: the Rupal themes and the `article` and `page` types). Each page has a');
  lines.push('desktop screenshot (1280 wide) and a mobile one (390 wide, `-mobile.png`), both at device');
  lines.push('scale factor 2 and quantized to 256 colors. "axe" counts the axe-core violations of the WCAG 2.x A/AA rules; "core files"');
  lines.push('counts the files below `/core/` that the browser loaded (Drupal CSS, JS, images); "missing"');
  lines.push('lists theme hooks without a Rupal template on the page; "JS errors" counts uncaught errors and');
  lines.push('console errors of the page (the journey also fails when a BigPipe placeholder is left).');
  lines.push('');
  lines.push('Visual references against Drupal 12 (measured values, pixel diffs): the admin sidebar');
  lines.push('([sidebar/](sidebar/README.md)) and the content area next to it, in the look of Claro');
  lines.push('([claro/](claro/README.md)).');
  lines.push('');
  lines.push('All admin pages and the later admin pages (the scenario list, the admin menu links,');
  lines.push('the help topics; a journey over their client behavior): [admin/](admin/README.md)');
  lines.push('(`node scripts/screenshots-rupal-admin.js`). The demo profile `demo_umami` on `rupal_demo` in');
  lines.push('English and Spanish: [demo/](demo/README.md) (`scripts/rupal-ui/demo-check.sh`).');
  lines.push('');
  lines.push('Order of a refresh (each on a scratch site of `scripts/rupal-ui/site.sh`): this journey (pages');
  lines.push('01-38), `scripts/screenshots-rupal-front.js` on the same site (50-61), then');
  lines.push('`scripts/rupal-ui/editor-journey.js` (39-46) and `scripts/screenshots-rupal-admin.js`, each on a');
  lines.push('fresh site.');
  lines.push('');
  lines.push('| # | Page | URL | Status | axe | core files | missing | JS errors | Notes |');
  lines.push('|---|---|---|---|---|---|---|---|---|');
  for (const p of pages) {
    const v = p.axe.violations;
    const axeText = v.length ? `${v.length}: ${v.map((x) => `${x.id} (${x.impact}, ${x.nodes})`).join(', ')}` : '0';
    lines.push(`| ${p.id} | [${p.name}](${p.file}.png) ([mobile](${p.file}-mobile.png)) | \`${p.path}\` | ${p.status} | ${axeText} | ${p.coreRequests.length} | ${p.missingTemplates.join(', ') || '-'} | ${(p.jsErrors || []).length} | ${p.notes} |`);
  }
  lines.push('');
  lines.push(`Generated ${new Date().toISOString().replace(/\.\d+Z$/, 'Z')} against ${base}. Details: \`results.json\`.`);
  lines.push('');
  // The front-end journey of the standard profile (scripts/screenshots-rupal-front.js).
  const frontFile = path.join(out, 'results-front.json');
  if (fs.existsSync(frontFile)) {
    const front = JSON.parse(fs.readFileSync(frontFile, 'utf8'));
    const axeText = (a) => {
      if (!a) return 'n/a';
      const v = a.violations;
      return v.length ? `${v.length}: ${v.map((x) => `${x.id} (${x.impact}, ${x.nodes})`).join(', ')}` : '0';
    };
    lines.push('## Front-end theme `rupal_front` (standard profile)');
    lines.push('');
    lines.push('Made by `node scripts/screenshots-rupal-front.js` on the same scratch site after the journey above:');
    lines.push('it creates 12 articles (8 with an uploaded picture, tags made with the term form and picked in the autocomplete tags field), a basic page');
    lines.push('with a main menu link, a reader account and comments through the forms, then visits the public');
    lines.push('pages as an anonymous visitor and as the reader (login block, comment, reply). Each page has a');
    lines.push('desktop (light), a mobile and a dark one (`prefers-color-scheme: dark`, viewport at scale 1),');
    lines.push('each checked by axe; "JS errors" counts uncaught errors and console errors of the three visits.');
    lines.push('');
    lines.push('| # | Page | URL | Status | axe (light / mobile / dark) | core files | missing | JS errors | Notes |');
    lines.push('|---|---|---|---|---|---|---|---|---|');
    for (const p of front) {
      const shots = p.file ? `[${p.name}](${p.file}.png) ([mobile](${p.file}-mobile.png), [dark](${p.file}-dark.png))` : p.name;
      const axe = p.file ? `${axeText(p.axe)} / ${axeText(p.axeMobile)} / ${axeText(p.axeDark)}` : '-';
      lines.push(`| ${p.id} | ${shots} | \`${p.path}\` | ${p.status} | ${axe} | ${p.coreRequests.length} | ${p.missingTemplates.join(', ') || '-'} | ${p.file ? (p.jsErrors || []).length : '-'} | ${p.notes} |`);
    }
    lines.push('');
  }
  // The rich text editor journey (scripts/rupal-ui/editor-journey.js).
  const editorFile = path.join(out, 'results-editor.json');
  if (fs.existsSync(editorFile)) {
    const steps = JSON.parse(fs.readFileSync(editorFile, 'utf8'));
    lines.push('## Rich text editor');
    lines.push('');
    lines.push('Made by `node scripts/rupal-ui/editor-journey.js --url <url> --site <site dir>` on a fresh scratch');
    lines.push('site: an article written with the editor (heading, bold, link, list), the saved row and page, the');
    lines.push('edit form (round trip, toolbar state, paste, undo, `#states`), source editing and the format switch.');
    lines.push('Every step: axe-core WCAG 2.x A/AA, JS errors, `/core/` requests; 1280 px wide, 256 colors.');
    lines.push('');
    lines.push('| Screenshot | URL | axe | core files | JS errors | Notes |');
    lines.push('|---|---|---|---|---|---|');
    for (const st of steps) {
      lines.push(`| [${st.file.replace(/\.png$/, '')}](${st.file}) | \`${st.url.replace(/\/node\/\d+/, '/node/N')}\` | ${st.axe} | ${st.core} | ${st.js} | ${st.notes} |`);
    }
    lines.push('');
  }
  // An optional server-side trace summary (`trace.md` next to the
  // screenshots, written by whoever ran `rupal serve` under strace).
  const trace = path.join(out, 'trace.md');
  if (fs.existsSync(trace)) {
    lines.push(fs.readFileSync(trace, 'utf8').trimEnd());
    lines.push('');
  }
  lines.push('## Not in this slice');
  lines.push('');
  lines.push('The client side (htmx and Rupal\'s plain JS modules)');
  lines.push('is in the slice: form AJAX (pages 22-24), dialogs (17, 27, 30-32), tabledrag');
  lines.push('(15-21), autocomplete (23), `#states` (28), machine names (27, 34), vertical tabs (34),');
  lines.push('password strength (36), BigPipe placeholders (streamed as `<template>`; none left on any');
  lines.push('page). Not yet: the media library and layout builder dialogs and off-canvas (their modules');
  lines.push('are not in `standard`), the Views UI preview and the other Views UI dialogs beyond adding a');
  lines.push('field, the rich text editor\'s image upload, the navigation module\'s sidebar (not printed: the admin');
  lines.push('theme has its own), and all pages on sites whose theme is still `default_admin`/Olivero');
  lines.push('(they keep the Twig path).');
  lines.push('');
  fs.writeFileSync(path.join(out, 'README.md'), lines.join('\n'));
}

if (readmeOnly) {
  // Rewrites README.md from results.json (after editing trace.md).
  const own = path.join(out, 'results.json');
  if (fs.existsSync(own)) pages.push(...JSON.parse(fs.readFileSync(own, 'utf8')));
  writeReadme();
} else main().catch((e) => {
  console.error(e);
  process.exit(1);
});
