// The pages in scope of the phase 13 exit ("Every page in scope renders from
// Rupal's templates and passes its Playwright journey and axe check"), taken
// from Rupal's own route table (`rupal core:route --format json`), not from
// the PHP site, and crawled on a Rupal SQLite scratch site
// (scripts/rupal-ui/site.sh, demo-site.sh; scripts/rupal-ui/route-crawl.sh
// runs all profiles inside scripts/without-drupal.sh).
//
//   node scripts/rupal-ui/route-crawl.js --url http://127.0.0.1:<port> \
//        --rupal <binary> --settings <site>/settings.toml --profile <name> \
//        [--out <dir>] [--only <text>] [--no-phone] [--list]
//
// Scope: every route that answers GET, minus (each with its reason in the
// report): routes whose parameters cannot be filled from the site (one-time
// hashes, tempstore keys, a missing entity), side-effect routes (a CSRF token,
// logout, cron, BigPipe no-JS cookie, update fetch), machine routes (JSON,
// feeds, files, assets, autocomplete, AJAX endpoints). Every other route is a
// page: one URL each (its parameters filled with the first entity or config
// object of the site; the crawl first creates an article, a tag, a comment,
// a content block and a menu link through the forms when the site has none).
//
// Per page, as admin (the browser, 1280x800 and 390x844): HTTP status,
// X-Rupal-Not-Implemented, the `<!-- rupal: no template for X -->` markers,
// requests below /core/, JS errors, axe-core WCAG 2.x A/AA on the whole page
// at both widths, horizontal overflow. As anonymous: the status of every
// page; the pages anonymous may open (200) get the same checks, plus one 403
// and one 404 page. A page passes when it answers 200 (or a redirect / 403 /
// 404 that PHP gives too: recorded, checked when it renders HTML) with 0 of
// each. Writes <out>/routes-<profile>.json and <out>/routes-<profile>.md.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const bin = arg('rupal', '');
const settingsFile = arg('settings', '');
const profile = arg('profile', 'standard');
const out = path.resolve(arg('out', '.'));
const only = arg('only', '');
const phone = !process.argv.includes('--no-phone');
const listOnly = process.argv.includes('--list');
if (!bin || !settingsFile) {
  console.error('usage: route-crawl.js --url <base> --rupal <binary> --settings <settings.toml> --profile <name>');
  process.exit(2);
}

function rupal(...args) {
  return execFileSync(bin, ['--settings', settingsFile, ...args], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });
}
function sql(query) {
  return rupal('sql:query', query).split('\n').filter((l) => l !== '').map((l) => l.split('\t'));
}
function first(query) {
  const rows = sql(query);
  return rows.length ? rows[0][0] : null;
}
function tableExists(name) {
  return first(`SELECT name FROM sqlite_master WHERE type='table' AND name='${name}'`) !== null;
}

function axeSource() {
  const candidates = [];
  if (process.env.AXE_CORE) candidates.push(process.env.AXE_CORE);
  try {
    candidates.push(require.resolve('axe-core/axe.min.js'));
  } catch (e) {
    // not installed next to the script
  }
  for (const c of candidates) if (c && fs.existsSync(c)) return fs.readFileSync(c, 'utf8');
  throw new Error('axe-core not found: set AXE_CORE=<path to axe.min.js>');
}

// ---------------------------------------------------------------------------
// Scope.

