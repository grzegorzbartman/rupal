"""A local oEmbed server from the recorded fixtures of
modules/media/tests/fixtures/oembed.

Usage: python3 -I oembed_fixture_server.py [<listen address> [<port>]]

Defaults: 0.0.0.0 port 8515, base URL http://172.17.0.1:8515 (the docker
bridge: the DDEV web container reaches it as host.docker.internal, the
host as 172.17.0.1, so PHP and Rupal fetch the same URLs). Set
OEMBED_BASE to change the base URL.

- /providers.json: the recorded YouTube and Vimeo entries of
  https://oembed.com/providers.json with their endpoint URLs moved to
  this server;
- /oembed?url=<watch URL>: the recorded YouTube resource of
  https://www.youtube.com/watch?v=jNQXAC9IVRw with its thumbnail URL moved
  to this server (other URLs: 404);
- /vi/jNQXAC9IVRw/hqdefault.jpg: the recorded thumbnail;
- /oembed?url=<LINK_WATCH> and <PHOTO_WATCH>: the `link` and `photo`
  resources of link-example.json and photo-example.json (written for
  Rupal after the oEmbed spec's examples, not recorded: YouTube answers no
  such types; served under the YouTube provider so that the
  `remote_video` type accepts the URLs, the photo URL
  moved to this server.

Each request is printed (method, path) so a journey can count them.
No live network is used.
"""

import http.server
import json
import os
import sys
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "..", "modules", "media", "tests", "fixtures", "oembed")
BASE = os.environ.get("OEMBED_BASE", "http://172.17.0.1:8515")
WATCH = "https://www.youtube.com/watch?v=jNQXAC9IVRw"
THUMB = "/vi/jNQXAC9IVRw/hqdefault.jpg"
LINK_WATCH = "https://www.youtube.com/watch?v=rupalLink01"
PHOTO_WATCH = "https://www.youtube.com/watch?v=rupalPhoto1"


def providers():
    data = json.load(open(os.path.join(FIXTURES, "providers.json")))
    for p in data:
        for e in p["endpoints"]:
            if p["provider_name"] == "YouTube":
                e["url"] = BASE + "/oembed"
            else:
                e["url"] = BASE + "/vimeo/oembed.{format}"
    return json.dumps(data).encode()


def resource():
    data = json.load(open(os.path.join(FIXTURES, "youtube-jNQXAC9IVRw.json")))
    data["thumbnail_url"] = BASE + THUMB
    return json.dumps(data).encode()


def static_resource(name):
    data = json.load(open(os.path.join(FIXTURES, name)))
    if "url" in data:
        data["url"] = BASE + "/photos/7.png"
    # PHP's ResourceFetcher::createResource() looks the provider name up
    # (ProviderRepository::get() throws for an unknown name): the provider
    # of the endpoint.
    data["provider_name"] = "YouTube"
    data["provider_url"] = "https://www.youtube.com/"
    return json.dumps(data).encode()


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        url = urllib.parse.urlsplit(self.path)
        query = urllib.parse.parse_qs(url.query)
        print("GET", self.path, flush=True)
        if url.path == "/providers.json":
            self.send(200, "application/json", providers())
        elif url.path == "/oembed" and query.get("url") == [WATCH]:
            self.send(200, "application/json", resource())
        elif url.path == "/oembed" and query.get("url") == [LINK_WATCH]:
            self.send(200, "application/json", static_resource("link-example.json"))
        elif url.path == "/oembed" and query.get("url") == [PHOTO_WATCH]:
            self.send(200, "application/json", static_resource("photo-example.json"))
        elif url.path == THUMB:
            self.send(200, "image/jpeg", open(os.path.join(FIXTURES, "hqdefault.jpg"), "rb").read())
        else:
            self.send(404, "text/plain", b"Not found\n")

    def send(self, status, ctype, body):
        self.send_response(status)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def main():
    host = sys.argv[1] if len(sys.argv) > 1 else "0.0.0.0"
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 8515
    http.server.ThreadingHTTPServer((host, port), Handler).serve_forever()


main()
