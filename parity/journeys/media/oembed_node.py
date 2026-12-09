"""A node with a remote video for the page parity of the `oembed` formatter
, on the media scratch site.

Usage: python3 -I oembed_node.py up|down

`up` (with oembed_fixture_server.py running): sets `media.settings:
oembed_providers_url` to the fixture server, creates (drush, PHP) the
`remote_video` media item "oEmbed parity video" with the recorded YouTube
URL and the article "oEmbed parity node" referencing it in `field_media`,
alias /oembed-node. Then run:

  PHP_URL=... SITE_URI=http://media-scratch RUPAL_PARITY_HOST=media-scratch \\
    RUPAL_DB=media_scratch SCENARIOS=parity/scenarios-html-media-oembed \\
    RUPAL_URL=... scripts/parity-html-admin.sh <out>

`down`: deletes the node, the media item, the thumbnail (rows and file),
the provider key/value row, and puts back `oembed_providers_url`.
"""

import os
import shlex
import subprocess
import sys

HOST = os.environ.get("JOURNEY_HOST", "media-scratch")
FILES = os.environ.get("JOURNEY_FILES", "/home/dev/rupal-ref/web/sites/%s/files" % HOST)
FIXTURE_BASE = os.environ.get("OEMBED_BASE", "http://172.17.0.1:8515")
DEFAULT_URL = "https://oembed.com/providers.json"

UP = r"""
$media = \Drupal\media\Entity\Media::create([
  'bundle' => 'remote_video',
  'name' => 'oEmbed parity video',
  'uid' => 1,
  'field_media_oembed_video' => 'https://www.youtube.com/watch?v=jNQXAC9IVRw',
]);
$media->save();
$node = \Drupal\node\Entity\Node::create([
  'type' => 'article',
  'title' => 'oEmbed parity node',
  'uid' => 1,
  'field_media' => [['target_id' => $media->id()]],
  'path' => ['alias' => '/oembed-node'],
]);
$node->save();
echo $node->id() . ' ' . $media->id();
"""

DOWN = r"""
foreach (\Drupal::entityTypeManager()->getStorage('node')->loadByProperties(['title' => 'oEmbed parity node']) as $n) { $n->delete(); }
foreach (\Drupal::entityTypeManager()->getStorage('media')->loadByProperties(['name' => 'oEmbed parity video']) as $m) { $m->delete(); }
foreach (\Drupal::entityTypeManager()->getStorage('file')->loadMultiple() as $f) {
  if (str_starts_with($f->getFileUri(), 'public://oembed_thumbnails/')) { $f->delete(); }
}
\Drupal::keyValue('media')->delete('oembed_providers');
"""


def drush(*args):
    cmd = "cd ~/rupal-ref && ddev drush --uri=http://%s %s" % (HOST, " ".join(shlex.quote(a) for a in args))
    return subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True).stdout.strip()


def main():
    if sys.argv[1:] == ["up"]:
        drush("config:set", "media.settings", "oembed_providers_url", FIXTURE_BASE + "/providers.json", "-y")
        print(drush("php:eval", UP))
        drush("cr")
    elif sys.argv[1:] == ["down"]:
        drush("php:eval", DOWN)
        drush("config:set", "media.settings", "oembed_providers_url", DEFAULT_URL, "-y")
    else:
        raise SystemExit(__doc__)


main()