// Machine routes: not HTML pages.
const MACHINE = [
  [/^jsonapi\./, 'JSON:API'],
  [/^rest\./, 'REST'],
  [/autocomplete/, 'autocomplete (JSON)'],
  [/^system\.(css|js)_asset$/, 'asset aggregate'],
  [/^image\.style_(public|private)$/, 'image derivative (writes files)'],
  [/^system\.(files|temporary|private_file_download)$/, 'file download'],
  [/^system\.timezone$/, 'JSON'],
  [/^system\.entity_autocomplete$/, 'JSON'],
  [/^contextual\.render$/, 'AJAX endpoint (POST)'],
  [/^editor\.filter_xss$/, 'AJAX endpoint'],
  [/^views\.ajax$/, 'AJAX endpoint'],
  [/^history\./, 'AJAX endpoint'],
  [/^comment\.new_comments_node_links$/, 'AJAX endpoint'],
  [/^media\.oembed_iframe$/, 'iframe with a signed URL'],
  [/^config\.export_download$/, 'archive download'],
  [/^ckeditor5\.(upload_image|media_entity_metadata)$/, 'editor endpoint'],
  [/^ckeditor5\./, 'editor endpoint'],
  [/^big_pipe\./, 'sets the no-JS cookie'],
  [/^system\.403$|^system\.404$|^system\.401$|^system\.4xx$/, 'error page route (seen through 403/404 pages)'],
  [/^<none>$|^<nolink>$|^<button>$|^<current>$|^<front>$/, 'special route'],
  [/^system\.db_update$/, 'update.php (own page set)'],
  [/^file\.ajax_progress$/, 'upload progress (JSON)'],
  [/^system\.csrftoken$/, 'CSRF token (text)'],
  [/^menu_ui\.parent_options_js$/, 'JSON'],
  [/^media_library\.ui$/, 'AJAX dialog (needs a widget state)'],
  [/^announcements_feed\.json/, 'feed'],
  [/^rss_page$|\.feed_\d+$|^view\..*\.feed/, 'feed'],
];
// Side-effect routes reached by GET.
const SIDE_EFFECT = [
  [/^user\.logout$/, 'logs out'],
  [/^system\.cron$/, 'runs cron (key)'],
  [/^system\.run_cron$/, 'runs cron'],
  [/^update\.(manual_status|fetch)/, 'fetches release data'],
  [/^system\.admin_compact_page$/, 'sets a cookie'],
  [/^user\.reset/, 'one-time login'],
  [/^user\.cancel_confirm$/, 'cancels an account (hash)'],
  [/^shortcut\.link_add_inline$/, 'adds a shortcut'],
  [/^system\.theme_set_default$|^system\.theme_(un)?install$/, 'changes the themes'],
  [/^comment\.approve$/, 'approves a comment'],
];

function machineReason(r) {
  for (const [re, why] of MACHINE) if (re.test(r.name)) return why;
  const fmt = r.requirements._format;
  if (fmt && !/\bhtml\b/.test(fmt)) return `format ${fmt}`;
  if (r.requirements._content_type_format) return 'API (content type format)';
  if (/\.(xml|json|txt)$/.test(r.path) || /^\/rss\.xml$/.test(r.path)) return 'feed / file';
  if (r.module === 'jsonapi' || r.module === 'rest' || r.module === 'serialization') return 'API';
  return null;
}
function sideEffectReason(r) {
  for (const [re, why] of SIDE_EFFECT) if (re.test(r.name)) return why;
  if (r.requirements._csrf_token) return 'CSRF token link (changes something)';
  if (r.requirements._access === 'FALSE') return '_access FALSE';
  return null;
}

// ---------------------------------------------------------------------------
// Parameter values from the site.

