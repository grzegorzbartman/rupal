#!/usr/bin/env python3
"""The Field UI delete of a field over HTTP, as a browser posts it.

  ui_delete.py <base url> <host header> <path of the delete form>

Logs in as admin/admin (`/user/login`), GETs the field delete form, posts
it with its hidden inputs and "Delete", logs out through
`/user/logout/confirm`, and prints the delete response's status and
the status message.
"""

import html
import http.cookiejar
import re
import sys
import urllib.parse
import urllib.request


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def main():
    base, host, path = sys.argv[1], sys.argv[2], sys.argv[3]
    jar = http.cookiejar.CookieJar()
    opener = urllib.request.build_opener(
        urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(jar), NoRedirect)

    def request(method, p, fields=None):
        data = urllib.parse.urlencode(fields).encode() if fields is not None else None
        req = urllib.request.Request(base + p, data=data, method=method, headers={'Host': host})
        try:
            r = opener.open(req)
            return r.status, r.read().decode('utf-8', 'replace')
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode('utf-8', 'replace')

    def form_fields(page, form_id):
        m = re.search(r'<form\b[^>]*id="' + re.escape(form_id) + r'[^"]*"[^>]*>(.*?)</form>', page, re.S)
        if not m:
            raise SystemExit(f'no form {form_id} on {path}')
        out = []
        for tag in re.findall(r'<input\b[^>]*>', m.group(1)):
            kind = re.search(r'\stype="([^"]*)"', tag)
            name = re.search(r'\sname="([^"]*)"', tag)
            value = re.search(r'\svalue="([^"]*)"', tag)
            if name and kind and kind.group(1) in ('hidden', 'text', 'password'):
                out.append((html.unescape(name.group(1)), html.unescape(value.group(1)) if value else ''))
        return out

    status, page = request('GET', '/user/login')
    fields = [(k, v) for k, v in form_fields(page, 'user-login-form') if k not in ('name', 'pass')]
    status, _ = request('POST', '/user/login', fields + [('name', 'admin'), ('pass', 'admin'), ('op', 'Log in')])
    if status not in (302, 303):
        raise SystemExit(f'login: {status}')
    try:
        status, page = request('GET', path)
        if status != 200:
            raise SystemExit(f'GET {path}: {status}')
        status, _ = request('POST', path, form_fields(page, 'field-config-delete-form') + [('op', 'Delete')])
        print(f'delete: {status}')
        _, page = request('GET', '/admin/structure/types/manage/article/fields')
        m = re.search(r'has been deleted from the[^<]*<em[^>]*>[^<]*</em>', page)
        print('message:', re.sub(r'<[^>]+>', '', m.group(0)) if m else None)
    finally:
        _, page = request('GET', '/user/logout/confirm')
        try:
            fields = form_fields(page, 'user-logout-confirm')
            request('POST', '/user/logout/confirm', fields + [('op', 'Log out')])
        except SystemExit:
            pass


if __name__ == '__main__':
    main()
