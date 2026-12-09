// Screenshots, browser journey and axe check of Rupal's front-end theme
// `rupal_front`: the public site
// of `standard` with Rupal's own templates, CSS and JS. No PHP comparison.
//
// Usage (from the repository root, on a fresh scratch site):
//   RUPAL_DRUPAL_ROOT=tmp/drupal scripts/rupal-ui/site.sh /tmp/rupal-ui target/debug/rupal
//   scripts/rupal-ui/site.sh /tmp/rupal-ui --serve 8097 target/debug/rupal
//   node scripts/screenshots-rupal-front.js [--url http://127.0.0.1:8097] [--out docs/screenshots/rupal]
//
// Setup (admin, through the forms of the site): 12 articles (body, category,
// topics, tags typed as bare names with "Add another item" between them: a
// new name autocreates the term, a known one matches it; 8 with an uploaded picture),
// a basic page with a main menu link, a reader account, two comments and a
// reply. Journey: the front page and its second page, the RSS feed, an
// article as an anonymous visitor (no comment form: `standard` lets only
// authenticated users post), a tag page, the basic page, 404 and 403, the
// mobile menu; then the reader logs in through the login block, posts a
// comment and a reply. Each page gets a desktop screenshot (1280 wide, light
// scheme), a mobile one (390 wide) and a dark one (prefers-color-scheme:
// dark, the viewport at scale 1), each checked by axe-core (WCAG 2.x A/AA) and for requests below
// /core/, missing templates, JS errors and BigPipe placeholders left. Writes
// <out>/NN-<page>*.png (numbers 50 and up) and results-front.json, then README.md (with the rows of
// results.json). Needs axe-core (AXE_CORE=<path to axe.min.js>). Scratch
// sites only: the journey writes content.
'use strict';
const { chromium } = require('playwright');
const fillText = require('./rupal-ui/fill-text');
const quantize = require('./rupal-ui/quantize');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');
const sampleImages = require('./rupal-ui/sample-images.js');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const out = path.resolve(arg('out', path.join(__dirname, '..', 'docs', 'screenshots', 'rupal')));
const admin = { name: arg('user', 'admin'), pass: arg('pass', 'admin') };
const reader = { name: 'reader', pass: 'reader-pass-1', mail: 'reader@example.com' };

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
const AXE = axeSource();

// The sample content: title, category, topics, tags, picture (index or
// null), body paragraphs. Written for this journey.
const ARTICLES = [
  ['Rupal serves its first page', 'news', ['rust'], 'Rust, Release', 0, [
    'The first page that Rupal served came from the same database as a PHP site: the same tables, the same configuration, the same cache tags.',
    'Nothing in the page came from a PHP template. The markup, the stylesheet and the small script are Rupal\'s own.',
  ]],
  ['Reading a configuration export', 'guide', ['web'], 'Configuration, Guide', 1, [
    'A configuration export is a folder of YAML files, one per configuration object. Rupal reads and writes the same files.',
    'Import a folder with the command line, then compare the active configuration with the export.',
  ]],
  ['Accessible forms without a framework', 'guide', ['accessibility', 'web'], 'Accessibility, Forms', 2, [
    'Every form element has a label, a description tied to it with aria-describedby, and an error message that a screen reader announces.',
    'The styles keep a visible focus ring and a contrast ratio of at least 4.5 to 1 in the light and the dark scheme.',
  ]],
  ['Release notes 0.6', 'release', ['performance'], 'Release, Performance', null, [
    'Version 0.6 renders every public page with the new front-end theme and loads no file of a PHP installation.',
    'The theme files are compiled into the binary and served with long cache lifetimes.',
  ]],
  ['Teasers, full pages and view modes', 'guide', ['web'], 'Guide, Theming', 3, [
    'A teaser shows the picture, the title, the date and a short summary. The full page shows the large picture, the whole text, the tags and the comments.',
    'Both come from the same templates; the view mode adds a class that the stylesheet uses.',
  ]],
  ['Measuring a page cache hit', 'news', ['performance', 'rust'], 'Performance, Rust', 4, [
    'An anonymous visitor who asks for a cached page gets it from the page cache without a database query for the content.',
    'The response carries the same cache headers as before: the max age of the site settings and a validator.',
  ]],
  ['Comments in threads', 'guide', ['web'], 'Comments, Guide', null, [
    'Comments on an article are threaded: a reply sits below the comment it answers, indented one step.',
    'Authenticated users post comments without approval; anonymous visitors read them.',
  ]],
  ['Dark mode that follows the system', 'news', ['accessibility'], 'Accessibility, Theming', 5, [
    'The theme follows the colour scheme of the operating system. Every colour is a design token with a light and a dark value.',
    'Pictures keep their colours; borders and text change so that the contrast stays above the WCAG AA limits.',
  ]],
  ['Tags and term pages', 'guide', ['web'], 'Guide, Taxonomy', 0, [
    'Each tag of an article links to the page of the term. The term page lists every article with that tag, newest first, with a pager and a feed.',
  ]],
  ['Responsive pictures', 'guide', ['performance', 'web'], 'Performance, Theming', 1, [
    'The article picture has a set of sizes. The browser picks the smallest file that fills the column at the screen\'s pixel density.',
    'Lists use a smaller image style and load pictures lazily.',
  ]],
  ['A menu for small screens', 'news', ['accessibility', 'web'], 'Accessibility, Theming', null, [
    'On a narrow screen the main and account menus move behind a Menu button. The button tells assistive technology whether the menu is open, and Escape closes it.',
    'Without JavaScript the menus stay visible.',
  ]],
  ['Rupal and Drupal data', 'news', ['rust', 'web'], 'Rust, Configuration', 2, [
    'Rupal keeps the data formats of Drupal 12: a site can move from PHP to Rupal and keep its content and configuration.',
    'The pages, templates and styles are Rupal\'s own.',
  ]],
];