const CONFIG_PREFIX = {
  node_type: 'node.type.', taxonomy_vocabulary: 'taxonomy.vocabulary.', user_role: 'user.role.',
  block: 'block.block.', menu: 'system.menu.', filter_format: 'filter.format.', editor: 'editor.editor.',
  image_style: 'image.style.', view: 'views.view.', date_format: 'core.date_format.',
  entity_form_mode: 'core.entity_form_mode.', entity_view_mode: 'core.entity_view_mode.',
  field_config: 'field.field.', field_storage_config: 'field.storage.', block_content_type: 'block_content.type.',
  comment_type: 'comment.type.', contact_form: 'contact.form.', media_type: 'media.type.',
  responsive_image_style: 'responsive_image.styles.', shortcut_set: 'shortcut.set.', search_page: 'search.page.',
  workflow: 'workflows.workflow.', action: 'system.action.', configurable_language: 'language.entity.',
  language_content_settings: 'language.content_settings.', entity_form_display: 'core.entity_form_display.',
  entity_view_display: 'core.entity_view_display.', base_field_override: 'core.base_field_override.',
  tour: 'tour.tour.', workspace: null,
};
// Preferred config IDs (the first one that exists).
const PREFERRED = {
  node_type: ['article', 'recipe'], taxonomy_vocabulary: ['tags'], user_role: ['content_editor', 'editor', 'authenticated'],
  menu: ['main'], filter_format: ['basic_html'], editor: ['basic_html'], image_style: ['large', 'thumbnail'],
  view: ['content'], date_format: ['medium'], entity_form_mode: ['user.register'], entity_view_mode: ['node.teaser'],
  field_config: ['node.article.body', 'node.page.body'], block_content_type: ['basic'], comment_type: ['comment'],
  contact_form: ['feedback'], media_type: ['image'], responsive_image_style: ['wide', '3_2_image'],
  shortcut_set: ['default'], search_page: ['node_search'], workflow: ['editorial'],
  configurable_language: ['en'], block: [],
};
const CONTENT = {
  node: ['node', 'nid'], node_revision: ['node_revision', 'vid'], taxonomy_term: ['taxonomy_term_data', 'tid'],
  taxonomy_term_revision: ['taxonomy_term_revision', 'revision_id'], user: ['users', 'uid', 'uid = 1'],
  comment: ['comment', 'cid'], file: ['file_managed', 'fid'], media: ['media', 'mid'], media_revision: ['media_revision', 'vid'],
  block_content: ['block_content', 'id'], block_content_revision: ['block_content_revision', 'revision_id'],
  menu_link_content: ['menu_link_content', 'id'], path_alias: ['path_alias', 'id'], shortcut: ['shortcut', 'id'],
  contact_message: ['contact_message', 'id'],
};

