// The revision pages and the account cancellation on Rupal's own themes,
// on a scratch site of
// scripts/rupal-ui/site.sh (`standard`, rupal_admin): a browser journey that
// creates an article with three revisions, a tag with three revisions and
// two accounts through the forms, then visits the node and term revision
// lists, revision pages, revert/delete forms, the entity permissions pages,
// the user edit redirect, the cancel form, the batch pages and the bulk
// cancel confirm form, and submits revert, delete, cancel and bulk cancel.
//
// Per page: HTTP status, X-Rupal-Not-Implemented, theme hooks without a
// Rupal template, axe-core violations (WCAG 2.x A/AA) of the page and of
// <main>, JS errors, requests below /core/.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/revisions-cancel-check.js --url http://127.0.0.1:<port> [--out <dir>]
//
// Exits 1 when a page has an issue. Scratch sites only (it writes content).
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const out = arg('out', '');
const AXE = fs.readFileSync(process.env.AXE_CORE || require.resolve('axe-core/axe.min.js'), 'utf8');

(async () => {
  if (out) fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  const core = new Set();
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) core.add(u.pathname);
  });
  const results = [];
  let bad = 0;
  let shot = 1;

  async function axe(selector) {
    await page.addScriptTag({ content: AXE });
    return page.evaluate(async (sel) => {
      const ctxNode = sel ? document.querySelector(sel) : document;
      if (!ctxNode) return [{ id: `no ${sel}`, nodes: 0, targets: [] }];
      // eslint-disable-next-line no-undef
      const r = await axe.run(ctxNode, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => ({ id: v.id, nodes: v.nodes.length, targets: v.nodes.slice(0, 3).map((n) => n.target.join(' ')) }));
    }, selector);
  }

  async function check(url, label, expect = 200) {
    errors.length = 0;
    const resp = await page.goto(base + url, { waitUntil: 'networkidle' });
    const status = resp.status();
    const ni = resp.headers()['x-rupal-not-implemented'] || '';
    const missing = await page.evaluate(() => {
      const m = [];
      const w = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
      while (w.nextNode()) {
        const x = w.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
        if (x) m.push(x[1]);
      }
      return [...new Set(m)];
    });
    const all = status === 200 ? await axe(null) : [];
    const main = status === 200 ? await axe('main') : [];
    const r = { url, label, status, ni, missing, axe: all, axeMain: main, js: [...errors] };
    const issue = status !== expect || ni || missing.length || all.length || main.length || errors.length;
    if (issue) bad += 1;
    results.push(r);
    console.log(`${status} ${url} ${label}${ni ? ` [501 ${ni}]` : ''} missing=${missing.join(',') || '-'} axe=${all.map((v) => `${v.id}:${v.nodes}`).join(',') || 0} main=${main.length} js=${errors.length}${issue ? ' ISSUE' : ''}`);
    for (const v of all) console.log(`   axe ${v.id}: ${v.targets.join(' | ')}`);
    if (out && status === 200) {
      await page.screenshot({ path: path.join(out, `${String(shot).padStart(2, '0')}-${label}.png`) });
      shot += 1;
    }
    return r;
  }

  async function submit(selector = '#edit-submit') {
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click(selector)]);
  }

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await submit('input[type="submit"]#edit-submit');

    // An article with three revisions.
    await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    await page.fill('input[name="title[0][value]"]', 'Revision article');
    const cat = page.locator('select[name="field_category"]');
    if (await cat.count()) await cat.selectOption({ index: 1 });
    await submit();
    const nid = page.url().match(/\/node\/(\d+)/)[1];
    for (const v of ['two', 'three']) {
      await page.goto(`${base}/node/${nid}/edit`, { waitUntil: 'networkidle' });
      await page.fill('input[name="title[0][value]"]', `Revision article ${v}`);
      const log = page.locator('textarea[name="revision_log[0][value]"]');
      if (await log.count()) await log.fill(`Revision ${v}`);
      await submit();
    }
    // A tag with three revisions.
    await page.goto(`${base}/admin/structure/taxonomy/manage/tags/add`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name[0][value]"]', 'Revision tag');
    await submit();
    const tid = (await page.evaluate(() => fetch('/admin/structure/taxonomy/manage/tags/overview').then((r) => r.text())))
      .match(/\/taxonomy\/term\/(\d+)\/edit/)[1];
    for (const v of ['two', 'three']) {
      await page.goto(`${base}/taxonomy/term/${tid}/edit`, { waitUntil: 'networkidle' });
      await page.fill('input[name="name[0][value]"]', `Revision tag ${v}`);
      const rev = page.locator('input[name="revision"]');
      if (await rev.count() && !(await rev.isChecked())) await rev.check();
      await submit();
    }
    // Two accounts.
    const uids = [];
    for (const name of ['cancel_one', 'cancel_two']) {
      await page.goto(`${base}/admin/people/create`, { waitUntil: 'networkidle' });
      await page.fill('input[name="mail"]', `${name}@example.com`);
      await page.fill('input[name="name"]', name);
      await page.fill('input[name="pass[pass1]"]', 'Pass-word-12345');
      await page.fill('input[name="pass[pass2]"]', 'Pass-word-12345');
      await submit();
      const html = await page.evaluate(() => fetch('/admin/people').then((r) => r.text()));
      uids.push(html.match(new RegExp(`href="/user/(\\d+)"[^>]*>${name}<`))[1]);
    }

    await check(`/node/${nid}/revisions`, 'node-revisions');
    await check(`/node/${nid}/revisions/1/view`, 'node-revision-view');
    await check(`/node/${nid}/revisions/1/revert`, 'node-revision-revert');
    await check(`/node/${nid}/revisions/1/revert/en`, 'node-revision-revert-translation');
    await check(`/node/${nid}/revisions/2/delete`, 'node-revision-delete');
    await check(`/taxonomy/term/${tid}/revisions`, 'term-revisions');
    await check(`/taxonomy/term/${tid}/revision/1/view`, 'term-revision-view');
    await check(`/taxonomy/term/${tid}/revision/1/revert`, 'term-revision-revert');
    await check(`/taxonomy/term/${tid}/revision/1/delete`, 'term-revision-delete');
    await check('/admin/structure/types/manage/article/permissions', 'article-permissions');
    await check('/admin/structure/taxonomy/manage/tags/overview/permissions', 'tags-permissions');
    await check('/admin/structure/block-content/manage/basic/permissions', 'basic-block-permissions');
    await check(`/user/${uids[0]}/cancel`, 'user-cancel');

    // Submits: revert, delete revision, term revert.
    await page.goto(`${base}/node/${nid}/revisions/1/revert`, { waitUntil: 'networkidle' });
    await submit();
    await check(new URL(page.url()).pathname, 'node-revisions-after-revert');
    await page.goto(`${base}/node/${nid}/revisions/2/delete`, { waitUntil: 'networkidle' });
    await submit();
    await page.goto(`${base}/taxonomy/term/${tid}/revision/1/revert`, { waitUntil: 'networkidle' });
    await submit();
    await check(new URL(page.url()).pathname, 'term-revisions-after-revert');

    // The user edit redirect.
    const edit = await page.goto(`${base}/user/edit`, { waitUntil: 'networkidle' });
    if (!/\/user\/1\/edit$/.test(page.url()) || edit.status() !== 200) {
      bad += 1;
      console.log(`ISSUE /user/edit ended at ${page.url()}`);
    }

    // Cancel the first account (block): the batch pages refresh themselves
    // (meta refresh) and end on the people list.
    await page.goto(`${base}/user/${uids[0]}/cancel`, { waitUntil: 'networkidle' });
    await page.check('input[name="user_cancel_method"][value="user_cancel_block"]');
    await page.click('#edit-submit');
    await page.waitForURL(/\/admin\/people/, { timeout: 30000 });
    await check('/admin/people', 'people-after-cancel');

    // Bulk cancel of the second account: the action, its confirm form, the batch.
    await page.goto(`${base}/admin/people`, { waitUntil: 'networkidle' });
    const box = page.locator(`input[name^="user_bulk_form"][value="${Buffer.from(JSON.stringify(['en', uids[1]])).toString('base64')}"]`);
    await box.check();
    await page.selectOption('select[name="action"]', 'user_cancel_user_action');
    await submit('#edit-submit--2, #edit-submit');
    await check(new URL(page.url()).pathname + new URL(page.url()).search, 'user-multiple-cancel');
    await page.check('input[name="user_cancel_method"][value="user_cancel_block"]');
    await page.click('#edit-submit');
    await page.waitForURL(/\/admin\/people/, { timeout: 30000 });
    await check('/admin/people', 'people-after-bulk-cancel');
  } finally {
    await browser.close();
  }
  if (out) fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(results, null, 1));
  console.log(`${results.length} pages, ${bad} with issues, /core/ requests: ${core.size}`);
  if (core.size) console.log([...core].join('\n'));
  process.exit(bad || core.size ? 1 : 0);
})();
