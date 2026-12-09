<?php
// Prints the decoded config rows of the CKEditor 5 journey (README) as JSON,
// without `uuid`: the editors and text formats of `standard`.
// Usage: php dump.php <db>
[$_, $db] = $argv;
$pdo = new PDO('mysql:host=127.0.0.1;port=26203', 'root', 'root');
$names = [
  'editor.editor.basic_html',
  'editor.editor.full_html',
  'filter.format.basic_html',
  'filter.format.full_html',
];
$out = [];
foreach ($names as $name) {
  $q = $pdo->prepare("SELECT data FROM `$db`.config WHERE collection = '' AND name = ?");
  $q->execute([$name]);
  $data = $q->fetchColumn();
  $v = $data === FALSE ? NULL : unserialize($data, ['allowed_classes' => FALSE]);
  if (is_array($v)) {
    unset($v['uuid']);
  }
  $out[$name] = $v;
}
// The image upload steps: the managed files, their usage and the node
// bodies (the site folder and the file UUIDs normalized: they differ by
// side).
$uuids = [];
foreach ($pdo->query("SELECT fid, uuid FROM `$db`.file_managed ORDER BY fid") as $r) {
  $uuids[$r['uuid']] = 'UUID-' . $r['fid'];
}
$normalize = fn($s) => strtr(preg_replace('#/sites/ck5-(php|rust)/files/#', '/sites/SITE/files/', (string) $s), $uuids);
$out['file_managed'] = $pdo->query("SELECT fid, uid, filename, uri, filemime, filesize, status FROM `$db`.file_managed ORDER BY fid")->fetchAll(PDO::FETCH_NUM);
$out['file_usage'] = $pdo->query("SELECT fid, module, type, id, count FROM `$db`.file_usage ORDER BY fid, module, type, id")->fetchAll(PDO::FETCH_NUM);
$out['node__body'] = array_map(fn($r) => [$r[0], $r[1], $normalize($r[2]), $r[3]], $pdo->query("SELECT entity_id, revision_id, body_value, body_format FROM `$db`.node__body ORDER BY entity_id")->fetchAll(PDO::FETCH_NUM));
$out['node_revision__body'] = $pdo->query("SELECT COUNT(*) FROM `$db`.node_revision__body")->fetchColumn();
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