function makeFiller(themes) {
  const cache = new Map();
  const configIds = (prefix) => {
    if (!cache.has(prefix)) cache.set(prefix, sql(`SELECT name FROM config WHERE collection = '' AND name LIKE '${prefix}%' ORDER BY name`).map((r) => r[0].slice(prefix.length)));
    return cache.get(prefix);
  };
  const configId = (type) => {
    const prefix = CONFIG_PREFIX[type];
    if (!prefix) return null;
    const ids = configIds(prefix);
    for (const p of PREFERRED[type] || []) if (ids.includes(p)) return p;
    return ids.length ? ids[0] : null;
  };
  const contentId = (type) => {
    const c = CONTENT[type];
    if (!c || !tableExists(c[0])) return null;
    return first(`SELECT ${c[1]} FROM ${c[0]} ${c[2] ? `WHERE ${c[2]}` : ''} ORDER BY ${c[1]} LIMIT 1`);
  };
  const byType = (type) => {
    if (!type) return null;
    let m = type.match(/^entity:(.+)$/);
    if (m) return contentId(m[1]) ?? configId(m[1]);
    m = type.match(/^entity_revision:(.+)$/);
    if (m) return contentId(`${m[1]}_revision`);
    return null;
  };
  // A view display, a field and its bundle, a theme: values that must fit
  // together inside one route.
  return (route) => {
    const values = {};
    const vars = route.variables || [];
    const params = route.parameters || {};
    const d = route.defaults || {};
    for (const v of vars) {
      const type = params[v] || null;
      let val = null;
      if (v === 'field_config' || type === 'entity:field_config') {
        const bundleVar = vars.find((x) => x !== v && /_type$|vocabulary|bundle/.test(x));
        // `entity.field_config.<type>_field_edit_form` and config_translation's
        // `entity.field_config.config_translation_overview.<type>`.
        const entityType = d.entity_type_id || (route.name.match(/^entity\.field_config\.(\w+?)_field_/) || [])[1]
          || (route.name.match(/^entity\.field_config\.config_translation_overview\.(\w+)$/) || [])[1] || 'node';
        const ids = configIds('field.field.').filter((id) => id.startsWith(`${entityType}.`));
        val = ids.find((id) => /\.body$|\.field_tags$|\.comment$/.test(id)) || ids[0] || null;
        if (val && bundleVar) values[bundleVar] = val.split('.')[1];
      } else if (values[v] !== undefined) {
        continue;
      } else if (type) {
        val = byType(type);
      }
      if (val === null) {
        switch (v) {
          case 'node': case 'node_revision': case 'taxonomy_term': case 'user': case 'comment': case 'file':
          case 'media': case 'block_content': case 'menu_link_content': case 'path_alias': case 'shortcut':
            val = contentId(v); break;
          case 'node_type': case 'taxonomy_vocabulary': case 'user_role': case 'menu': case 'filter_format':
          case 'editor': case 'image_style': case 'view': case 'date_format': case 'entity_form_mode':
          case 'entity_view_mode': case 'block_content_type': case 'comment_type': case 'media_type':
          case 'responsive_image_style': case 'workflow': case 'configurable_language': case 'shortcut_set':
          case 'contact_form': case 'search_page': case 'block': case 'action':
            val = configId(v); break;
          case 'js': val = 'nojs'; break;
          case 'theme': val = d.theme || themes.default; break;
          case 'display_id': val = values.view === 'content' || !values.view ? 'page_1' : 'default'; break;
          case 'entity_type_id': val = d.entity_type_id || 'node'; break;
          case 'form_mode_name': case 'view_mode_name': val = 'default'; break;
          case 'event_id': val = first('SELECT wid FROM watchdog ORDER BY wid LIMIT 1'); break;
          case 'name': val = /help/.test(route.name) ? 'node' : null; break;
          case 'id': val = /help\.help_topic/.test(route.name) ? 'core.content_structure' : null; break;
          case 'plugin_id': val = /block/.test(route.name) ? 'system_powered_by_block' : null; break;
          case 'menu_link_plugin': val = first("SELECT id FROM menu_tree WHERE menu_name = 'main' AND provider <> 'menu_link_content' ORDER BY id LIMIT 1") || first("SELECT id FROM menu_tree WHERE menu_name = 'account' ORDER BY id LIMIT 1"); break;
          // views_ui: a handler type, or the section of the display form.
          case 'type':
            if (route.name === 'views_ui.form_display') val = 'title';
            else val = /views_ui/.test(route.name) ? 'field' : null;
            break;
          case 'image_effect': {
            // The add form takes an effect plugin ID, the others a UUID.
            if (route.name === 'image.effect_add_form') {
              val = 'image_scale';
              break;
            }
            const style = values.image_style || configId('image_style');
            try {
              const conf = JSON.parse(rupal('config:get', `image.style.${style}`));
              val = Object.keys(conf.effects || {})[0] || null;
            } catch (e) {
              val = null;
            }
            break;
          }
          case 'entity_type': val = 'node'; break;
          case 'bundle': val = configId('node_type'); break;
          case 'section_storage_type': val = null; break;
          case 'modules': val = 'node'; break;
          case 'arg_0':
            if (/^\/taxonomy\/term/.test(route.path)) val = contentId('taxonomy_term');
            else if (/files/.test(route.path)) val = contentId('file');
            else if (/^\/user/.test(route.path)) val = '1';
            else if (/^\/node/.test(route.path)) val = contentId('node');
            break;
          case 'entity': val = contentId(values.entity_type || 'node'); break;
          case 'field_name': val = /^comment\./.test(route.name) ? 'comment' : null; break;
          case 'selected_field_type': val = 'plain_text'; break;
          case 'display_as_group': val = 'true'; break;
          case 'source_name': val = 'system.site'; break;
          default: val = null;
        }
      }
      if (val === null && d[v] !== undefined && d[v] !== null && d[v] !== '') val = String(d[v]);
      if (val === null && Object.prototype.hasOwnProperty.call(d, v)) val = '';
      values[v] = val;
    }
    // views_ui handler routes: the `title` field of the `content` view.
    if (vars.includes('type') && vars.includes('id') && /views_ui/.test(route.name)) values.id = 'title';
    return values;
  };
}

function buildUrl(route, values) {
  let p = route.path;
  for (const [k, v] of Object.entries(values)) p = p.replace(`{${k}}`, encodeURIComponent(v));
  p = p.replace(/\/+$/, '') || '/';
  return p;
}

