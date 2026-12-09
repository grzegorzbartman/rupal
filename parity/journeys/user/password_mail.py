"""POST /user/password as an anonymous user and capture the collected mail.

Usage (as root, `python3 -I`): password_mail.py <base> <out dir> <name>

`system.mail` must be `test_mail_collector` (run-reset.sh sets it and restores it in a trap).
Writes 40-password-post.txt (status, masked Location), 41-password-message.main.html and
mail.json (the collected messages without `params`, the host masked).
"""
import json
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "node"))
from nform_client import Client  # noqa: E402
from reset_journey import Journey  # noqa: E402

PHP_STATE = (
    "echo json_encode(\\Drupal::state()->get('system.test_mail_collector', []), "
    "JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);"
)


def drush_eval(code):
    return subprocess.run(
        ["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev drush php:eval %s" % shq(code)],
        check=True, capture_output=True, text=True,
    ).stdout


def shq(s):
    return "'" + s.replace("'", "'\\''") + "'"


def main():
    base, out, name = sys.argv[1].rstrip("/"), sys.argv[2], sys.argv[3]
    j = Journey(base, out)
    drush_eval("\\Drupal::state()->delete('system.test_mail_collector');")
    c = Client(base)
    st, h, page = c.get("/user/password")
    fields = c.form_fields(page, "user-pass")
    fields.update({"name": name, "op": "Submit"})
    j.step(c, "40-password-post", "POST", "/user/password", fields)
    j.step(c, "41-password-message", "GET", "/user/password")
    mails = json.loads(drush_eval(PHP_STATE) or "[]")
    if not isinstance(mails, list):
        # Rupal writes key_value rows as JSON: PHP's
        # unserialize() gives FALSE, so read the row itself.
        raw = subprocess.run(
            ["su", "-", "dev", "-c", "cd ~/rupal-ref && ddev mysql -N -B -r -e %s" % shq(
                "SELECT value FROM key_value WHERE collection = 'state' AND name = 'system.test_mail_collector'")],
            check=True, capture_output=True, text=True,
        ).stdout
        mails = json.loads(raw)
    host = re.sub(r"^https?://", "", base)
    for m in mails:
        m.pop("params", None)
    text = json.dumps(mails, indent=1, ensure_ascii=False)
    text = text.replace(base, "BASE").replace(host, "HOST")
    with open(os.path.join(out, "mail.json"), "w") as f:
        f.write(text + "\n")
    with open(os.path.join(out, "mail-raw-link.txt"), "w") as f:
        links = re.findall(r"/user/reset/\d+/\d+/[A-Za-z0-9_-]{43}", json.dumps(mails))
        f.write("\n".join(links) + "\n")
    drush_eval("\\Drupal::state()->delete('system.test_mail_collector');")


if __name__ == "__main__":
    main()
