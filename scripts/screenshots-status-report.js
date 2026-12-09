// Screenshots of the Reports overview and the Status report, PHP Drupal and Rupal side by side
// (docs/screenshots/status-report/).
//
// Usage (from the repository root):
//   node scripts/screenshots-status-report.js --php <url> --rupal <url> [--host <name>] [--out <dir>]
// --php/--rupal/--host work as in scripts/screenshots-views-add-field.js: with --host, the
// browser resolves <name> to the host of each URL, so PHP finds sites/<name> (a scratch site). It logs in as admin (--user/--pass, default admin/admin), takes full-page
// screenshots and logs out through /user/logout/confirm in `finally`. It changes no
// config. Afterwards delete Rupal's cache rows if the database is kept.
//
// Writes NN-<page>-php.png / NN-<page>-rupal.png (256 colors with python3 + Pillow, unless
// --quantize no) and pages.json: the HTTP status and X-Rupal-Not-Implemented of each page, and
// the requirement rows the status report shows (severity, title, value), because PHP's rows
// depend on the environment (APCu, PHP version, cron).
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');

const opt = {
  php: null,
  rupal: null,
  host: null,
  only: null,
  out: path.join(__dirname, '..', 'docs', 'screenshots', 'status-report'),
  user: 'admin',
  pass: 'admin',
  quantize: 'yes',
};
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i += 2) {
  const k = argv[i].replace(/^--/, '');
  if (!(k in opt)) throw new Error('unknown option ' + argv[i]);
  opt[k] = argv[i + 1];
}
if (!opt.php && opt.only !== 'rupal') throw new Error('--php <url> is required');
if (!opt.rupal && opt.only !== 'php') throw new Error('--rupal <url> is required');
fs.mkdirSync(opt.out, { recursive: true });

const pages = [
  ['01-reports', '/admin/reports'],
  ['02-status', '/admin/reports/status'],
];

function base(url) {
  if (!opt.host) return url.replace(/\/$/, '');
  const u = new URL(url);
  u.hostname = opt.host;
  return u.toString().replace(/\/$/, '');
}

function quantize() {
  const files = fs
    .readdirSync(opt.out)
    .filter((f) => /^\d\d-.*-(php|rupal)\.png$/.test(f))
    .map((f) => path.join(opt.out, f));
  const code =
    'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n' +
    '    im = Image.open(f)\n' +
    "    if im.mode != 'P':\n" +
    "        im.convert('RGB').quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(f, optimize=True)\n";
  const r = spawnSync('python3', ['-I', '-c', code, ...files], { stdio: 'inherit' });
  if (r.status !== 0) console.log('quantize skipped (python3 with Pillow needed)');
}

(async () => {
  const launch = { args: ['--no-proxy-server'] };
  if (opt.host) launch.args.push(`--host-resolver-rules=MAP ${opt.host} 127.0.0.1`);
  const browser = await chromium.launch(launch);
  const resultFile = path.join(opt.out, 'pages.json');
  let results = {};
  try {
    results = JSON.parse(fs.readFileSync(resultFile, 'utf8'));
  } catch (e) {
    results = {};
  }
  const sides = [];
  if (opt.only !== 'rupal') sides.push(['php', base(opt.php)]);
  if (opt.only !== 'php') sides.push(['rupal', base(opt.rupal)]);
  for (const [side, url] of sides) {
    const context = await browser.newContext({
      viewport: { width: 1280, height: 900 },
      deviceScaleFactor: 2,
    });
    const page = await context.newPage();
    await page.goto(url + '/user/login');
    await page.fill('#edit-name', opt.user);
    await page.fill('#edit-pass', opt.pass);
    await Promise.all([page.waitForNavigation(), page.click('#edit-submit')]);
    try {
      for (const [key, p] of pages) {
        let status = 'error';
        try {
          const r = await page.goto(url + p, { waitUntil: 'networkidle', timeout: 30000 });
          const h = r && r.headers()['x-rupal-not-implemented'];
          status = (r ? String(r.status()) : 'none') + (h ? ` (X-Rupal-Not-Implemented: ${h})` : '');
        } catch (e) {
          status = 'error: ' + e.message.split('\n')[0];
        }
        try {
          await page.addStyleTag({
            content: '*, *::before, *::after { transition: none !important; animation: none !important; }',
          });
        } catch (e) {
          // No document.
        }
        await page.waitForTimeout(400);
        await page.screenshot({ path: path.join(opt.out, `${key}-${side}.png`), fullPage: true });
        // Requirement rows of the status report (default_admin's status-report-grouped.html.twig:
        // one <details> per severity group, the group type is the <summary> id).
        const requirements = await page.$$eval('.system-status-report details', (groups) =>
          groups.flatMap((g) => {
            const severity = (g.querySelector('summary') || { id: '' }).id;
            return [...g.querySelectorAll('.system-status-report__row')].map((row) => {
              const t = row.querySelector('.system-status-report__status-title').cloneNode(true);
              t.querySelectorAll('.visually-hidden').forEach((e) => e.remove());
              const v = row.querySelector('.system-status-report__entry__value').cloneNode(true);
              v.querySelectorAll('.description').forEach((e) => e.remove());
              const clean = (e) => e.textContent.replace(/\s+/g, ' ').trim();
              return { severity, title: clean(t), value: clean(v).slice(0, 160) };
            });
          }),
        );
        const counters = await page.$$eval('.system-status-counter', (els) =>
          els.map((e) => e.textContent.replace(/\s+/g, ' ').trim()),
        );
        results[key] = results[key] || { url: p };
        results[key][side] = { status, counters, requirements };
        console.log(`${side} ${key} ${p}: ${status}, ${requirements.length} requirement rows`);
      }
    } finally {
      await page.goto(url + '/user/logout/confirm');
      const out = await page.$('#edit-submit');
      if (out) await Promise.all([page.waitForNavigation(), out.click()]);
      await context.close();
    }
  }
  await browser.close();
  fs.writeFileSync(resultFile, JSON.stringify(results, null, 2) + '\n');
  if (opt.quantize !== 'no') quantize();
})();
