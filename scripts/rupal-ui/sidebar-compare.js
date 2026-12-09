// Side-by-side screenshots and measured styles of the administration sidebar:
// Drupal 12's Navigation sidebar on the PHP reference site (a visual reference
// only, read-only) and Rupal Admin's sidebar on a Rupal scratch site
// (docs/screenshots/rupal/sidebar).
//
//   node scripts/rupal-ui/sidebar-compare.js [--drupal http://rupal-ref.ddev.site]
//        [--rupal http://127.0.0.1:8097] [--out docs/screenshots/rupal/sidebar] [--only drupal|rupal]
//
// Both sides log in as admin/admin and log out in `finally` (the reference
// site through /user/logout/confirm). Nothing is saved on the reference site;
// the collapsed state lives in the browser's localStorage only. Writes
// NN-<state>-drupal-reference.png, NN-<state>-rupal.png, and measure.json
// (computed styles per side and state); `sidebar-diff.py` compares the PNGs.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const out = path.resolve(arg('out', path.join(__dirname, '..', '..', 'docs', 'screenshots', 'rupal', 'sidebar')));
const only = arg('only', '');

const PROPS = ['width', 'height', 'background-color', 'color', 'font-family', 'font-size', 'font-weight', 'font-variation-settings', 'line-height',
  'letter-spacing', 'padding-top', 'padding-right', 'padding-bottom', 'padding-left', 'gap', 'border-top', 'border-right', 'border-radius',
  'box-shadow', 'outline', 'transition'];

const SITES = {
  drupal: {
    base: arg('drupal', 'http://rupal-ref.ddev.site'),
    submit: '#edit-submit',
    sel: {
      sidebar: '.admin-toolbar',
      edge: '.admin-toolbar__content',
      logo: '.admin-toolbar__logo',
      item: '#admin-toolbar a[href="/admin/content/block"]',
      label: '#admin-toolbar a[href="/admin/content/block"] .toolbar-button__label',
      icon: '#admin-toolbar a[href="/admin/content/block"] svg',
      active: '#admin-toolbar .toolbar-button.is-active',
      parent: '#admin-toolbar button[aria-controls^="navigation-link--systemadmin-structure"]',
      chevron: '#admin-toolbar button[aria-controls^="navigation-link--systemadmin-structure"] svg:last-of-type',
      divider: '.admin-toolbar__content > .toolbar-block:nth-of-type(2)::after',
      footer: '.admin-toolbar__footer',
      collapse: '.admin-toolbar__expand-button',
      flyout: '[id^="navigation-link--systemadmin-structure"] .toolbar-popover__wrapper',
      flyoutTitle: '[id^="navigation-link--systemadmin-structure"] .toolbar-popover__header',
      subItem: '[id^="navigation-link--systemadmin-structure"] .toolbar-menu__item--level-1 > a.toolbar-button',
      tooltip: '.admin-toolbar__tooltip',
      bar: '.admin-toolbar-control-bar',
      barButton: '.admin-toolbar-control-bar button',
      overlay: '.admin-toolbar-overlay',
    },
  },
  rupal: {
    base: arg('rupal', 'http://127.0.0.1:8097'),
    submit: 'form [type="submit"]#edit-submit',
    sel: {
      sidebar: '.r-sidebar',
      edge: '.r-sidebar',
      logo: '.r-sidebar__logo',
      item: '.r-sidebar a[href="/admin/content/block"]',
      label: '.r-sidebar a[href="/admin/content/block"] .r-nav__label',
      icon: '.r-sidebar a[href="/admin/content/block"] .r-nav__icon',
      active: '.r-sidebar .r-nav__button.is-active',
      parent: '.r-nav__item--system-admin-structure > details > summary',
      chevron: '.r-nav__item--system-admin-structure > details > summary .r-nav__chevron',
      divider: '.r-nav__list--content',
      footer: '.r-nav__list--end',
      collapse: '[data-r-sidebar-collapse]',
      flyout: '.r-nav__item--system-admin-structure .r-nav__flyout',
      flyoutTitle: '.r-nav__item--system-admin-structure .r-nav__flyout-title',
      subItem: '.r-nav__item--system-admin-structure .r-nav__sub-link--level-2',
      tooltip: '.r-sidebar a[href="/admin/content/block"] .r-nav__label',
      bar: '.r-sidebar-bar',
      barButton: '[data-r-sidebar-open]',
      overlay: '.r-sidebar-overlay',
    },
  },
};

