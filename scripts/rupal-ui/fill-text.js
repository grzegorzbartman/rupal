// Fills the textarea of a `text_format` element in a Rupal theme. A format
// with Rupal's editor hides the textarea behind the
// editor: the HTML goes in through the editor's source mode, so the value is
// saved as given (also markup the editor would rewrite).
//
//   const fillText = require('./rupal-ui/fill-text');
//   await fillText(page, 'textarea[name="body[0][value]"]', '<p>Text</p>');
async function fillText(page, selector, html) {
  // The editor module sets `data-editor-active-text-format` once it is done
  // (the editor attached, or a format without an editor).
  await page.waitForFunction((sel) => {
    const t = document.querySelector(sel);
    return t && (!t.hasAttribute('data-r-editor') || t.hasAttribute('data-editor-active-text-format'));
  }, selector, { timeout: 15000 });
  await page.$eval(selector, (t) => {
    const ed = t.rupalEditor;
    if (ed && !ed.source) {
      ed.root.querySelector('[data-r-editor-command="source"]').click();
    }
  });
  await page.fill(selector, html);
}
module.exports = fillText;
