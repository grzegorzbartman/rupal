// Journey coverage of the pages in scope (phase 13 exit,
// docs/guides/independence.md section 11): the pages of
// `route-crawl.js --list` (Rupal's own route table, the crawl's scope rules),
// grouped by the module that declares the route, and for each page the
// browser journey scripts on Rupal's themes whose source names its path (a
// route path with every `{parameter}` matching any one path segment, also a
// `${variable}` of a template literal). A literal path in a script is what is
// counted: a page a script reaches only by clicking a link is not.
//
//   node scripts/rupal-ui/journey-coverage.js --rupal <binary> --settings <site>/settings.toml \
//        [--profile standard] [--md <out.md>] [--pages]
//
// Prints one row per module: pages in scope, pages named by a journey, the
// journeys, the pages named by none. Reads the site with `rupal`; needs no server.
'use strict';
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const bin = arg('rupal', '');
const settings = arg('settings', '');
const profile = arg('profile', 'standard');
const md = arg('md', '');
const listPages = process.argv.includes('--pages');
if (!bin || !settings) {
  console.error('usage: journey-coverage.js --rupal <binary> --settings <settings.toml> [--profile <name>] [--md <file>]');
  process.exit(2);
}
const repo = path.resolve(__dirname, '..', '..');

// The browser journeys on Rupal's themes (not the legacy PHP comparisons).
const JOURNEYS = [
  'scripts/screenshots-rupal.js',
  'scripts/screenshots-rupal-admin.js',
  'scripts/screenshots-rupal-front.js',
  'scripts/screenshots-rupal-demo.js',
  'parity/journeys/field-ui-bundles/ui-check.js',
  'parity/journeys/field-ui-bundles/list-check.js',
  ...fs.readdirSync(path.join(repo, 'scripts', 'rupal-ui'))
    .filter((f) => /-(journey|check)\.js$/.test(f) && f !== 'route-crawl.js')
    .map((f) => `scripts/rupal-ui/${f}`),
].filter((f) => fs.existsSync(path.join(repo, f)));
// A script's path constants (`const EDIT = \`/admin/...\${ID}\``) are
// expanded where the script uses them (`\${EDIT}/delete`).
function expandConstants(src) {
  const consts = {};
  for (const m of src.matchAll(/const\s+([A-Z][A-Z0-9_]*)\s*=\s*(['`])(\/[^'`]*)\2/g)) consts[m[1]] = m[3];
  for (let round = 0; round < 3; round += 1) {
    for (const [k, v] of Object.entries(consts)) {
      src = src.split(`\${${k}}`).join(v);
      for (const [k2, v2] of Object.entries(consts)) consts[k2] = v2.split(`\${${k}}`).join(v);
    }
  }
  // A constant used alone: `j.open(LIST)`.
  for (const [k, v] of Object.entries(consts)) src = src.replace(new RegExp(`\\(${k}\\)`, 'g'), `('${v}')`);
  return src;
}
const sources = JOURNEYS.map((f) => [f, expandConstants(fs.readFileSync(path.join(repo, f), 'utf8'))]);

const listing = execFileSync('node', [path.join(__dirname, 'route-crawl.js'), '--list', '--url', 'http://127.0.0.1:1',
  '--rupal', bin, '--settings', settings, '--profile', profile], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
const inScope = new Set();
for (const line of listing.split('\n')) {
  const m = line.match(/^([^ ]+) (\/\S*)$/);
  if (m && !line.startsWith('EXCLUDED')) inScope.add(m[1]);
}
const routes = JSON.parse(execFileSync(bin, ['--settings', settings, 'core:route', '--format', 'json'], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 }));

function pattern(routePath) {
  const parts = routePath.split(/(\{[^}]+\})/).map((p) => (/^\{/.test(p) ? "(?:\\$\\{[^}]+\\}|[^/'\"`\\s?#]+)" : p.replace(/[.*+?^$()|[\]\\]/g, '\\$&')));
  // The path ends at a quote, a query, a fragment, white space or a `${`.
  return new RegExp(`${parts.join('')}(?=['"\`?#\\s]|\\$\\{|$)`, 'm');
}

const groups = new Map();
for (const r of routes) {
  if (!inScope.has(r.name)) continue;
  const re = pattern(r.path);
  const by = sources.filter(([, src]) => re.test(src)).map(([f]) => path.basename(f, '.js'));
  const g = groups.get(r.module) || { pages: [], covered: [], missing: [], scripts: new Set() };
  g.pages.push(r.path);
  if (by.length) {
    g.covered.push(r.path);
    by.forEach((b) => g.scripts.add(b));
  } else g.missing.push(r.path);
  groups.set(r.module, g);
}

const rows = [...groups.entries()].sort((a, b) => b[1].pages.length - a[1].pages.length);
const lines = [
  `| Module (${profile}) | Pages in scope | Named by a journey | Journeys | Not named |`,
  '|---|---:|---:|---|---|',
];
let total = 0;
let covered = 0;
let groupsCovered = 0;
for (const [mod, g] of rows) {
  total += g.pages.length;
  covered += g.covered.length;
  if (g.covered.length) groupsCovered += 1;
  const missing = listPages ? g.missing.map((p) => `\`${p}\``).join(', ') : (g.missing.length ? `${g.missing.length}` : '');
  lines.push(`| ${mod} | ${g.pages.length} | ${g.covered.length} | ${[...g.scripts].sort().join(', ')} | ${missing} |`);
}
lines.push(`| **total** | ${total} | ${covered} | ${groupsCovered}/${rows.length} modules with a journey | ${total - covered} |`);
const text = lines.join('\n');
console.log(text);
if (md) fs.writeFileSync(md, `${text}\n`);
