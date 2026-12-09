// Drag and drop of table rows with the pointer (themes/rupal_base/files/js/
// tabledrag.js): on the "Main navigation" menu of a
// `standard` scratch site, add two links, drag the second above the first
// with the mouse, check that no row stays marked as dragged, save, and
// check the weights in `menu_link_content_data`. The links are deleted at
// the end.
//
// The drag keeps the dragged rows in the document and moves the rows it
// passes; the check also asserts that the handle stays connected during
// the drag (the cause of the Safari bug: WebKit releases the pointer
// capture of an element that leaves the document). The container has only
// Chromium; Safari itself is checked by a person.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/tabledrag-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

journey('tabledrag', async (j) => {
  const page = j.page;
  const titles = ['Drag journey A', 'Drag journey B'];
  for (const title of titles) {
    await j.open('/admin/structure/menu/manage/main/add');
    await j.fill({ 'title[0][value]': title, 'link[0][uri]': '/node' });
    await j.submit();
  }
  const ids = j.sql(
    "SELECT id, title FROM menu_link_content_data WHERE title LIKE 'Drag journey %' ORDER BY title",
  );
  await j.step('two links added', ids.length === 2, JSON.stringify(ids));
  try {
    await j.open('/admin/structure/menu/manage/main');
    const row = (title) => page.locator('tr.draggable', { hasText: title });
    const order = async () =>
      page.$$eval('tr.draggable', (trs) => trs.map((tr) => tr.querySelector('td').textContent.replace(/\s+/g, ' ').trim()));
    const before = await order();
    const ia = before.findIndex((t) => t.includes(titles[0]));
    const ib = before.findIndex((t) => t.includes(titles[1]));
    await j.step('B below A before the drag', ia >= 0 && ib > ia, JSON.stringify(before));

    // Watch the handle of B: it must stay in the document during the drag.
    await page.evaluate((title) => {
      const tr = Array.from(document.querySelectorAll('tr.draggable')).find((r) => r.textContent.includes(title));
      const handle = tr.querySelector('.r-tabledrag-handle');
      window.__dragDetached = 0;
      const obs = new MutationObserver(() => {
        if (!handle.isConnected) window.__dragDetached += 1;
      });
      obs.observe(document.body, { childList: true, subtree: true });
      // A removal and re-insert in one call is invisible to isConnected
      // afterwards; count the removals of B's row itself.
      const obs2 = new MutationObserver((list) => {
        list.forEach((m) => m.removedNodes.forEach((n) => { if (n === tr) window.__dragDetached += 1; }));
      });
      obs2.observe(tr.parentNode, { childList: true });
    }, titles[1]);

    const handle = row(titles[1]).locator('.r-tabledrag-handle');
    const target = row(titles[0]);
    const hb = await handle.boundingBox();
    const tb = await target.boundingBox();
    await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2);
    await page.mouse.down();
    const steps = 12;
    for (let i = 1; i <= steps; i++) {
      const y = hb.y + hb.height / 2 + ((tb.y + 4) - (hb.y + hb.height / 2)) * (i / steps);
      await page.mouse.move(hb.x + hb.width / 2, y);
    }
    const marked = await page.$$eval('tr.r-tabledrag-dragging', (l) => l.length);
    await j.step('row marked while dragging', marked >= 1, `${marked} rows`);
    await page.mouse.up();
    const after = await order();
    const na = after.findIndex((t) => t.includes(titles[0]));
    const nb = after.findIndex((t) => t.includes(titles[1]));
    await j.step('B above A after the drag', nb >= 0 && nb < na, JSON.stringify(after));
    const left = await page.$$eval('tr.r-tabledrag-dragging', (l) => l.length);
    await j.step('no row left marked as dragged', left === 0, `${left} rows`);
    const detached = await page.evaluate(() => window.__dragDetached);
    await j.step('dragged row never left the document', detached === 0, `${detached} removals`);
    const changed = await page.$$eval('tr.r-tabledrag-changed', (l) => l.length);
    await j.step('moved rows marked as changed', changed >= 1, `${changed} rows`);

    await j.submit('Save');
    const weights = j.sql(
      "SELECT title, weight FROM menu_link_content_data WHERE title LIKE 'Drag journey %' ORDER BY weight, title",
    );
    await j.step(
      'saved order: B before A',
      weights.length === 2 && weights[0][0] === titles[1] && Number(weights[0][1]) < Number(weights[1][1]),
      JSON.stringify(weights),
    );
  } finally {
    for (const [id] of ids) {
      await j.open(`/admin/structure/menu/item/${id}/delete`);
      await j.submit();
    }
    const left = j.sql("SELECT COUNT(*) FROM menu_link_content_data WHERE title LIKE 'Drag journey %'");
    await j.step('links deleted', left[0] && left[0][0] === '0', JSON.stringify(left));
  }
});
