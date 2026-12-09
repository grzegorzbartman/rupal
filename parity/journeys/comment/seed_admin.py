"""An unapproved comment for the comment admin pages.

JOURNEY_HOST=cmt4-scratch python3 -I seed_admin.py <base url>

After seed.py: an anonymous comment "Queued by guest" on node 1 that stays in the
approval queue (/admin/content/comment/approval). Then every comment gets distinct
`created`/`changed` times (1796260600 + 10 * cid): the admin view sorts by `changed`, and
ties have no fixed order in MySQL. Run it on one site only.
"""
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "taxonomy"))
sys.path.insert(1, os.path.join(HERE, "..", "node"))
from nform_client import Client  # noqa: E402
from forms import submit  # noqa: E402

anon = Client(sys.argv[1])
submit(anon, "/comment/reply/node/1/comment", "comment-form",
       {"name": "Guest", "mail": "guest@example.com", "subject[0][value]": "Queued by guest",
        "comment_body[0][value]": "Waiting for approval"}, "Save")
cmd = ('cd ~/rupal-ref && ddev drush --uri=http://%s sql:query '
       '"UPDATE comment_field_data SET created = 1796260600 + 10 * cid, changed = 1796260600 + 10 * cid"'
       % os.environ.get("JOURNEY_HOST", "cmt4-scratch"))
subprocess.run(["su", "-", "dev", "-c", cmd], check=True)
