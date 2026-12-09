// The image upload of Rupal's rich text editor on a scratch site of scripts/rupal-ui/site.sh (`standard`:
// basic_html has the Insert image button, image uploads on).
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/image-upload-journey.js \
//     --url http://127.0.0.1:<port> --site <site dir> [--out docs/screenshots/rupal] [--first 47] [--no-shots]
//
// As admin: opens the article form, presses "Insert image" (the toolbar
// button), chooses a PNG (the hidden file input), checks the upload answer
// (201, the temporary `file_managed` row), types the alternative text in
// the panel, inserts the image and checks the textarea's HTML (src, alt,
// data-entity-uuid, data-entity-type="file", the natural width and height);
// saves and checks the `node__body` row, the file (now permanent) and its
// `editor` usage, and the rendered page (`editor_file_reference`,
// `filter_html_image_secure`, `filter_image_lazy_load`: the image loads,
// `loading="lazy"`). Every step: axe-core WCAG 2.x A/AA, JS errors, `/core/`
// requests. Screenshots (1280 wide, 256 colors) from number 47 on.
// Scratch sites only: it creates content and files.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { spawnSync } = require('child_process');
const { chromium } = require('playwright');

const repo = path.resolve(__dirname, '..', '..');
function arg(name, def) {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 ? process.argv[i + 1] : def;
}
const base = arg('url', 'http://127.0.0.1:8097');
const site = arg('site', null);
const out = arg('out', path.join(repo, 'docs', 'screenshots', 'rupal'));
const shots = !process.argv.includes('--no-shots');
let number = Number(arg('first', '47'));

