// The journey of Rupal's rich text editor on
// a scratch site of scripts/rupal-ui/site.sh (`standard`: basic_html and
// full_html have an editor, restricted_html has none).
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/editor-journey.js \
//     --url http://127.0.0.1:<port> --site <site dir> [--out docs/screenshots/rupal] [--first 39] [--no-shots]
//
// As admin: creates an article whose body is written with the editor (a
// heading, bold, a link, a bulleted list), checks the textarea value, the
// saved `node__body` row (SQLite of the site) and the rendered page (the
// output of basic_html's filters is the same HTML), opens the edit form again
// (the text round-trips without a change and without source mode), checks
// the toolbar state, keyboard access (Tab to the toolbar, arrows, Escape,
// Alt+F10), source editing, the format switch (to a format without an editor
// and back, with the confirmation dialog) and saves the text as
// restricted_html. Every step: axe-core WCAG 2.x A/AA, JS errors, `/core/`
// requests. Screenshots (1280 wide, 256 colors) from number 39 on.
// Scratch sites only: it creates content.
const fs = require('fs');
const path = require('path');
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
let number = Number(arg('first', '39'));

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

const EXPECTED = '<h2>Rupal editor</h2><p>Some <strong>bold</strong> text with a <a href="https://example.com/docs">link</a>.</p><ul><li>One</li><li>Two</li></ul>';

