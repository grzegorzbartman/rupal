"""Compares the AJAX journey of PHP and Rupal.

Usage: python3 -I ajax_compare.py <php out dir> <rupal out dir>

The AJAX response JSON is compared byte for byte after masking what differs
by design: random HTML ID suffixes (`Html::getUniqueId()` in an AJAX request:
`--` and 11 base64url characters), form build IDs, the fid (auto increment) and the
`data-drupal-selector` of the upload input (its lower-cased ID). Also
compared: the response headers, the row dumps and the server-side settings
of the edit page (drupalSettings.ajax, ajaxTrustedUrl, ajaxPageState, file).
"""
import json
import os
import re
import sys


# A double quote in an HTML attribute: plain, JSON `\"` or Json::encode()'s `\u0022`.
Q = r'(?:"|\\"|\\u0022)'


def mask(s):
    s = re.sub(r'(edit-user-picture-0-upload-button|edit-user-picture-0-remove-button|edit-user-picture-0-upload'
               r'|edit-user-picture-0|ajax-wrapper)--[A-Za-z0-9_-]{11}', r'\1--RND', s)
    s = re.sub(r'edit-user-picture-0-upload-[a-z0-9_-]{9,11}(?=' + Q + ')', 'edit-user-picture-0-upload-rnd', s)
    s = re.sub(r'form-[A-Za-z0-9_-]{43}', 'form-BUILD', s)
    s = re.sub(r'file-[0-9]+-filename', 'file-FID-filename', s)
    s = re.sub(r'(name=' + Q + r'user_picture\[0\]\[fids\]' + Q + ' value=' + Q + ')[0-9]+', r'\1FID', s)
    return s


def libraries_of(response_text):
    """ajaxPageState.libraries of the settings command (the page's library set:
    navigation and contextual are not ported, so the sets differ by side)."""
    for c in json.loads(response_text):
        if c.get('command') == 'settings':
            return c['settings'].get('ajaxPageState', {}).get('libraries')
    return None


def mask_libraries(s):
    return re.sub(r'("libraries":")[A-Za-z0-9_-]+(")', r'\1LIBS\2', s)


def page_settings(path):
    h = open(path, encoding='utf-8').read()
    m = re.search(r'<script type="application/json" data-drupal-selector="drupal-settings-json">(.*?)</script>', h)
    if not m:
        return None
    d = json.loads(m.group(1))
    return {k: d.get(k) for k in ('ajax', 'ajaxTrustedUrl', 'ajaxPageState', 'file')} | {'keys': list(d.keys())}


