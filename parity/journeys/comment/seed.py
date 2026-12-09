"""Three threaded comments on node 1 for the page parity.

JOURNEY_HOST=cmt2-scratch python3 -I seed.py <base url>

An anonymous comment (approved by admin through the edit form), an admin comment and an
admin reply to it. Run it on one site only: both sites serve the same scratch database.
Delete them with `drush --uri=http://cmt2-scratch entity:delete comment`.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import submit  # noqa: E402


def cid_of(subject):
    cmd = ('cd ~/rupal-ref && ddev drush --uri=http://%s sql:query '
           '"SELECT cid FROM comment_field_data WHERE subject = \'%s\'"'
           % (os.environ.get("JOURNEY_HOST", "cmt2-scratch"), subject))
    out = subprocess.run(["su", "-", "dev", "-c", cmd], capture_output=True, text=True, check=True)
    return out.stdout.split()[0]


base = sys.argv[1]
anon = Client(base)
submit(anon, "/comment/reply/node/1/comment", "comment-form",
       {"name": "Visitor", "mail": "visitor@example.com", "subject[0][value]": "First anonymous",
        "comment_body[0][value]": "Hello from a visitor"}, "Save")
c = Client(base)
c.login()
try:
    submit(c, "/comment/%s/edit" % cid_of("First anonymous"), "comment-form", {"status": "1"}, "Save")
    submit(c, "/comment/reply/node/1/comment", "comment-form",
           {"subject[0][value]": "Admin says", "comment_body[0][value]": "<p>Admin comment body</p>"},
           "Save")
    submit(c, "/comment/reply/node/1/comment/%s" % cid_of("Admin says"), "comment-form",
           {"subject[0][value]": "Admin replies", "comment_body[0][value]": "<p>A threaded reply</p>"},
           "Save")
finally:
    c.logout()