async function measure(page, sel, names) {
  return page.evaluate(([sel, names, props]) => {
    const toHex = (c) => {
      const cv = document.createElement('canvas');
      cv.width = cv.height = 1;
      const x = cv.getContext('2d');
      x.fillStyle = c;
      x.fillRect(0, 0, 1, 1);
      const d = x.getImageData(0, 0, 1, 1).data;
      return '#' + [d[0], d[1], d[2]].map((n) => n.toString(16).padStart(2, '0')).join('') + (d[3] < 255 ? `/${(d[3] / 255).toFixed(2)}` : '');
    };
    const r = {};
    for (const n of names) {
      let s = sel[n];
      let pseudo = null;
      const m = s.match(/^(.*)(::(?:before|after))$/);
      if (m) { s = m[1]; pseudo = m[2]; }
      const el = document.querySelector(s);
      if (!el) { r[n] = null; continue; }
      const cs = getComputedStyle(el, pseudo);
      const o = {};
      for (const p of props) o[p] = cs.getPropertyValue(p);
      o.colorHex = toHex(cs.color);
      o.bgHex = toHex(cs.backgroundColor);
      const b = el.getBoundingClientRect();
      o.rect = [b.x, b.y, b.width, b.height].map((v) => Math.round(v * 10) / 10);
      r[n] = o;
    }
    return r;
  }, [sel, names, PROPS]);
}

async function run(name) {
  const site = SITES[name];
  const suffix = name === 'drupal' ? 'drupal-reference' : 'rupal';
  const shot = (page, n, state) => page.screenshot({ path: path.join(out, `${n}-${state}-${suffix}.png`) });
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  const result = {};
  let loggedIn = false;
  const away = () => page.mouse.move(1100, 760);
  const s = site.sel;
  try {
    await page.goto(site.base + '/user/login');
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation(), page.click(site.submit)]);
    loggedIn = true;
    await page.goto(site.base + '/admin/content', { waitUntil: 'networkidle' });
    await page.evaluate(() => document.fonts.ready);
    await away();
    await page.waitForTimeout(400);
    result.expanded = await measure(page, s, ['sidebar', 'edge', 'logo', 'item', 'label', 'icon', 'active', 'parent', 'chevron', 'divider', 'footer', 'collapse']);
    await shot(page, '01', 'expanded');

    await page.click(s.parent);
    await away();
    await page.waitForTimeout(500);
    result.submenu = await measure(page, s, ['parent', 'flyout', 'flyoutTitle', 'subItem']);
    await shot(page, '02', 'submenu-structure');
    await page.click(s.parent);
    await away();
    await page.waitForTimeout(400);

    await page.click(s.collapse);
    await away();
    await page.waitForTimeout(600);
    result.collapsed = await measure(page, s, ['sidebar', 'item', 'active', 'collapse']);
    await shot(page, '03', 'collapsed');

    await page.hover(s.item);
    await page.waitForTimeout(500);
    result.collapsedHover = await measure(page, s, ['item', 'tooltip']);
    await shot(page, '06', 'collapsed-tooltip');
    await page.click(s.parent);
    await page.waitForTimeout(500);
    await page.mouse.move(1100, 760);
    await page.waitForTimeout(300);
    await shot(page, '07', 'collapsed-flyout');
    await page.click(s.parent);
    await page.waitForTimeout(300);
    await page.click(s.collapse);
    await away();
    await page.waitForTimeout(600);

    await page.hover(s.item);
    await page.waitForTimeout(400);
    result.hover = await measure(page, s, ['item', 'label', 'icon']);
    await shot(page, '04', 'hover-active');
    await away();

    // Keyboard focus on an item.
    await page.focus(s.item);
    await page.keyboard.press('Shift+Tab');
    await page.keyboard.press('Tab');
    await page.waitForTimeout(300);
    result.focus = await measure(page, s, ['item']);
    await shot(page, '08', 'focus');
    await page.evaluate(() => document.activeElement && document.activeElement.blur());

    await page.setViewportSize({ width: 390, height: 844 });
    await page.reload({ waitUntil: 'networkidle' });
    await page.waitForTimeout(400);
    result.mobileClosed = await measure(page, s, ['bar', 'barButton']);
    await page.click(s.barButton);
    await page.waitForTimeout(600);
    result.mobileOpen = await measure(page, s, ['sidebar', 'overlay', 'item']);
    await shot(page, '05', 'mobile-drawer');
  } finally {
    if (loggedIn) {
      await page.setViewportSize({ width: 1280, height: 800 });
      if (name === 'drupal') {
        await page.goto(site.base + '/user/logout/confirm');
        await Promise.all([page.waitForNavigation(), page.click(site.submit)]).catch((e) => console.log(`${name}: logout`, e.message));
      } else {
        // Rupal: the "Log out" link of the account menu (with its token).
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
    all[name] = await run(name);
  }
  fs.writeFileSync(file, JSON.stringify(all, null, 1) + '\n');
  console.log(`wrote ${out}`);
})();
