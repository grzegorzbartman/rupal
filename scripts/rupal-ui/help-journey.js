// Help on Rupal's themes (modules/help): the help
// index, a module's help page reached from it, a help topic reached from
// the topic list, a related topic reached from that topic, and the page help
// of the help block on an admin page. Checks the page titles against the
// links followed. Common checks per page: scripts/rupal-ui/journey-lib.js.
//
//   AXE_CORE=<axe.min.js> node scripts/rupal-ui/help-journey.js \
//     --url http://127.0.0.1:<port> --rupal <binary> --settings <site>/settings.toml
'use strict';
const { journey } = require('./journey-lib');

async function follow(j, link) {
  const text = (await link.textContent()).replace(/\s+/g, ' ').trim();
  await Promise.all([j.page.waitForNavigation({ waitUntil: 'networkidle' }), link.click()]);
  const h1 = await j.page.evaluate(() => ((document.querySelector('h1') || {}).textContent || '').replace(/\s+/g, ' ').trim());
  return { text, h1 };
}

journey('help', async (j) => {
  const { page } = j;
  await j.open('/admin/help');
  const modules = page.locator('main a[href^="/admin/help/"]:not([href*="/topic/"])');
  const topics = page.locator('main a[href^="/admin/help/topic/"]');
  await j.step('help index', await modules.count() > 5 && await topics.count() > 5,
    `${await modules.count()} module pages, ${await topics.count()} topics`);

  // A module's help page from the index.
  let r = await follow(j, page.locator('main a[href="/admin/help/node"]').first());
  await j.step('module help page', j.path() === '/admin/help/node' && r.h1 === r.text && (await j.text()).length > 200,
    `${r.text} -> ${r.h1}`);

  // A topic from the index, then a related topic from its page.
  await j.open('/admin/help');
  r = await follow(j, page.locator('main a[href^="/admin/help/topic/"]').first());
  await j.step('help topic', /^\/admin\/help\/topic\//.test(j.path()) && r.h1 === r.text, `${r.text} -> ${j.path()}`);
  const first = j.path();
  const related = page.locator(`main a[href^="/admin/help/topic/"]:not([href="${first}"])`);
  if (await related.count()) {
    r = await follow(j, related.first());
    await j.step('related topic', j.path() !== first && r.h1 === r.text, `${r.text} -> ${j.path()}`);
  } else {
    await j.step('related topic', false, `no related topic link on ${first}`, { audit: false });
  }

  // The page help of the help block on an admin page.
  await j.open('/admin/structure/types/add');
  const help = await page.evaluate(() => {
    const n = document.querySelector('.r-region--help');
    return n ? n.textContent.replace(/\s+/g, ' ').trim() : '';
  });
  await j.step('page help block', /Individual content types can have different fields/.test(help), help.slice(0, 120));
});
