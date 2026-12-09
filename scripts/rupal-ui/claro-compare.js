// Side-by-side screenshots and measured styles of the administration pages'
// content area (everything right of the sidebar): Drupal 12's Claro admin
// theme on the PHP reference site (a visual reference only, read-only) and
// Rupal Admin on a Rupal scratch site (docs/screenshots/rupal/claro).
//
//   node scripts/rupal-ui/claro-compare.js [--drupal http://rupal-ref.ddev.site]
//        [--rupal http://127.0.0.1:8097] [--out docs/screenshots/rupal/claro]
//        [--only drupal|rupal] [--page NN]
//
// Both sides log in as admin/admin and log out in `finally` (the reference
// site through /user/logout/confirm). Nothing is saved on the reference site:
// the error message comes from a failed validation (an empty required field),
// the pager page is read only. Writes NN-<page>-drupal-reference.png,
// NN-<page>-rupal.png and measure.json (computed styles per side and page);
// `claro-diff.py` compares the PNGs and prints the tables.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const out = path.resolve(arg('out', path.join(__dirname, '..', '..', 'docs', 'screenshots', 'rupal', 'claro')));
const only = arg('only', '');
const onlyPage = arg('page', '');

const PROPS = ['background-color', 'color', 'font-size', 'font-weight', 'line-height', 'letter-spacing', 'padding-top', 'padding-right',
  'padding-bottom', 'padding-left', 'border-top', 'border-bottom', 'border-left', 'border-radius', 'box-shadow', 'min-height'];

// Named elements: [Drupal selector, Rupal selector].
const EL = {
  page: ['body', 'body'],
  topbar: ['.top-bar', '.r-admin__header'],
  crumb: ['.top-bar .breadcrumb__item:nth-child(2) .breadcrumb__link', '.r-admin__header .r-breadcrumb li:nth-child(2) a'],
  back: ['.top-bar .breadcrumb__item:first-child .breadcrumb__link', '.r-admin__header .r-breadcrumb__back'],
  action: ['.top-bar .local-actions__item a', '.r-admin__header .r-actions__item a'],
  title: ['h1.page-title', 'h1.r-page-title'],
  tab: ['.tabs--primary .tabs__tab:not(.is-active) a', '.r-tabs--primary .r-tabs__tab:not(.r-tabs__tab--active) a'],
  tabActive: ['.tabs--primary a.tabs__link.is-active', '.r-tabs--primary .r-tabs__tab--active a'],
  filters: ['.views-exposed-form', '.r-exposed-form'],
  label: ['.form-item__label', '.r-label'],
  input: ['input.form-text', 'input.form-text'],
  select: ['select.form-select', 'select.r-select'],
  button: ['input.button:not(.button--primary)', 'input.button:not(.button--primary)'],
  tableCard: ['.layer-wrapper', '.r-region--content > .r-table-wrapper'],
  card: ['.view-content', '.r-view > .views-form, .r-view > .r-table-wrapper'],
  th: ['thead th:not(.is-active):not(.select-all)', 'thead th:not(.r-table__sorted):not(.select-all)'],
  thActive: ['th.is-active a', 'th.r-table__sorted a'],
  td: ['tbody td', 'tbody td'],
  row: ['tbody tr', 'tbody tr'],
  marker: ['.marker', '.r-marker'],
  dropbutton: ['.dropbutton', '.r-dropbutton'],
  dropLink: ['.dropbutton__item:first-child a', '.r-dropbutton__main a'],
  bulk: ['.views-bulk-actions', '.views-bulk-actions'],
  bulkButton: ['.views-bulk-actions input.button--primary', '.views-bulk-actions input.button--primary'],
  checkbox: ['td input.form-checkbox', 'td input[type="checkbox"]'],
  list: ['.admin-list', '.r-region--content > .r-admin-list'],
  item: ['.admin-item', '.r-admin-list__item'],
  itemTitle: ['.admin-item__title', '.r-admin-list__title a'],
  itemDesc: ['.admin-item__description', '.r-admin-list__description'],
  panel: ['.panel', '.r-panel'],
  panelTitle: ['.panel__title', '.r-panel__title'],
  form: ['form.system-site-information-settings', 'form.r-form'],
  details: ['details.details', 'details.r-details'],
  summary: ['summary.details__summary', 'summary.r-details__summary'],
  description: ['.form-item__description', '.r-description'],
  required: ['.form-required::after', '.r-label--required::after'],
  primary: ['.form-actions input.button--primary', '.form-actions input.button--primary'],
  main: ['.layout-region--main', '.r-node-form__main'],
  meta: ['.layout-region--secondary', '.r-node-form__side'],
  metaItem: ['.entity-meta__last-saved', '.entity-meta__last-saved'],
  metaSummary: ['.entity-meta details summary', '.r-node-form__side details:not([hidden]) > summary'],
  toggle: ['#edit-status-value', '#edit-status-value'],
  message: ['.messages', '.r-message'],
  messageTitle: ['.messages__title', '.r-message__title'],
  inputError: ['input.error', 'input.error'],
  pager: ['.pager__item.is-active, .pager__item--active', '.r-pager__item--active a'],
  pagerNext: ['.pager__item--next .pager__link', '.r-pager__item--next a'],
  badge: ['.field-ui-pill', '.field-ui-pill'],
  // Extend, Uninstall, the views list and edit page.
  moduleRow: ['tr.module-list__module', 'tr.r-modules__row'],
  moduleName: ['.module-list__module-name', '.r-modules__label'],
  moduleDetails: ['details.module-list__module-details', 'details.r-modules__details'],
  moduleSummary: ['summary.module-list__module-summary', 'summary.r-modules__summary'],
  packageSummary: ['details.package-listing > summary', '#system-modules > details > summary'],
  filterText: ['input.table-filter-text', 'input.table-filter-text'],
  viewsCard: ['#views-entity-list', '#views-entity-list'],
  viewsName: ['.views-ui-view-name strong', '.r-views-listing__name'],
  viewsFilter: ['input.views-filter-text', 'input.views-filter-text'],
  displayTop: ['#views-display-top', '#views-display-top'],
  displayTab: ['#views-display-menu-tabs li.is-active a', '#views-display-menu-tabs li.r-tabs__tab--active a'],
  displayAdd: ['#views-display-menu-tabs li.add > a', '.r-views-add > summary'],
  displayActions: ['.views-ui-display-tab-actions .dropbutton-wrapper', '.views-ui-display-tab-actions .r-dropbutton'],
};