function scope(routes, fill) {
  const pages = [];
  const excluded = [];
  for (const r of routes) {
    if (r.methods.length && !r.methods.includes('GET')) {
      excluded.push({ name: r.name, path: r.path, kind: 'not GET', reason: r.methods.join('|') });
      continue;
    }
    const machine = machineReason(r);
    if (machine) { excluded.push({ name: r.name, path: r.path, kind: 'machine', reason: machine }); continue; }
    const side = sideEffectReason(r);
    if (side) { excluded.push({ name: r.name, path: r.path, kind: 'side effect', reason: side }); continue; }
    const values = fill(r);
    const missing = Object.entries(values).filter(([, v]) => v === null).map(([k]) => k);
    if (missing.length) {
      excluded.push({ name: r.name, path: r.path, kind: 'parameter', reason: `cannot fill ${missing.map((m) => `{${m}}${r.parameters[m] ? ` (${r.parameters[m]})` : ''}`).join(', ')}` });
      continue;
    }
    pages.push({ name: r.name, module: r.module, path: r.path, url: buildUrl(r, values), admin: r.admin });
  }
  return { pages, excluded };
}

// ---------------------------------------------------------------------------
// The crawl.

async function main() {
  fs.mkdirSync(out, { recursive: true });
  const themes = {
    default: 'rupal_front',
  };
  try {
    const t = JSON.parse(rupal('config:get', 'system.theme'));
    themes.default = t.default;
    themes.admin = t.admin;
  } catch (e) {
    // keep the default
  }

  const AXE = listOnly ? '' : axeSource();
  const browser = listOnly ? null : await chromium.launch({ args: ['--no-proxy-server'] });
  const results = [];
  const anonymous = [];
  let scoped;
  try {
    if (!listOnly) await ensureContent(browser);
    const routes = JSON.parse(rupal('core:route', '--format', 'json'));
    scoped = scope(routes, makeFiller(themes));
    if (only) scoped.pages = scoped.pages.filter((p) => p.url.includes(only) || p.name.includes(only));
    console.log(`routes ${routes.length}; pages in scope ${scoped.pages.length}; excluded ${scoped.excluded.length}`);
    if (listOnly) {
      for (const p of scoped.pages) console.log(`${p.name} ${p.url}`);
      for (const e of scoped.excluded) console.log(`EXCLUDED ${e.kind}: ${e.name} ${e.path} (${e.reason})`);
      return;
    }
    // Anonymous first: the admin session cookie stays out of this context.
    {
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
      const page = await ctx.newPage();
      const checker = makeChecker(page, AXE);
      let seen403 = false;
      let seen404 = false;
      for (const p of scoped.pages) {
        const resp = await ctx.request.get(base + p.url, { maxRedirects: 0, failOnStatusCode: false });
        const status = resp.status();
        const entry = { name: p.name, url: p.url, status, notImplemented: resp.headers()['x-rupal-not-implemented'] || '' };
        const full = status === 200 || (status === 403 && !seen403) || (status === 404 && !seen404);
        if (status === 403) seen403 = true;
        if (status === 404) seen404 = true;
        if (full && /text\/html/.test(resp.headers()['content-type'] || '')) Object.assign(entry, await checker(p.url));
        entry.result = classify(entry);
        anonymous.push(entry);
        if (entry.result !== 'pass' || full) console.log(`anon ${status} ${p.url} ${entry.result}${detail(entry)}`);
      }
      await ctx.close();
    }
    // Admin.
    {
      const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
      const page = await ctx.newPage();
      await login(page);
      const checker = makeChecker(page, AXE);
      const done = new Map();
      try {
        for (const p of scoped.pages) {
          // Two routes with the same URL (a view display over an entity
          // list): the page is crawled once.
          if (done.has(p.url)) {
            results.push({ ...done.get(p.url), name: p.name, module: p.module, sameAs: done.get(p.url).name });
            continue;
          }
          const resp = await ctx.request.get(base + p.url, { maxRedirects: 0, failOnStatusCode: false });
          const status = resp.status();
          const type = resp.headers()['content-type'] || '';
          const entry = { name: p.name, module: p.module, url: p.url, status, notImplemented: resp.headers()['x-rupal-not-implemented'] || '' };
          if (status >= 300 && status < 400) entry.location = resp.headers().location || '';
          if (/text\/html/.test(type) && status !== 501 && !(status >= 300 && status < 400)) Object.assign(entry, await checker(p.url));
          else if (status === 200) entry.contentType = type;
          entry.result = classify(entry, true);
          results.push(entry);
          done.set(p.url, entry);
          console.log(`admin ${status} ${p.url} ${entry.result}${detail(entry)}`);
        }
      } finally {
        await logout(page);
      }
      await ctx.close();
    }
  } finally {
    if (browser) await browser.close();
  }
  if (listOnly) return;
  const report = { profile, base, generated: new Date().toISOString(), pages: results, anonymous, excluded: scoped.excluded };
  fs.writeFileSync(path.join(out, `routes-${profile}.json`), JSON.stringify(report, null, 1) + '\n');
  fs.writeFileSync(path.join(out, `routes-${profile}.md`), markdown(report));
  const c = counts(results);
  const ca = counts(anonymous);
  console.log(`${profile}: admin ${results.length} pages: ${Object.entries(c).map(([k, v]) => `${k} ${v}`).join(', ')}`);
  console.log(`${profile}: anonymous ${anonymous.length} pages: ${Object.entries(ca).map(([k, v]) => `${k} ${v}`).join(', ')}`);
  if ((c.fail || 0) + (ca.fail || 0) + (c['501'] || 0) > 0) process.exitCode = 1;
}