const results = [];
function record(entry) {
  results.push(entry);
  const v = (x) => (x ? x.violations.length : 'n/a');
  console.log(`${entry.id} ${entry.name} ${entry.path} -> ${entry.status} (axe light: ${v(entry.axe)}, mobile: ${v(entry.axeMobile)}, dark: ${v(entry.axeDark)}, core files: ${entry.coreRequests.length}, missing templates: ${entry.missingTemplates.length}, JS errors: ${(entry.jsErrors || []).length})`);
  for (const e of entry.jsErrors || []) console.log(`   js ${e}`);
  for (const [label, a] of [['light', entry.axe], ['mobile', entry.axeMobile], ['dark', entry.axeDark]]) {
    if (!a) continue;
    for (const x of a.violations) console.log(`   axe ${label} ${x.id} (${x.impact}): ${x.help} ${x.targets.join(' | ')}`);
  }
}

async function runAxe(page) {
  await page.addScriptTag({ content: AXE });
  return page.evaluate(async () => {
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
}

async function missingTemplates(page) {
  return page.evaluate(() => {
    const found = [];
    const walker = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
    while (walker.nextNode()) {
      const m = walker.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
      if (m) found.push(m[1]);
    }
    return found;
  });
}

// A browser context with a request log (status of the main frame, files
// below /core/).
async function tab(browser, options) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  const state = { status: 0, core: new Set(), errors: [] };
  page.on('pageerror', (e) => state.errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') state.errors.push(m.text()); });
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) state.core.add(u.pathname);
  });
  page.on('response', (r) => {
    if (r.request().isNavigationRequest() && r.request().frame() === page.mainFrame()) state.status = r.status();
  });
  return { context, page, state };
}

const DESKTOP = { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2, colorScheme: 'light' };
const MOBILE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: 'light' };
// The dark variant is a viewport screenshot at scale 1 (axe still checks the
// whole page): the scheme is the point, and it keeps the files small.
const DARK = { viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: 'dark' };

async function submit(page, selector) {
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click(selector)]);
}

async function login(page, who) {
  await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
  await page.fill('input[name="name"]', who.name);
  await page.fill('input[name="pass"]', who.pass);
  await submit(page, '#edit-submit');
  if (!/\/user\/\d+/.test(page.url())) throw new Error(`login of ${who.name} failed: ${page.url()}`);
}

async function logout(page) {
  await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
  const confirm = page.locator('#edit-submit');
  if (await confirm.count()) await submit(page, '#edit-submit');
}

function nodeId(page) {
  const m = new URL(page.url()).pathname.match(/^\/node\/(\d+)$/);
  if (!m) throw new Error(`not a node page: ${page.url()}`);
  return Number(m[1]);
}

