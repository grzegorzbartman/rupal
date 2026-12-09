"""Compares the dialog AJAX responses of dialog.js.

Usage: python3 -I dialog_compare.py <php out dir> <rupal out dir>

Masks: random HTML ID suffixes (`--` + 11 base64url characters in an AJAX request), form
build IDs and tokens. The commands are compared byte for byte (raw JSON after masking);
for a difference the commands are printed side by side.
"""
import difflib
import json
import os
import re
import sys
import urllib.parse

Q = r'(?:"|\\"|\\u0022)'


def mask(s):
    # Html::getId() of a random ID (`data-drupal-selector` of a form): lower case, `-`.
    s = re.sub(r'(data-drupal-selector=' + Q + r'[a-z0-9-]+?)-[a-z0-9_-]{11}(?=' + Q + ')', r'\1-rnd', s)
    s = re.sub(r'--[A-Za-z0-9_-]{11}(?=' + Q + r'|--|[^A-Za-z0-9_-])', '--RND', s)
    # ajaxPageState.libraries is the page's library set (checked against the request below).
    s = re.sub(r'(\\u0022libraries\\u0022:\\u0022|"libraries":")[A-Za-z0-9_-]+', r'\1LIBS', s)
    s = re.sub(r'form-[A-Za-z0-9_-]{43}', 'form-BUILD', s)
    s = re.sub(r'(name=' + Q + r'form_token' + Q + r' value=' + Q + r')[A-Za-z0-9_-]+', r'\1TOKEN', s)
    return s


def main():
    php, rupal = sys.argv[1], sys.argv[2]
    same = True
    for f in sorted(os.listdir(php)):
        if not f.endswith('.response.json'):
            continue
        for side, d in (('php', php), ('rupal', rupal)):
            sent = dict(urllib.parse.parse_qsl(json.load(open(os.path.join(
                d, f.replace('.response.json', '.request.json'))))['post'] or '')).get('ajax_page_state[libraries]')
            got = [c['settings'].get('ajaxPageState', {}).get('libraries')
                   for c in json.load(open(os.path.join(d, f))) if c.get('command') == 'settings']
            ok = all(g == sent for g in got)
            same = same and ok
            print('%s %s %s: ajaxPageState.libraries == the libraries the page sent' % ('same' if ok else 'DIFF', side, f))
        a = mask(open(os.path.join(php, f), encoding='utf-8').read())
        b = mask(open(os.path.join(rupal, f), encoding='utf-8').read())
        if a == b:
            print('same %s (%d bytes masked)' % (f, len(a)))
            continue
        same = False
        print('DIFF %s' % f)
        ja, jb = json.loads(a), json.loads(b)
        for i in range(max(len(ja), len(jb))):
            ca = json.dumps(ja[i] if i < len(ja) else None, indent=1, sort_keys=False).splitlines()
            cb = json.dumps(jb[i] if i < len(jb) else None, indent=1, sort_keys=False).splitlines()
            for line in difflib.unified_diff(ca, cb, 'php', 'rupal', lineterm='', n=1):
                print('  ' + line[:300])
    print('ALL SAME' if same else 'DIFFERENCES')


if __name__ == '__main__':
    main()
