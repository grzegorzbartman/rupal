// A short walkthrough video of the status report on Rupal's admin theme:
// log in, open Reports, open the Status
// report, look at the cards and rows, collapse and expand the row groups,
// press "Run cron" and see "Last cron run" change.
//
//   scripts/rupal-ui/site.sh /tmp/rupal-ui target/debug/rupal
//   scripts/rupal-ui/site.sh /tmp/rupal-ui --serve 8097 target/debug/rupal
//   node scripts/rupal-ui/record-status.js [--url http://127.0.0.1:8097]
//        [--out docs/screenshots/rupal/video/status-report.webm]
//
// Playwright records the page (recordVideo, VP8 WebM, 1280x720). Scratch
// sites only: "Run cron" runs cron on the site.
'use strict';
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

function arg(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : fallback;
}
const base = arg('url', 'http://127.0.0.1:8097');
const out = path.resolve(arg('out', path.join(__dirname, '..', '..', 'docs', 'screenshots', 'rupal', 'video', 'status-report.webm')));
const size = { width: 1280, height: 720 };

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

async function scrollTo(page, selector) {
  await page.evaluate((s) => {
    const el = document.querySelector(s);
    if (el) el.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }, selector);
  await pause(900);
}

async function main() {
  const dir = fs.mkdtempSync(path.join(require('os').tmpdir(), 'rupal-video-'));
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const context = await browser.newContext({ viewport: size, recordVideo: { dir, size } });
  const page = await context.newPage();
  let video;
  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('#edit-name', 'admin', { timeout: 5000 });
    await pause(300);
    await page.type('#edit-pass', 'admin', { delay: 60 });
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    await pause(700);
    // Reports, then the "Status report" link of the reports index.
    await page.goto(`${base}/admin/reports`, { waitUntil: 'networkidle' });
    await pause(1200);
    const link = page.locator('main a[href$="/admin/reports/status"]').first();
    await link.hover();
    await pause(500);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), link.click()]);
    await pause(1800);
    // The cards, then the rows.
    await scrollTo(page, '.r-status-info');
    await pause(1200);
    await scrollTo(page, '.r-status-report');
    await pause(1000);
    // Collapse and expand the row groups.
    const summaries = page.locator('.r-status-group__summary');
    const n = await summaries.count();
    for (let i = 0; i < n; i++) {
      await summaries.nth(i).click();
      await pause(700);
    }
    for (let i = 0; i < n; i++) {
      await summaries.nth(i).click();
      await pause(600);
    }
    await page.mouse.wheel(0, 600);
    await pause(1500);
    // Run cron from the "Last Cron Run" card.
    await scrollTo(page, '.r-status-info');
    const before = await page.locator('.r-status-info__item:has(.r-status-info__icon--clock) .r-status-info__value').innerText();
    await page.locator('.r-status-info__run-cron a').hover();
    await pause(700);
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('.r-status-info__run-cron a')]);
    await pause(900);
    if (!(await page.locator('.r-message--status').count())) throw new Error('no "Cron ran successfully." message');
    await scrollTo(page, '.r-status-info');
    const after = await page.locator('.r-status-info__item:has(.r-status-info__icon--clock) .r-status-info__value').innerText();
    console.log(`Last cron run: "${before}" -> "${after}"`);
    await page.locator('.r-status-info__item:has(.r-status-info__icon--clock)').hover();
    await pause(2200);
    await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'smooth' }));
    await pause(1500);
    video = page.video();
  } finally {
    try {
      const logout = await context.newPage();
      await logout.goto(`${base}/user/logout/confirm`);
      const confirm = logout.locator('#edit-submit');
      if (await confirm.count()) await Promise.all([logout.waitForNavigation(), confirm.click()]);
      await logout.close();
    } catch (e) {
      console.error(`logout: ${e.message}`);
    }
    await context.close();
    await browser.close();
  }
  if (video) {
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.copyFileSync(await video.path(), out);
    console.log(`${out}: ${(fs.statSync(out).size / 1048576).toFixed(2)} MB`);
  }
  fs.rmSync(dir, { recursive: true, force: true });
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