// Pages: number, name, path, elements to measure, an optional step after load.
const PAGES = [
  ['01', 'admin-people', '/admin/people', ['page', 'topbar', 'back', 'crumb', 'action', 'title', 'tab', 'tabActive', 'filters', 'label', 'input', 'select', 'button', 'card', 'th', 'thActive', 'td', 'row', 'marker', 'dropbutton', 'dropLink', 'bulk', 'bulkButton', 'checkbox']],
  ['02', 'admin-content', '/admin/content', ['filters', 'card', 'thActive', 'row', 'marker', 'bulk']],
  ['03', 'admin-index', '/admin', ['title', 'list', 'item', 'itemTitle', 'itemDesc']],
  ['04', 'admin-config', '/admin/config', ['panel', 'panelTitle', 'item', 'itemTitle', 'itemDesc']],
  ['05', 'node-add-article', '/node/add/article', ['main', 'meta', 'metaItem', 'metaSummary', 'toggle', 'primary', 'button']],
  ['06', 'manage-fields', '/admin/structure/types/manage/article/fields', ['action', 'tabActive', 'tableCard', 'th', 'td', 'badge', 'dropbutton']],
  ['07', 'site-information', '/admin/config/system/site-information', ['form', 'details', 'summary', 'label', 'input', 'description', 'required', 'primary']],
  ['08', 'error-message', '/admin/config/system/site-information', ['message', 'messageTitle', 'inputError'], 'error'],
  ['09', 'table-pager', '/admin/reports/dblog', ['pager', 'pagerNext', 'card'], 'bottom'],
  ['10', 'extend', '/admin/modules', ['title', 'tab', 'filterText', 'packageSummary', 'moduleRow', 'moduleName', 'moduleDetails', 'moduleSummary', 'checkbox']],
  ['11', 'uninstall', '/admin/modules/uninstall', ['filterText', 'th', 'moduleRow', 'moduleName', 'checkbox']],
  ['12', 'views-list', '/admin/structure/views', ['action', 'viewsCard', 'viewsFilter', 'th', 'viewsName', 'td', 'dropbutton']],
  ['13', 'views-edit', '/admin/structure/views/view/content', ['displayTop', 'displayTab', 'displayAdd', 'displayActions']],
];