// Setup through the forms, as the administrator.
async function createContent(page, pictures) {
  const nids = [];
  for (const [title, category, topics, tags, picture, body] of ARTICLES) {
    await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    if (picture !== null) {
      // The image widget uploads on change (htmx) and adds the alternative
      // text field.
      await page.setInputFiles('input[type="file"][name="files[field_image_0]"]', pictures[picture]);
      await page.waitForSelector('input[name="field_image[0][alt]"]');
      await page.fill('input[name="field_image[0][alt]"]', `Drawing of hills under a sun, picture ${picture + 1}`);
    }
    await page.fill('input[name="title[0][value]"]', title);
    await fillText(page, 'textarea[name="body[0][value]"]', body.map((p) => `<p>${p}</p>`).join('\n'));
    await page.selectOption('select[name="field_category"]', category);
    for (const t of topics) await page.check(`input[name="field_topics[${t}]"]`);
    // Tags: bare names, as a visitor types them without the autocomplete
    // (`matchEntityByTitle()` matches a known term, auto_create makes a new
    // one), one item each with "Add another item" (htmx) between them.
    const names = tags.split(',').map((x) => x.trim());
    for (let i = 0; i < names.length; i++) {
      if (i > 0) {
        await page.click('input[name="field_tags_add_more"]');
        await page.waitForSelector(`input[name="field_tags[${i}][target_id]"]`);
      }
      await page.fill(`input[name="field_tags[${i}][target_id]"]`, names[i]);
      await page.keyboard.press('Escape');
    }
    await submit(page, '#edit-submit');
    nids.push(nodeId(page));
  }
  // A basic page with a link in the main menu; not on the front page.
  await page.goto(`${base}/node/add/page`, { waitUntil: 'networkidle' });
  await page.fill('input[name="title[0][value]"]', 'About Rupal');
  await fillText(page, 'textarea[name="body[0][value]"]', [
    '<p>Rupal is a web content system written in Rust. It reads and writes the data of a Drupal 12 site: content, configuration, users and files.</p>',
    '<h2>What this site shows</h2>',
    '<p>The articles on the front page, their tags and comments, and this page are rendered by Rupal\'s own front-end theme.</p>',
    '<ul><li>Articles with pictures, tags and comments</li><li>Term pages with feeds</li><li>A menu for small screens</li></ul>',
  ].join('\n'));
  if (await page.locator('input[name="promote[value]"]').isChecked()) await page.uncheck('input[name="promote[value]"]');
  await submit(page, '#edit-submit');
  const pageNid = nodeId(page);
  // Its main menu link, through the menu link form (the node form's menu
  // settings do not save a link in Rupal yet).
  await page.goto(`${base}/admin/structure/menu/manage/main/add`, { waitUntil: 'networkidle' });
  await page.fill('input[name="title[0][value]"]', 'About');
  await page.fill('input[name="link[0][uri]"]', `/node/${pageNid}`);
  await page.fill('input[name="weight[0][value]"]', '10');
  await submit(page, '#edit-submit');

  // The reader account (authenticated: may post comments without approval).
  await page.goto(`${base}/admin/people/create`, { waitUntil: 'networkidle' });
  await page.fill('input[name="mail"]', reader.mail);
  await page.fill('input[name="name"]', reader.name);
  await page.fill('input[name="pass[pass1]"]', reader.pass);
  await page.fill('input[name="pass[pass2]"]', reader.pass);
  await page.check('#edit-status-1');
  await submit(page, '#edit-submit');

  // Two comments and a reply on the newest article, by the administrator.
  const newest = nids[nids.length - 1];
  await postComment(page, newest, 'Welcome', 'This is the first comment on the new front end.');
  await postComment(page, newest, 'A question about feeds', 'Does every tag page have its own RSS feed?');
  return { nids, pageNid, newest };
}

async function postComment(page, nid, subject, body) {
  await page.goto(`${base}/node/${nid}`, { waitUntil: 'networkidle' });
  return fillComment(page, subject, body);
}

async function fillComment(page, subject, body) {
  if (await page.locator('input[name="subject[0][value]"]').count()) {
    await page.fill('input[name="subject[0][value]"]', subject);
  }
  await fillText(page, 'textarea[name="comment_body[0][value]"]', body);
  await submit(page, 'form.comment-form #edit-submit, form[id^="comment-form"] #edit-submit');
}