function bodyRow(nid) {
  if (!site) return null;
  const code = 'import sqlite3, sys, json\n' +
    'c = sqlite3.connect(sys.argv[1])\n' +
    'r = c.execute("SELECT body_value, body_format FROM node__body WHERE entity_id = ? ORDER BY langcode", (int(sys.argv[2]),)).fetchone()\n' +
    'print(json.dumps(r))\n';
  const r = spawnSync('python3', ['-I', '-c', code, path.join(site, 'db.sqlite'), String(nid)], { encoding: 'utf8' });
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
  let bundle = 0;
  page.on('request', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/core/')) core.add(u.pathname);
    if (u.pathname.endsWith('/prosemirror.min.js')) bundle += 1;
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
  const area = (n) => page.locator('.r-editor__area').nth(n || 0);
  const cmd = (c) => page.locator(`.r-editor [data-r-editor-command="${c}"]`).first();
  const body = 'textarea[name="body[0][value]"]';

  try {
    await page.goto(`${base}/user/login`, { waitUntil: 'networkidle' });
    await page.fill('input[name="name"]', 'admin');
    await page.fill('input[name="pass"]', 'admin');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);

    // 1. The empty editor.
    await page.goto(`${base}/node/add/article`, { waitUntil: 'networkidle' });
    await area().waitFor();
    check(await page.$eval(body, (t) => t.hidden), 'the textarea is hidden behind the editor');
    check(bundle === 1, 'the ProseMirror bundle loaded once');
    const labels = await page.$$eval('.r-editor__toolbar [data-r-editor-command]', (els) => els.map((e) => e.getAttribute('aria-label')));
    check(labels.every(Boolean), `every toolbar control has a name (${labels.join(', ')})`);
    check(await area().getAttribute('aria-labelledby') === 'edit-body-0-value-label', 'the editor is labelled by the field label');
    await step('editor-empty', 'Node form of rupal_admin: the body field (basic_html) with Rupal\'s editor; the toolbar comes from editor.editor.basic_html.');

    // 2. Keyboard: Tab from the title reaches the toolbar, arrows move, Escape returns.
    await page.fill('input[name="title[0][value]"]', 'Written with the editor');
    await page.focus('input[name="title[0][value]"]');
    await page.keyboard.press('Tab');
    check(await page.evaluate(() => document.activeElement.getAttribute('data-r-editor-command')) === 'bold', 'Tab from the title focuses the first toolbar button');
    await page.keyboard.press('ArrowRight');
    check(await page.evaluate(() => document.activeElement.getAttribute('data-r-editor-command')) === 'italic', 'ArrowRight moves to the next button');
    await page.keyboard.press('Tab');
    check(await page.evaluate(() => document.activeElement.classList.contains('r-editor__area')), 'Tab from the toolbar enters the text (one tab stop for the toolbar)');
    await page.keyboard.press('Alt+F10');
    check(await page.evaluate(() => document.activeElement.getAttribute('data-r-editor-command')) === 'italic', 'Alt+F10 returns to the toolbar (last focused button)');
    await page.keyboard.press('Escape');
    check(await page.evaluate(() => document.activeElement.classList.contains('r-editor__area')), 'Escape returns to the text');

    // 3. Heading, bold, link, list.
    await page.selectOption('.r-editor select[data-r-editor-command="heading"]', '2');
    await area().click();
    await page.keyboard.type('Rupal editor');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Some ');
    await cmd('bold').click();
    await page.keyboard.type('bold');
    check(await cmd('bold').getAttribute('aria-pressed') === 'true', 'Bold is pressed while typing bold text');
    await page.keyboard.press('Control+b');
    await page.keyboard.type(' text with a link');
    for (let i = 0; i < 4; i++) await page.keyboard.press('Shift+ArrowLeft');
    await cmd('link').click();
    await page.locator('.r-editor__link-input').waitFor();
    await page.fill('.r-editor__link-input', 'https://example.com/docs');
    await step('editor-link', 'The link panel (Link button or Ctrl+K): a labelled URL field, Apply, Cancel.');
    await page.keyboard.press('Enter');
    await page.keyboard.press('End');
    await page.keyboard.type('.');
    await page.keyboard.press('Enter');
    await cmd('bulletList').click();
    await page.keyboard.type('One');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Two');
    check(await cmd('bulletList').getAttribute('aria-pressed') === 'true', 'Bulleted list is pressed inside the list');
    const value = await page.$eval(body, (t) => t.value);
    console.log(`     textarea: ${value}`);
    check(value === EXPECTED, 'the textarea holds the expected HTML');
    await step('editor-filled', 'A heading, bold text, a link and a bulleted list written with the toolbar and the keyboard.');

    // 4. Save: the database row and the filtered output (a required select
    // of the scratch site's article type gets its first value).
    const category = page.locator('select[name="field_category"]');
    if (await category.count()) await category.selectOption({ index: 1 });
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const nid = Number((page.url().match(/\/node\/(\d+)/) || [])[1]);
    check(nid > 0, `saved as node ${nid} (${page.url()}: ${await page.locator('[role="alert"]').allTextContents().catch(() => '')})`);
    const row = bodyRow(nid);
    if (row) {
      check(row[0] === EXPECTED && row[1] === 'basic_html', `node__body: ${JSON.stringify(row)}`);
    }
    check((await page.content()).includes(EXPECTED), 'the page prints the body unchanged by basic_html\'s filters');
    await step('editor-saved', 'The saved article in rupal_front: basic_html\'s filters print the editor\'s HTML unchanged.');

    // A required text field with an editor (the comment body): an empty
    // submit reaches the server and gets its error; the browser does not
    // block it on the hidden textarea.
    const commentBody = 'textarea[name="comment_body[0][value]"]';
    if (await page.locator(commentBody).count()) {
      await page.waitForFunction((sel) => !!document.querySelector(sel).rupalEditor, commentBody);
      check(!(await page.$eval(commentBody, (t) => t.required)) && await page.$eval(commentBody, (t) => t.rupalEditor.content.firstChild.getAttribute('aria-required')) === 'true',
        'the required comment body: `required` moves to aria-required on the editor');
      await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('form[id^="comment-form"] #edit-submit')]);
      const messages = (await page.locator('[role="alert"], .r-message, .r-form-item--error').allTextContents()).join(' ');
      check(/required/i.test(messages), `an empty required comment reaches the server: ${messages.replace(/\s+/g, ' ').trim().slice(0, 80)}`);
    }

    // 5. Edit again: the text round-trips.
    await page.goto(`${base}/node/${nid}/edit`, { waitUntil: 'networkidle' });
    await area().waitFor();
    check(!(await page.$eval('.r-editor', (e) => e.classList.contains('r-editor--source'))), 'the saved text opens in rich text mode (nothing to lose)');
    check(await page.$eval(body, (t) => window.Rupal.editor.html(t)) === EXPECTED, 'the editor serializes the saved text to the same HTML');
    await area().locator('h2').click();
    check(await page.$eval('.r-editor select[data-r-editor-command="heading"]', (s) => s.value) === '2', 'the heading select shows "Heading 2" in the heading');
    await area().locator('li').first().click();
    check(await cmd('bulletList').getAttribute('aria-pressed') === 'true', 'Bulleted list is pressed in the list');
    await area().locator('strong').click();
    check(await cmd('bold').getAttribute('aria-pressed') === 'true', 'Bold is pressed in the bold text');
    await step('editor-edit', 'The edit form: the saved text in the editor; the cursor in bold text presses Bold.');

    // Paste: markup from elsewhere goes through the format's schema; undo
    // takes it back.
    await area().locator('li').last().click();
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.evaluate(() => {
      const dt = new DataTransfer();
      dt.setData('text/html', '<div style="color:red" class="x"><b>Pasted</b> <span onclick="alert(1)">text</span><script>window.pwned=1</script> <a href="javascript:alert(1)">bad</a> <i>it</i></div><h1>Big</h1>');
      dt.setData('text/plain', 'Pasted text bad it Big');
      document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
    });
    const pasted = await page.$eval(body, (t) => t.value);
    console.log(`     pasted: ${pasted.slice(EXPECTED.length)}`);
    check(pasted.startsWith(EXPECTED) && pasted.includes('<strong>Pasted</strong>') && pasted.includes('<em>it</em>') &&
      !/<(div|span|script|h1|b|i)\b|<a>|style=|onclick|javascript:/.test(pasted) && !(await page.evaluate(() => window.pwned)),
      'pasted HTML keeps bold and italic and loses what basic_html does not allow (div, span, style, script, h1, javascript: link)');
    for (let i = 0; i < 4 && (await page.$eval(body, (t) => window.Rupal.editor.html(t))) !== EXPECTED; i++) {
      await page.keyboard.press('Control+z');
    }
    check(await page.$eval(body, (t) => window.Rupal.editor.html(t)) === EXPECTED, 'undo (Ctrl+Z) takes the paste back');

    // `#states`: states.js disables and requires the textarea (and hides its
    // form item); the editor follows.
    await page.$eval(body, (t) => { t.disabled = true; t.setAttribute('required', 'required'); t.setAttribute('aria-required', 'true'); });
    await page.waitForFunction(() => document.querySelector('.r-editor__area').getAttribute('contenteditable') === 'false');
    check(await area().getAttribute('aria-disabled') === 'true' && await area().getAttribute('aria-required') === 'true', 'a disabled, required textarea makes the editor read-only and required');
    check(!(await page.$eval(body, (t) => t.required)), 'the hidden textarea is not `required` (the browser could not report it); aria-required carries it');
    await page.$eval(body, (t) => { t.disabled = false; t.removeAttribute('required'); t.removeAttribute('aria-required'); t.closest('.r-form-item').style.display = 'none'; });
    await page.waitForFunction(() => !document.querySelector('.r-editor__area').hasAttribute('aria-required'));
    await page.waitForFunction(() => document.querySelector('.r-editor__area').getAttribute('contenteditable') === 'true');
    check(!(await area().isVisible()), 'a hidden form item hides the editor');
    await page.$eval(body, (t) => { t.closest('.r-form-item').style.display = ''; });

    // 6. Source editing.
    await cmd('source').click();
    check(await page.$eval(body, (t) => !t.hidden && t.value) === EXPECTED, 'Source shows the HTML in the textarea');
    await step('editor-source', 'Source editing: the HTML in the textarea, the other buttons disabled.');
    await page.fill(body, EXPECTED.replace('</ul>', '</ul><p>Added in source.</p>'));
    await cmd('source').click();
    check(await page.$eval(body, (t) => t.hidden), 'back to rich text');
    check((await page.$eval(body, (t) => window.Rupal.editor.html(t))).endsWith('<p>Added in source.</p>'), 'the source change is in the editor');
    await cmd('source').click();
    await page.fill(body, EXPECTED + '<div class="x">not allowed</div>');
    await cmd('source').click();
    check(await page.$eval('.r-editor', (e) => e.classList.contains('r-editor--source')), 'markup the format does not allow keeps source mode (no silent loss)');
    check(await page.locator('.r-editor__notice').isVisible(), 'a notice says why');
    await page.fill(body, EXPECTED);
    await cmd('source').click();

    // 7. The format switch.
    const noEditor = await page.$eval('select[name="body[0][format]"]', (s) => {
      const ids = [...s.options].map((o) => o.value);
      return ids.includes('plain_text') ? 'plain_text' : 'restricted_html';
    });
    await page.selectOption('select[name="body[0][format]"]', noEditor);
    check(await page.locator('.r-editor').count() === 0, `switching to ${noEditor} removes the editor`);
    check(await page.$eval(body, (t) => !t.hidden && t.value) === EXPECTED, 'the textarea keeps the HTML');
    await step('editor-format-off', `Text format "${noEditor}" (no editor): the plain textarea with the HTML.`);
    await page.selectOption('select[name="body[0][format]"]', 'basic_html');
    await page.locator('dialog.r-editor__confirm').waitFor();
    await step('editor-format-confirm', 'Back to Basic HTML: the confirmation of Drupal\'s editor.js ("Change text format?").');
    await page.keyboard.press('Escape');
    check(await page.$eval('select[name="body[0][format]"]', (s) => s.value) === noEditor && await page.locator('.r-editor').count() === 0, 'Escape cancels: the format stays');
    await page.selectOption('select[name="body[0][format]"]', 'basic_html');
    await page.click('dialog.r-editor__confirm [data-r-choice="continue"]');
    await area().waitFor();
    check(await page.$eval(body, (t) => window.Rupal.editor.html(t)) === EXPECTED, 'Continue attaches the editor with the text');
    await page.selectOption('select[name="body[0][format]"]', noEditor);
    await page.fill(body, 'Plain <em>text</em> now.');
    await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle' }), page.click('#edit-submit')]);
    const row2 = bodyRow(nid);
    if (row2) {
      check(row2[0] === 'Plain <em>text</em> now.' && row2[1] === noEditor, `node__body after the switch: ${JSON.stringify(row2)}`);
    }
  } finally {
    await browser.close();
  }
  if (shots) {
    quantize(files);
    fs.writeFileSync(path.join(out, 'results-editor.json'), JSON.stringify(steps, null, 2) + '\n');
  }
  console.log(`editor journey: ${steps.length} steps, all checks passed`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