const SITES = {
  drupal: { base: arg('drupal', 'http://rupal-ref.ddev.site') },
  rupal: { base: arg('rupal', 'http://127.0.0.1:8097') },
};

async function measure(page, side, names) {
  const sel = {};
  for (const n of names) sel[n] = EL[n][side === 'drupal' ? 0 : 1];
  return page.evaluate(([sel, props]) => {
    const cv = document.createElement('canvas');
    cv.width = cv.height = 1;
    const x = cv.getContext('2d');
    const hex = (c) => {
      x.clearRect(0, 0, 1, 1);
      x.fillStyle = '#000';
      x.fillStyle = c;
      x.fillRect(0, 0, 1, 1);
      const d = x.getImageData(0, 0, 1, 1).data;
      return '#' + [d[0], d[1], d[2]].map((n) => n.toString(16).padStart(2, '0')).join('') + (d[3] < 255 ? `/${(d[3] / 255).toFixed(2)}` : '');
    };
    const r = {};
    for (const [n, full] of Object.entries(sel)) {
      let s = full;
      let pseudo = null;
      const m = s.match(/^(.*)(::(?:before|after))$/);
      if (m) { s = m[1]; pseudo = m[2]; }
      const el = document.querySelector(s);
      if (!el) { r[n] = null; continue; }
      const cs = getComputedStyle(el, pseudo);
      const o = {};
      // Colors inside values (borders, shadows) as hex, so both sides compare.
      for (const p of props) o[p] = cs.getPropertyValue(p).replace(/(lch|lab|oklch|color|rgba?)\([^()]*\)/g, (c) => hex(c));
      o.colorHex = hex(cs.color);
      o.bgHex = hex(cs.backgroundColor);
      const b = el.getBoundingClientRect();
      o.rect = [b.x, b.y, b.width, b.height].map((v) => Math.round(v));
      r[n] = o;
    }
    return r;
  }, [sel, PROPS]);
}

async function run(name) {
  const site = SITES[name];
  const suffix = name === 'drupal' ? 'drupal-reference' : 'rupal';
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  const result = {};
  let loggedIn = false;
  try {
    await page.goto(site.base + '/user/login');
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation(), page.click('form [type="submit"]#edit-submit')]);
    loggedIn = true;
    for (const [nn, pname, p, names, step] of PAGES) {
      if (onlyPage && onlyPage !== nn) continue;
      await page.goto(site.base + p, { waitUntil: 'networkidle' });
      if (step === 'error') {
        // A failed validation: nothing is saved.
        await page.fill('#edit-site-name', '');
        await Promise.all([page.waitForNavigation(), page.click('form [type="submit"]#edit-submit')]);
        await page.waitForLoadState('networkidle');
      }
      await page.evaluate(() => document.fonts.ready);
      await page.mouse.move(1270, 790);
      if (step === 'bottom') {
        await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      }
      await page.waitForTimeout(400);
      result[pname] = await measure(page, name, names);
      await page.screenshot({ path: path.join(out, `${nn}-${pname}-${suffix}.png`) });
      console.log(`${name}: ${nn} ${pname}`);
    }
  } finally {
    if (loggedIn) {
      await page.evaluate(() => window.scrollTo(0, 0)).catch(() => {});
      if (name === 'drupal') {
        await page.goto(site.base + '/user/logout/confirm');
        await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]).catch((e) => console.log(`${name}: logout`, e.message));
      } else {
        await page.goto(site.base + '/admin');
        const href = await page.getAttribute('a[href^="/user/logout?token="]', 'href').catch(() => null);
        if (href) await page.goto(site.base + href);
      }
      const still = await page.goto(site.base + '/admin').then((r) => r.status());
      console.log(`${name}: logged out (/admin answers ${still})`);
    }
    await browser.close();
  }
  return result;
}

(async () => {
  fs.mkdirSync(out, { recursive: true });
  const file = path.join(out, 'measure.json');
  let all = {};
  try { all = JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { all = {}; }
  for (const name of ['drupal', 'rupal']) {
    if (only && only !== name) continue;
    all[name] = Object.assign(all[name] || {}, await run(name));
  }
  fs.writeFileSync(file, JSON.stringify(all, null, 1) + '\n');
  fs.writeFileSync(path.join(out, 'elements.json'), JSON.stringify(Object.fromEntries(PAGES.map((p) => [p[1], p[3]])), null, 1) + '\n');
  console.log(`wrote ${out}`);
})();