// Screenshots of one URL: desktop light (with the journey's page if given),
// mobile and dark, each with axe.
async function shoot(browser, cookies, id, name, url, notes, opts = {}) {
  const file = `${id}-${name}`;
  const entry = { id, name, path: url, notes, file, coreRequests: [], missingTemplates: [], jsErrors: [] };
  for (const [variant, options, suffix] of [['light', DESKTOP, ''], ['mobile', MOBILE, '-mobile'], ['dark', DARK, '-dark']]) {
    const t = await tab(browser, options);
    if (cookies.length) await t.context.addCookies(cookies);
    await t.page.goto(base + url, { waitUntil: 'networkidle' });
    if (opts.before) await opts.before(t.page, variant);
    // BigPipe: no placeholder may be left after the page loaded.
    const left = await t.page.evaluate(() => document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length);
    if (left) throw new Error(`${id} ${name} (${variant}): ${left} BigPipe placeholder(s) left after load`);
    const axe = await runAxe(t.page);
    if (variant === 'light') {
      entry.status = t.state.status;
      entry.axe = axe;
      entry.missingTemplates = await missingTemplates(t.page);
    } else if (variant === 'mobile') {
      entry.axeMobile = axe;
    } else {
      entry.axeDark = axe;
    }
    entry.coreRequests = [...new Set([...entry.coreRequests, ...t.state.core])];
    entry.jsErrors.push(...t.state.errors.map((e) => `${variant}: ${e}`));
    await t.page.screenshot({ path: path.join(out, `${file}${suffix}.png`), fullPage: !opts.viewportOnly && variant !== 'dark' });
    await t.context.close();
  }
  record(entry);
  return entry;
}