function makeChecker(page, AXE) {
  const errors = [];
  const core = new Set();
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => {
    if (m.type() !== 'error') return;
    // The browser's own line for the document's 403/404 status is not a
    // script error.
    if (/^Failed to load resource/.test(m.text()) && m.location().url === page.url()) return;
    errors.push(m.text());
  });
  page.on('request', (r) => {
    try {
      const u = new URL(r.url());
      if (u.pathname.startsWith('/core/')) core.add(u.pathname);
    } catch (e) {
      // data: URLs
    }
  });
  const axe = async () => {
    await page.addScriptTag({ content: AXE });
    return page.evaluate(async () => {
      // eslint-disable-next-line no-undef
      const r = await axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length, targets: v.nodes.slice(0, 3).map((n) => n.target.join(' ')) }));
    });
  };
  const inspect = () => page.evaluate(() => {
    const missing = [];
    const failed = [];
    const walker = document.createTreeWalker(document, NodeFilter.SHOW_COMMENT);
    while (walker.nextNode()) {
      const m = walker.currentNode.nodeValue.match(/rupal: no template for (\S+)/);
      if (m) missing.push(m[1]);
      // A BigPipe placeholder whose render failed (rupal_page::big_pipe::failed_marker).
      const f = walker.currentNode.nodeValue.match(/rupal: placeholder failed: (.*)/);
      if (f) failed.push(f[1].trim());
    }
    return {
      missing: [...new Set(missing)],
      failed,
      left: document.querySelectorAll('[data-big-pipe-placeholder-id], template[data-r-bigpipe]').length,
      overflow: document.documentElement.scrollWidth - window.innerWidth,
      title: ((document.querySelector('h1') || {}).textContent || '').trim().slice(0, 80),
    };
  });
  return async (url) => {
    errors.length = 0;
    core.clear();
    try {
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto(base + url, { waitUntil: 'networkidle', timeout: 30000 });
    } catch (e) {
      return { error: e.message.split('\n')[0] };
    }
    const info = await inspect();
    const axeDesktop = await axe();
    let axePhone = [];
    let phoneOverflow = 0;
    if (phone) {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.waitForTimeout(150);
      axePhone = await axe();
      phoneOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      await page.setViewportSize({ width: 1280, height: 800 });
    }
    return {
      title: info.title, missing: info.missing, failed: info.failed, left: info.left, overflow: info.overflow, phoneOverflow,
      axe: axeDesktop, axePhone, jsErrors: [...errors], core: [...core],
    };
  };
}

