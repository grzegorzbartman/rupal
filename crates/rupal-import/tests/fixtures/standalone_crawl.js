// Smoke crawl of an imported site served by Rupal's themes without Drupal files
// (import_sites.sh standalone; run inside scripts/without-drupal.sh).
//
//   node standalone_crawl.js <base url> <paths file> <out dir>
//
// Paths file: one request per line, `<anon|admin> <path> <expected status> [axe]`
// (`#` comments). Requests of another user than `anon` log in first through
// /user/login with that name as name and password (`admin`/`admin`, `editor`/`editor`:
// passwords that PHP hashed); a login that does not end on the
// user's page fails the run.
// For each page: the status, the `<!-- rupal: no template for <hook> -->` markers,
// the requests below /core/ (Drupal's assets; must be 0), the subrequests that
// failed (status >= 400), the theme of the page (the stylesheet of rupal_front or
// rupal_admin), and with `axe` the axe-core WCAG 2.x A/AA violations (AXE_CORE=<axe.min.js>).
// Writes <out dir>/results.json; exit code 1 when a check fails.
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const [base, pathsFile, outDir] = process.argv.slice(2);
if (!outDir) {
  console.error('usage: node standalone_crawl.js <base url> <paths file> <out dir>');
  process.exit(2);
}
const lines = fs
  .readFileSync(pathsFile, 'utf8')
  .split('\n')
  .map((l) => l.replace(/#.*/, '').trim())
  .filter(Boolean)
  .map((l) => {
    const [user, p, status, ...flags] = l.split(/\s+/);
    return { user, path: p, expected: Number(status), axe: flags.includes('axe') };
  });
const axeSource = process.env.AXE_CORE ? fs.readFileSync(process.env.AXE_CORE, 'utf8') : null;

async function login(page, user) {
  await page.goto(base + '/user/login');
  await page.fill('input[name="name"]', user);
  await page.fill('input[name="pass"]', user);
  await Promise.all([page.waitForNavigation(), page.click('form [type="submit"]')]);
  // Drupal sends a logged-in user to /user/<uid>; a wrong password stays on the form.
  const at = new URL(page.url()).pathname;
  const ok = /\/user\/\d+$/.test(at);
  console.log(`${ok ? 'PASS' : 'FAIL'}  login ${user} -> ${at}`);
  return ok;
}

(async () => {
  fs.mkdirSync(outDir, { recursive: true });
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const contexts = {};
  const results = [];
  let failed = 0;
  for (const line of lines) {
    if (!contexts[line.user]) {
      contexts[line.user] = await browser.newContext();
      if (line.user !== 'anon' && !(await login(await contexts[line.user].newPage(), line.user))) {
        failed++;
      }
    }
    const page = await contexts[line.user].newPage();
    const core = [];
    const bad = [];
    page.on('request', (r) => {
      const u = new URL(r.url());
      if (u.pathname.startsWith('/core/')) core.push(u.pathname);
    });
    page.on('response', (r) => {
      if (r.request().resourceType() !== 'document' && r.status() >= 400) {
        bad.push(`${r.status()} ${new URL(r.url()).pathname}`);
      }
    });
    let status = 0;
    let html = '';
    try {
      const resp = await page.goto(base + line.path, { waitUntil: 'load', timeout: 180000 });
      status = resp ? resp.status() : 0;
      html = await page.content();
    } catch (e) {
      bad.push(String(e).slice(0, 200));
    }
    const missing = [...html.matchAll(/<!-- rupal: no template for ([^ ]+) -->/g)].map((m) => m[1]);
    // A theme file URL or a library in the include= list of an aggregate.
    const uses = (t) => html.includes(`/rupal/themes/${t}/`) || new RegExp(`/rupal/assets/[a-z]+/[^"]*include=[^"]*\\b${t}/`).test(html);
    const theme = uses('rupal_admin')
      ? 'rupal_admin'
      : uses('rupal_front')
        ? 'rupal_front'
        : uses('rupal_base')
          ? 'rupal_base'
          : '-';
    let axe = null;
    if (line.axe && axeSource && html) {
      await page.addScriptTag({ content: axeSource });
      const r = await page.evaluate(async () =>
        // eslint-disable-next-line no-undef
        axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] } }),
      );
      axe = r.violations.map((v) => `${v.id} (${v.nodes.map((n) => n.target.join(' ')).join(' | ')})`);
    }
    const ok =
      status === line.expected &&
      missing.length === 0 &&
      core.length === 0 &&
      (axe === null || axe.length === 0);
    if (!ok) failed++;
    const r = {
      user: line.user,
      path: line.path,
      status,
      expected: line.expected,
      theme,
      missing: [...new Set(missing)],
      core: core.length,
      failedSubrequests: bad,
      axe,
      ok,
    };
    results.push(r);
    console.log(
      [
        ok ? 'PASS' : 'FAIL',
        line.user.padEnd(5),
        String(status).padEnd(3),
        theme.padEnd(11),
        line.path,
        missing.length ? `missing: ${r.missing.join(',')}` : '',
        core.length ? `/core/: ${core.length}` : '',
        bad.length ? `failed: ${bad.join('; ')}` : '',
        axe === null ? '' : `axe: ${axe.length ? axe.join(', ') : 0}`,
      ]
        .filter(Boolean)
        .join('  '),
    );
    await page.close();
  }
  await browser.close();
  fs.writeFileSync(path.join(outDir, 'results.json'), JSON.stringify(results, null, 2));
  console.log(`${results.length - failed}/${results.length} pages passed`);
  process.exit(failed ? 1 : 0);
})();
