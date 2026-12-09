-- Fixture rows of the dblog parity pages (scripts/parity-html-admin.sh,
-- parity/scenarios-html-admin-full/020-dblog-help.yml).
-- The script inserts them before the paired capture and deletes them by
-- their location afterwards (never by time; the shared log is not cleared).
-- New wids come from AUTO_INCREMENT: a reserved high wid range would move
-- the sequence, and dblog's cron would then trim every older row.
INSERT INTO watchdog (uid, type, message, variables, severity, link, location, referer, hostname, timestamp) VALUES
(1, 'rupal_parity_fixture', 'Fixture %name failed: @reason', 'a:2:{s:5:"%name";s:5:"alpha";s:7:"@reason";s:13:"<b>bold</b> &";}', 3, '<a href="/node/1">node</a>', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225600),
(0, 'rupal_parity_fixture', 'A long fixture message that is longer than fifty-six characters, so the view trims it at a word boundary', 'N;', 4, '', 'http://rupal-parity.fixture/dblog', 'http://rupal-parity.fixture/referer', '127.0.0.1', 1767225660),
(1, 'rupal_parity_fixture', 'Plain fixture message with a <a href="/admin">link</a>', 'a:0:{}', 6, NULL, 'http://rupal-parity.fixture/dblog', NULL, '127.0.0.1', 1767225720),
(1, 'rupal_parity_fixture', 'Fixture URL :url', 'a:1:{s:4:":url";s:14:"/admin/reports";}', 5, '', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225780),
(0, 'page not found', '@uri', 'a:1:{s:4:"@uri";s:23:"/rupal-parity-fixture/a";}', 4, '', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225840),
(0, 'page not found', '@uri', 'a:1:{s:4:"@uri";s:23:"/rupal-parity-fixture/a";}', 4, '', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225841),
(1, 'page not found', '@uri', 'a:1:{s:4:"@uri";s:27:"/rupal-parity-fixture/b?x=1";}', 4, '', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225842),
(0, 'access denied', 'Path: @uri. %type: @message in %function (line %line of %file).', 'a:6:{s:5:"%type";s:61:"Drupal\\Core\\Http\\Exception\\CacheableAccessDeniedHttpException";s:8:"@message";s:16:"Fixture message.";s:9:"%function";s:52:"Drupal\\Core\\Routing\\AccessAwareRouter->checkAccess()";s:5:"%file";s:68:"/var/www/html/web/core/lib/Drupal/Core/Routing/AccessAwareRouter.php";s:5:"%line";i:94;s:4:"@uri";s:28:"/rupal-parity-fixture/denied";}', 4, '', 'http://rupal-parity.fixture/dblog', '', '127.0.0.1', 1767225843);