async function login(page) {
  await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
  await page.fill('input[name="name"]', arg('user', 'admin'));
  await page.fill('input[name="pass"]', arg('pass', 'admin'));
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('input[type="submit"]#edit-submit')]);
  if (!/\/user\/\d+/.test(page.url())) throw new Error(`login failed: ${page.url()}`);
}
async function logout(page) {
  try {
    await page.goto(`${base}/user/logout/confirm`, { waitUntil: 'networkidle' });
    const confirm = page.locator('#edit-submit');
    if (await confirm.count()) await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), confirm.click()]);
  } catch (e) {
    // the server may be gone
  }
}

// Content the parameter fills need, made through the forms when missing:
// an article (with a tag when the field exists), a comment on it, a content
// block, a menu link. Each step is skipped when its form is not there.
async function ensureContent(browser) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await ctx.newPage();
  await login(page);
  const submit = async () => Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
  try {
    if (first('SELECT COUNT(*) FROM node') === '0' && (await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' })).status() === 200) {
      await page.fill('input[name="title[0][value]"]', 'Route crawl article');
      const tags = page.locator('input[name="field_tags[target_id]"]');
      if (await tags.count()) await tags.fill('Route crawl tag');
      // Rupal's `standard` article has a required "Category" list.
      const category = page.locator('select[name="field_category"]');
      if (await category.count()) await category.selectOption({ index: 1 });
      await submit();
      if (/\/node\/add\//.test(page.url())) console.log('content setup: the article was not saved');
    }
    if (tableExists('taxonomy_term_data') && first('SELECT COUNT(*) FROM taxonomy_term_data') === '0') {
      const vocab = first("SELECT substr(name, 21) FROM config WHERE name LIKE 'taxonomy.vocabulary.%' LIMIT 1");
      if (vocab && (await page.goto(`${base}/admin/structure/taxonomy/manage/${vocab}/add`, { waitUntil: 'networkidle' })).status() === 200) {
        await page.fill('input[name="name[0][value]"]', 'Route crawl term');
        await submit();
      }
    }
    const nid = first('SELECT nid FROM node ORDER BY nid LIMIT 1');
    if (nid && tableExists('comment') && first('SELECT COUNT(*) FROM comment') === '0') {
      await page.goto(`${base}/node/${nid}`, { waitUntil: 'networkidle' });
      const body = page.locator('textarea[name="comment_body[0][value]"]');
      if (await body.count()) {
        await page.evaluate(() => {
          const t = document.querySelector('textarea[name="comment_body[0][value]"]');
          t.value = 'Route crawl comment';
          t.dispatchEvent(new Event('input', { bubbles: true }));
        });
        const subj = page.locator('input[name="subject[0][value]"]');
        if (await subj.count()) await subj.fill('Route crawl comment');
        await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.locator('form.comment-form #edit-submit, form[id^="comment-form"] input[type=submit][value="Save"]').first().click()]);
      }
    }
    if (tableExists('block_content') && first('SELECT COUNT(*) FROM block_content') === '0') {
      const type = first("SELECT substr(name, 20) FROM config WHERE name LIKE 'block_content.type.%' LIMIT 1");
      if (type && (await page.goto(`${base}/block/add/${type}`, { waitUntil: 'networkidle' })).status() === 200) {
        await page.fill('input[name="info[0][value]"]', 'Route crawl block');
        await submit();
      }
    }
    if (tableExists('menu_link_content') && first('SELECT COUNT(*) FROM menu_link_content') === '0'
      && (await page.goto(`${base}/admin/structure/menu/manage/main/add`, { waitUntil: 'networkidle' })).status() === 200) {
      await page.fill('input[name="title[0][value]"]', 'Route crawl link');
      await page.fill('input[name="link[0][uri]"]', '/user');
      await submit();
    }
  } catch (e) {
    console.log(`content setup: ${e.message.split('\n')[0]}`);
  } finally {
    await logout(page);
    await ctx.close();
  }
}