async function main() {
  fs.mkdirSync(out, { recursive: true });
  for (const f of fs.readdirSync(out)) {
    const n = Number(f.slice(0, 2));
    if (f.endsWith('.png') && n >= 50) fs.unlinkSync(path.join(out, f));
  }
  const pictures = sampleImages.write(fs.mkdtempSync(path.join(os.tmpdir(), 'rupal-front-')), 6);
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  try {
    // Setup as the administrator.
    const adminTab = await tab(browser, DESKTOP);
    await login(adminTab.page, admin);
    const content = await createContent(adminTab.page, pictures);
    await logout(adminTab.page);
    await adminTab.context.close();
    const { nids, pageNid, newest } = content;
    const tagged = nids[0];

    // Anonymous pages.
    const anon = [];
    await shoot(browser, anon, '50', 'front-page', '/node', 'Front page: the promoted_content view (10 teasers, pager, feed link), login block in the sidebar.');
    await shoot(browser, anon, '51', 'front-page-2', '/node?page=1', 'Second page of the front page (pager).');
    // The RSS feed stays as it is: a feed of the view, not a theme page.
    const feed = await (await tab(browser, DESKTOP)).page.request.get(`${base}/rss.xml`);
    const xml = await feed.text();
    const feedItems = (xml.match(/<item>/g) || []).length;
    results.push({ id: '--', name: 'rss', path: '/rss.xml', status: feed.status(), notes: `RSS feed of the front page view: ${feed.headers()['content-type']}, ${feedItems} items (not a theme page; no screenshot).`, file: null, coreRequests: [], missingTemplates: [] });
    console.log(`-- rss /rss.xml -> ${feed.status()} ${feed.headers()['content-type']} items ${feedItems}`);
    if (feed.status() !== 200 || feedItems === 0) throw new Error('rss.xml: no items');
    await shoot(browser, anon, '52', 'article-anonymous', `/node/${newest}`, 'Article as an anonymous visitor: responsive picture, body, category, topics, tags, the comment thread; no comment form (standard lets only authenticated users post).');
    // The tag page of the first tag of the first article.
    const t = await tab(browser, DESKTOP);
    await t.page.goto(`${base}/node/${tagged}`, { waitUntil: 'networkidle' });
    if (!(await t.page.locator(`.r-site-nav__primary a[href="/node/${pageNid}"]`).count())) throw new Error('main menu: no link to the basic page');
    const tagHref = await t.page.locator('.r-field--field-tags a').first().getAttribute('href');
    await t.context.close();
    if (!tagHref) throw new Error('no tag link on the article');
    await shoot(browser, anon, '53', 'tag-page', tagHref, 'Taxonomy term page: the taxonomy_term view (teasers of the tag, feed link).');
    await shoot(browser, anon, '54', 'basic-page', `/node/${pageNid}`, 'Basic page (no author line), linked from the main menu ("About").');
    await shoot(browser, anon, '55', 'not-found', '/this-page-does-not-exist', '404 page in rupal_front.');
    await shoot(browser, anon, '56', 'access-denied', '/admin', '403 page in rupal_front for an anonymous visitor.');
    await shoot(browser, anon, '57', 'mobile-menu-open', '/node', 'The mobile menu opened through the "Menu" button (mobile screenshot); the desktop and dark ones show the header.', {
      before: async (page, variant) => {
        if (variant !== 'mobile') return;
        const toggle = page.locator('.r-nav-toggle');
        if (!(await toggle.isVisible())) throw new Error('mobile: no Menu button');
        if ((await toggle.getAttribute('aria-expanded')) !== 'false') throw new Error('mobile: menu open before the click');
        if (await page.locator('#r-site-nav .r-menu').first().isVisible()) throw new Error('mobile: menu visible before the click');
        await toggle.click();
        if ((await toggle.getAttribute('aria-expanded')) !== 'true') throw new Error('mobile: aria-expanded not true');
        if (!(await page.locator('#r-site-nav .r-menu').first().isVisible())) throw new Error('mobile: menu not visible after the click');
      },
      viewportOnly: true,
    });

    // The reader logs in through the login block of the front page.
    const r = await tab(browser, DESKTOP);
    await r.page.goto(`${base}/node`, { waitUntil: 'networkidle' });
    const block = r.page.locator('.r-site-sidebar form');
    await block.locator('input[name="name"]').fill(reader.name);
    await block.locator('input[name="pass"]').fill(reader.pass);
    await Promise.all([r.page.waitForNavigation({ waitUntil: 'networkidle' }), block.locator('input[type="submit"]').click()]);
    const cookies = await r.context.cookies();
    if (!cookies.some((c) => /^S?SESS/.test(c.name))) throw new Error('login block: no session cookie');
    await shoot(browser, cookies, '58', 'front-page-reader', '/node', 'Front page after logging in through the login block (account menu: My account, Log out; no login block); viewport screenshots.', { viewportOnly: true });
    await shoot(browser, cookies, '59', 'article-comment-form', `/node/${newest}`, 'Article for an authenticated user: the comment thread and the "Add new comment" form.');
    // Post a comment, then reply to the first comment.
    await r.page.goto(`${base}/node/${newest}`, { waitUntil: 'networkidle' });
    await fillComment(r.page, 'Feeds per tag', 'Yes: every tag page links to its own feed at the end of the list.');
    if (!(await r.page.locator('.r-comment').count())) throw new Error('comment: no comment on the page after posting');
    const replyHref = await r.page.locator('.r-comment a[href*="/comment/reply/"]').first().getAttribute('href');
    if (!replyHref) throw new Error('comment: no reply link');
    await shoot(browser, cookies, '60', 'comment-reply-form', replyHref, 'The reply page: the comment being answered and the reply form.');
    await r.page.goto(base + replyHref, { waitUntil: 'networkidle' });
    await fillComment(r.page, 'Thanks', 'Thank you, the feed of the Guide tag works in my reader.');
    const indented = await r.page.locator('.r-comments .indented .r-comment').count();
    if (!indented) throw new Error('reply: not shown as an indented comment');
    await shoot(browser, cookies, '61', 'article-thread', new URL(r.page.url()).pathname, `The article after the comment and the reply: threaded comments (${indented} indented).`);
    await logout(r.page);
    await r.context.close();
  } finally {
    await browser.close();
    quantize(fs.readdirSync(out).filter((f) => f.endsWith('.png') && Number(f.slice(0, 2)) >= 50).map((f) => path.join(out, f)));
    fs.writeFileSync(path.join(out, 'results-front.json'), JSON.stringify(results, null, 2) + '\n');
    // README.md with the rows of both journeys.
    try {
      execFileSync(process.execPath, [path.join(__dirname, 'screenshots-rupal.js'), '--readme-only', '--url', base, '--out', out], { stdio: 'inherit' });
    } catch (e) {
      console.error(`README.md not written: ${e.message}`);
    }
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
