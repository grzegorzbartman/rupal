"""Full-page diff of two captured pages of the file journey.

Usage: python3 -I fullpage.py <php page.html> <rupal page.html>
Masks the values that differ by run or side (form build ID and token, the fid, the session-bound
CSRF tokens in URLs, the host) and prints a unified diff (empty: equal).
"""
import difflib
import re
import sys


def mask(text):
    text = re.sub(r'name="form_build_id" value="[^"]*"', 'name="form_build_id" value="X"', text)
    text = re.sub(r'data-drupal-selector="form-[a-z0-9-]+"', 'data-drupal-selector="form-X"', text)
    text = re.sub(r'name="form_token" value="[^"]*"', 'name="form_token" value="X"', text)
    text = re.sub(r'token=[A-Za-z0-9_-]{43}', 'token=X', text)
    text = re.sub(r'file-[0-9]+-filename', 'file-FID-filename', text)
    text = re.sub(r'name="user_picture\[0\]\[fids\]" value="[0-9]+"', 'fids="FID"', text)
    text = re.sub(r'https?://(rupal-ref\.ddev\.site|127\.0\.0\.1:[0-9]+)', 'http://HOST', text)
    return text


def main():
    a = mask(open(sys.argv[1]).read()).splitlines()
    b = mask(open(sys.argv[2]).read()).splitlines()
    diff = list(difflib.unified_diff(a, b, "php", "rupal", lineterm="", n=1))
    print("\n".join(diff) if diff else "No differences")


if __name__ == "__main__":
    main()