function classify(e, admin) {
  if (e.status === 501 || e.notImplemented) return '501';
  if (e.error) return 'fail';
  if (e.status >= 500 || e.status === 0) return 'fail';
  if ((e.missing && e.missing.length) || (e.axe && e.axe.length) || (e.axePhone && e.axePhone.length)
    || (e.jsErrors && e.jsErrors.length) || (e.core && e.core.length) || e.left || (e.failed && e.failed.length)
    || e.overflow > 0 || e.phoneOverflow > 0) return 'fail';
  if (e.status === 200 && e.contentType) return 'not html';
  // As admin a page in scope answers 200 or redirects; a 4xx is recorded
  // apart (a parameter value that does not fit, or PHP's own 4xx).
  if (admin && e.status >= 400) return `status ${e.status}`;
  return 'pass';
}
function detail(e) {
  const parts = [];
  if (e.notImplemented) parts.push(`501 ${e.notImplemented}`);
  if (e.location) parts.push(`-> ${e.location.replace(base, '')}`);
  if (e.missing && e.missing.length) parts.push(`missing=${e.missing.join(',')}`);
  if (e.axe && e.axe.length) parts.push(`axe=${e.axe.map((v) => `${v.id}:${v.nodes}`).join(',')}`);
  if (e.axePhone && e.axePhone.length) parts.push(`axe390=${e.axePhone.map((v) => `${v.id}:${v.nodes}`).join(',')}`);
  if (e.jsErrors && e.jsErrors.length) parts.push(`js=${e.jsErrors.length} ${e.jsErrors[0].slice(0, 120)}`);
  if (e.core && e.core.length) parts.push(`core=${e.core.length}`);
  if (e.left) parts.push(`left=${e.left}`);
  if (e.failed && e.failed.length) parts.push(`placeholder-failed=${e.failed.length} ${e.failed[0].slice(0, 160)}`);
  if (e.overflow > 0) parts.push(`overflow=${e.overflow}`);
  if (e.phoneOverflow > 0) parts.push(`overflow390=${e.phoneOverflow}`);
  if (e.error) parts.push(`error=${e.error}`);
  if (e.contentType) parts.push(e.contentType);
  return parts.length ? ` ${parts.join(' ')}` : '';
}
function counts(list) {
  const c = {};
  for (const r of list) c[r.result] = (c[r.result] || 0) + 1;
  return c;
}
function markdown(report) {
  const lines = [];
  const c = counts(report.pages);
  const ca = counts(report.anonymous);
  const byKind = {};
  for (const e of report.excluded) byKind[e.kind] = (byKind[e.kind] || 0) + 1;
  lines.push(`# Route crawl: ${report.profile}`);
  lines.push('');
  lines.push(`${report.generated}, ${report.base}. Pages in scope ${report.pages.length}: admin ${Object.entries(c).map(([k, v]) => `${k} ${v}`).join(', ')}; anonymous ${Object.entries(ca).map(([k, v]) => `${k} ${v}`).join(', ')}. Excluded ${report.excluded.length}: ${Object.entries(byKind).map(([k, v]) => `${k} ${v}`).join(', ')}.`);
  lines.push('');
  lines.push('| # | Route | URL | Admin | Result | Anonymous | Details |');
  lines.push('|---|---|---|---|---|---|---|');
  report.pages.forEach((p, i) => {
    const a = report.anonymous.find((x) => x.name === p.name) || {};
    lines.push(`| ${i + 1} | \`${p.name}\` | \`${p.url}\` | ${p.status} | ${p.result} | ${a.status || '-'} ${a.result && a.result !== 'pass' ? a.result : ''} | ${(detail(p) + (a.result && a.result !== 'pass' ? ` anon:${detail(a)}` : '')).trim().replace(/\|/g, '\\|')} |`);
  });
  lines.push('');
  lines.push('## Excluded routes');
  lines.push('');
  lines.push('| Route | Path | Kind | Reason |');
  lines.push('|---|---|---|---|');
  for (const e of report.excluded) lines.push(`| \`${e.name}\` | \`${e.path}\` | ${e.kind} | ${e.reason.replace(/\|/g, '\\|')} |`);
  lines.push('');
  return lines.join('\n');
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