def main():
    php, rupal = sys.argv[1], sys.argv[2]
    same = True
    for name in ('02-upload', '05-remove'):
        ta = open(os.path.join(php, name + '.response.json'), encoding='utf-8').read()
        tb = open(os.path.join(rupal, name + '.response.json'), encoding='utf-8').read()
        # Each side answers with the library set its page sent (ajax_page_state).
        for side, t, d in (('php', ta, php), ('rupal', tb, rupal)):
            sent = dict(json.load(open(os.path.join(d, name + '.request.json'))).get('fields') or []).get(
                'ajax_page_state[libraries]')
            page = (page_settings(os.path.join(d, '01-edit.html' if name == '02-upload' else '04-edit-with-file.html'))
                    or {}).get('ajaxPageState', {}).get('libraries')
            got = libraries_of(t)
            ok = got == (sent or page)
            print('%s %s %s: response ajaxPageState.libraries == the page\'s' % ('same' if ok else 'DIFF', side, name))
            same = same and ok
        a = mask_libraries(mask(ta))
        b = mask_libraries(mask(tb))
        if a == b:
            print('same %s.response.json (%d bytes masked)' % (name, len(a)))
        else:
            same = False
            print('DIFF %s.response.json' % name)
            ja, jb = json.loads(a), json.loads(b)
            for i in range(max(len(ja), len(jb))):
                ca = ja[i] if i < len(ja) else None
                cb = jb[i] if i < len(jb) else None
                if ca != cb:
                    print('  command %d:\n   php:   %s\n   rupal: %s' % (i, json.dumps(ca)[:1500], json.dumps(cb)[:1500]))
        ra = json.load(open(os.path.join(php, name + '.request.json')))
        rb = json.load(open(os.path.join(rupal, name + '.request.json')))
        # Transport headers of PHP's nginx (gzip) are not compared.
        for r in (ra, rb):
            for h in ('content-encoding', 'transfer-encoding', 'vary'):
                r.get('headers', {}).pop(h, None)
        for k in ('method', 'url', 'headers'):
            if ra.get(k) == rb.get(k):
                print('same %s request %s' % (name, k))
            else:
                same = False
                print('DIFF %s request %s:\n  php:   %s\n  rupal: %s' % (name, k, ra.get(k), rb.get(k)))
        if ra.get('fields') and rb.get('fields'):
            skip = ('form_token', 'ajax_page_state[libraries]', 'user_picture[0][fids]')
            fa = [[f[0], mask(f[1])] for f in ra['fields'] if f[0] not in skip]
            fb = [[f[0], mask(f[1])] for f in rb['fields'] if f[0] not in skip]
            print('%s %s request fields' % ('same' if fa == fb else 'DIFF', name))
            if fa != fb:
                same = False
                print('  php:   %s\n  rupal: %s' % (fa, fb))
    for name in ('02', '03', '05', '06'):
        a = open(os.path.join(php, 'rows-%s.json' % name)).read()
        b = open(os.path.join(rupal, 'rows-%s.json' % name)).read()
        print('%s rows-%s.json' % ('same' if a == b else 'DIFF', name))
        same = same and a == b
    for name in ('01-edit', '04-edit-with-file'):
        a = page_settings(os.path.join(php, name + '.html'))
        b = page_settings(os.path.join(rupal, name + '.html'))
        # Not ported on the Rupal side (other work): navigation and contextual
        # libraries (ajaxPageState.libraries, `contextual`), BigPipe state.
        for x in (a, b):
            if x:
                x['ajaxPageState'] = dict(x['ajaxPageState'] or {}, libraries='LIBS')
                x['keys'] = [k for k in x['keys'] if k not in ('contextual', 'bigPipePlaceholderIds')]
        if a == b:
            print('same %s page settings' % name)
        else:
            same = False
            print('DIFF %s page settings' % name)
            for k in sorted(set(a or {}) | set(b or {})):
                if (a or {}).get(k) != (b or {}).get(k):
                    print('  %s:\n   php:   %s\n   rupal: %s' % (k, json.dumps((a or {}).get(k)), json.dumps((b or {}).get(k))))
    for name in ('02-upload', '04-edit-with-file', '05-remove'):
        # jQuery's fade effect adds `style` while behaviors add `data-once`: the
        # attribute order of the live DOM depends on timing.
        a = mask(open(os.path.join(php, name + '.widget.html'), encoding='utf-8').read()).replace(' style=""', '')
        b = mask(open(os.path.join(rupal, name + '.widget.html'), encoding='utf-8').read()).replace(' style=""', '')
        print('%s %s.widget.html (browser DOM after the step)' % ('same' if a == b else 'DIFF', name))
        same = same and a == b
    steps_a = [l for l in open(os.path.join(php, 'steps.txt')) if 'page loads' in l]
    steps_b = [l for l in open(os.path.join(rupal, 'steps.txt')) if 'page loads' in l]
    print('%s page loads during AJAX steps: php %s rupal %s' % (
        'same' if steps_a == steps_b else 'DIFF', [l.split()[-1] for l in steps_a], [l.split()[-1] for l in steps_b]))
    print('ALL SAME' if same else 'DIFFERENCES')


if __name__ == '__main__':
    main()
