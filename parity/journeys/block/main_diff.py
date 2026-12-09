"""Compare two captured <main> files (capture.py of parity/journeys/node).

python3 -I main_diff.py <php.main.html> <rupal.main.html>

Masks what differs by design: the help region (PHP: a BigPipe placeholder for
sessions; Rupal renders the help text), BigPipe placeholders, CSRF `token=`
query values. Prints a unified diff of the lines (leading spaces stripped)
and "EQUAL" when there is none.
"""
import difflib
import re
import sys


def norm(text):
    text = re.sub(r'<div class="help">\s*<div class="region region-help">.*?(?=<div class="region region-content">)',
                  'HELP ', text, flags=re.S)
    text = re.sub(r'<span data-big-pipe-placeholder-id="[^"]*">\s*</span>', 'BIGPIPE', text)
    text = re.sub(r'token=[A-Za-z0-9_-]{43}', 'token=TOKEN', text)
    # Html::getId() of the random build ID collapses "--": its length varies.
    text = re.sub(r'data-drupal-selector="form-[a-z0-9-]+"', 'data-drupal-selector="form-BUILD_ID"', text)
    return [line.strip() for line in text.splitlines() if line.strip()]


a = norm(open(sys.argv[1]).read())
b = norm(open(sys.argv[2]).read())
diff = list(difflib.unified_diff(a, b, "php", "rupal", lineterm="", n=1))
if diff:
    print("\n".join(diff[:int(sys.argv[3]) if len(sys.argv) > 3 else 120]))
    print("DIFF lines:", sum(1 for d in diff if d[:1] in "+-") - 2)
else:
    print("EQUAL")