function axeSource() {
  const candidates = [process.env.AXE_CORE];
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

// A 120 x 80 PNG: a blue sky over a green field.
function png(width, height) {
  const crcTable = [];
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crcTable[n] = c >>> 0;
  }
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    const c = Buffer.alloc(4);
    c.writeUInt32BE(crc(td));
    return Buffer.concat([len, td, c]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  const rows = [];
  for (let y = 0; y < height; y++) {
    const row = [0];
    for (let x = 0; x < width; x++) {
      if (y < height * 0.6) row.push(90, 160, 230);
      else row.push(70, 150, 60);
    }
    rows.push(Buffer.from(row));
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(Buffer.concat(rows))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function sql(query, params) {
  if (!site) return null;
  const code = 'import sqlite3, sys, json\n' +
    'c = sqlite3.connect(sys.argv[1])\n' +
    // The collation of Drupal's SQLite driver (text columns).
    "c.create_collation('NOCASE_UTF8', lambda a, b: (a.lower() > b.lower()) - (a.lower() < b.lower()))\n" +
    'print(json.dumps(c.execute(sys.argv[2], json.loads(sys.argv[3])).fetchall()))\n';
  const r = spawnSync('python3', ['-I', '-c', code, path.join(site, 'db.sqlite'), query, JSON.stringify(params || [])], { encoding: 'utf8' });
  if (r.status !== 0) throw new Error(r.stderr);
  return JSON.parse(r.stdout);
}

function quantize(files) {
  const code =
    'import sys\nfrom PIL import Image\nfor f in sys.argv[1:]:\n' +
    '    im = Image.open(f)\n' +
    "    if im.mode != 'P':\n" +
    "        im.convert('RGB').quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE).save(f, optimize=True)\n";
  const r = spawnSync('python3', ['-I', '-c', code, ...files], { stdio: 'inherit' });
  if (r.status !== 0) console.log('quantize skipped (python3 with Pillow needed)');
}

function check(ok, what) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`);
  if (!ok) throw new Error(what);
}

(async () => {
  const browser = await chromium.launch({ args: ['--no-proxy-server'] });
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  const core = new Set();
  const uploads = [];
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) core.add(u.pathname);
  });
  page.on('response', async (r) => {
    if (new URL(r.url()).pathname.startsWith('/ckeditor5/upload-image/')) {
      uploads.push({ status: r.status(), body: await r.json().catch(() => null) });
    }
  });
  const files = [];
  const steps = [];
  async function step(name, notes) {
    await page.addScriptTag({ content: AXE });
    const axe = await page.evaluate(async () => {
      // eslint-disable-next-line no-undef
      const r = await axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'] } });
      return r.violations.map((v) => `${v.id}: ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
    });
    let file = null;
    if (shots) {
      fs.mkdirSync(out, { recursive: true });
      file = `${String(number).padStart(2, '0')}-${name}.png`;
      number += 1;
      await page.screenshot({ path: path.join(out, file) });
      files.push(path.join(out, file));
    }
    const url = new URL(page.url()).pathname;
    steps.push({ file, name, url, axe: axe.length, js: errors.length, core: core.size, notes });
    console.log(`step ${name} ${url} axe=${axe.length} js=${errors.length} core=${core.size}`);
    for (const a of axe) console.log(`   axe ${a}`);
    check(axe.length === 0 && errors.length === 0 && core.size === 0, `${name}: axe 0, JS errors 0, /core/ 0`);
  }
  const body = 'textarea[name="body[0][value]"]';
  const image = png(120, 80);

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);

    // 1. The Insert image button.
    await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    await page.locator('.r-editor__area').first().waitFor();
    const button = page.locator('.r-editor [data-r-editor-command="image"]').first();
    check(await button.count() === 1, 'the toolbar has the Insert image button (drupalInsertImage, uploads on)');
    check(await button.getAttribute('aria-label') === 'Insert image', 'the button is named "Insert image"');
    await page.fill('input[name="title[0][value]"]', 'An uploaded image');
    await page.locator('.r-editor__area').first().click();
    await page.keyboard.type('A picture: ');

    // 2. Choose a file: the upload, then the alternative text panel.
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), button.click()]);
    await chooser.setFiles({ name: 'rupal-upload.png', mimeType: 'image/png', buffer: image });
    const alt = page.locator('.r-editor__image input[type="text"]');
    await alt.waitFor();
    check(uploads.length === 1 && uploads[0].status === 201, `the upload answers 201 (${JSON.stringify(uploads[0])})`);
    const answer = uploads[0].body;
    check(answer && answer.entity_type === 'file' && /\/inline-images\/rupal-upload(_\d+)?\.png$/.test(answer.url) && /^[0-9a-f-]{36}$/.test(answer.uuid),
      `the answer: url, uuid, entity_type (${JSON.stringify(answer)})`);
    const temporary = sql('SELECT status, uri, filemime FROM file_managed WHERE uuid = ?', [answer.uuid]);
    if (temporary) {
      check(temporary.length === 1 && temporary[0][0] === 0 && /^public:\/\/inline-images\//.test(temporary[0][1]),
        `a temporary file_managed row (${JSON.stringify(temporary)})`);
    }
    check(await page.evaluate(() => document.activeElement.closest('.r-editor__image') !== null), 'the alternative text field has the focus');
    await alt.fill('A blue sky over a green field');
    await step('editor-image-alt', 'After the upload: the alternative text panel (a labelled field with its help, Insert, Cancel).');

    // 3. Insert: the image in the text.
    await page.keyboard.press('Enter');
    await page.locator('.r-editor__area img').first().waitFor();
    const value = await page.$eval(body, (t) => t.value);
    console.log(`     textarea: ${value}`);
    const expected = `<p>A picture: <img src="${answer.url}" alt="A blue sky over a green field" data-entity-uuid="${answer.uuid}" data-entity-type="file" width="120" height="80"></p>`;
    check(value === expected, 'the textarea holds the image with its file UUID, the alternative text and the natural size');
    await step('editor-image-inserted', 'The uploaded image in the editor.');

    // 4. Save: the row, the file and its usage, the rendered page (a
    // required select of the scratch site's article type gets its first
    // value).
    const category = page.locator('select[name="field_category"]');
    if (await category.count()) await category.selectOption({ index: 1 });
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const nid = Number((page.url().match(/\/node\/(\d+)/) || [])[1]);
    check(nid > 0, `saved as node ${nid} (${page.url()}: ${await page.locator('[role="alert"]').allTextContents().catch(() => '')})`);
    const row = sql('SELECT body_value, body_format FROM node__body WHERE entity_id = ?', [nid]);
    if (row) {
      check(row[0][0] === expected && row[0][1] === 'basic_html', `node__body: ${JSON.stringify(row)}`);
      const file = sql('SELECT fid, status FROM file_managed WHERE uuid = ?', [answer.uuid]);
      check(file.length === 1 && file[0][1] === 1, `the file is permanent (${JSON.stringify(file)})`);
      const usage = sql('SELECT module, type, id, count FROM file_usage WHERE fid = ?', [file[0][0]]);
      check(JSON.stringify(usage) === JSON.stringify([['editor', 'node', String(nid), 1]]), `file_usage: ${JSON.stringify(usage)}`);
    }
    const img = page.locator('img[data-entity-type="file"]').first();
    await img.waitFor();
    const rendered = await img.evaluate((i) => i.outerHTML);
    console.log(`     page: ${rendered}`);
    check(rendered === `<img src="${answer.url}" alt="A blue sky over a green field" data-entity-uuid="${answer.uuid}" data-entity-type="file" width="120" height="80" loading="lazy">`,
      'the page prints the image (editor_file_reference, filter_html_image_secure, filter_image_lazy_load)');
    await img.scrollIntoViewIfNeeded();
    await page.waitForFunction(() => {
      const i = document.querySelector('img[data-entity-type="file"]');
      return i && i.complete && i.naturalWidth === 120;
    });
    check(true, 'the image loads (120 x 80)');
    await step('editor-image-saved', 'The saved article in rupal_front: the uploaded image with loading="lazy".');
  } finally {
    await browser.close();
  }
  if (shots) {
    quantize(files);
    fs.writeFileSync(path.join(out, 'results-image-upload.json'), JSON.stringify(steps, null, 2) + '\n');
  }
  console.log(`image upload journey: ${steps.length} steps, all checks passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
