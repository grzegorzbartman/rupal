"""A local release history server from the recorded fixtures of
modules/update/tests/fixtures/release-history.

Usage: python3 -I fixture_server.py [<listen address> [<port>]]

Defaults: 0.0.0.0 port 8516. The DDEV web container reaches it as
http://172.17.0.1:8516 (the docker bridge), the host too, so PHP and Rupal
fetch the same URLs. Set `update.settings:fetch.url` of the scratch site to
http://172.17.0.1:8516/<scenario>:

- /<scenario>/<project>/current: the file <scenario>/<project>.xml
  (`current`: the recorded drupal.org XML of 2026-12-03, trimmed to 11
  releases; `security`: the same with a 12.0.0 security release added);
  a missing file is a 404 (the `missing` scenario);
- /rupal/<project>/current: the same files under the scenario `rupal` (the
  Rupal release feed).

The query string (site_key, version, list) is ignored. Each request is
printed (method, path) so a journey can count them. No live network is used.
"""

import http.server
import os
import sys
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "..", "modules", "update", "tests", "fixtures", "release-history")


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        url = urllib.parse.urlsplit(self.path)
        print("GET", self.path, flush=True)
        parts = [p for p in url.path.split("/") if p]
        if len(parts) == 3 and parts[2] == "current" and all(
            p.replace("_", "").replace("-", "").isalnum() for p in parts
        ):
            path = os.path.join(FIXTURES, parts[0], parts[1] + ".xml")
            if os.path.isfile(path):
                with open(path, "rb") as f:
                    self.send(200, "text/xml; charset=utf-8", f.read())
                return
        self.send(404, "text/plain", b"Not found")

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
    port = int(sys.argv[2]) if len(sys.argv) > 2 else 8516
    http.server.ThreadingHTTPServer((host, port), Handler).serve_forever()


if __name__ == "__main__":
    main()
