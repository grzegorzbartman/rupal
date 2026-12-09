"""Fetch a page as admin: python3 -I content_settings_fetch.py <base url> <path> <out.html>.

JOURNEY_HOST sends the Host header of a sites-subdir scratch site.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "journeys", "node"))
from nform_client import Client  # noqa: E402

c = Client(sys.argv[1])
c.login()
try:
    st, h, page = c.get(sys.argv[2])
    print(st, file=sys.stderr)
    with open(sys.argv[3], "w") as f:
        f.write(page)
finally:
    c.logout()
