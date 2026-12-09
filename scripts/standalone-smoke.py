#!/usr/bin/env python3
"""HTTP smoke steps of the standalone check (scripts/standalone-check.sh).

    scripts/standalone-smoke.py <base url> <profile> <admin password>

Runs against a `rupal serve` of a site freshly installed by `rupal site:install
<profile>` with Rupal's defaults: the Rupal
themes `rupal_base` (default) and `rupal_admin` (admin) and, for `standard`, the
content types `article` and `page`. Steps: the login page, a login through the
form, admin pages, (standard) the content types, an article through
/node/add/article (title, body, select, checkboxes), its save and its page, the
logout. The theme steps check that a page renders with the expected Rupal theme
(its stylesheets below /rupal/themes/<theme>/ or its libraries in the include= list of an
aggregate below /rupal/assets/) and loads no asset below /core/.
Prints one line per step: `<step>\t<PASS|FAIL>\t<detail>`. Exit code 1 when a
step failed. Standard library only (no network beyond the base URL).
"""

import http.cookiejar
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

BASE, PROFILE, PASSWORD = sys.argv[1].rstrip('/'), sys.argv[2], sys.argv[3]
# The default theme is rupal_front; both themes extend rupal_base.
BASE_THEME, DEFAULT_THEME, ADMIN_THEME = 'rupal_base', 'rupal_front', 'rupal_admin'
failed = False


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


jar = http.cookiejar.CookieJar()
opener = urllib.request.build_opener(
    urllib.request.ProxyHandler({}),
    urllib.request.HTTPCookieProcessor(jar),
    NoRedirect(),
)


def request(path, data=None):
    body = urllib.parse.urlencode(data, doseq=True).encode() if data is not None else None
    req = urllib.request.Request(BASE + path, data=body)
    try:
        with opener.open(req, timeout=60) as r:
            return r.status, r.headers, r.read().decode('utf-8', 'replace')
    except urllib.error.HTTPError as e:
        return e.code, e.headers, e.read().decode('utf-8', 'replace')
    except OSError as e:
        return 0, {}, str(e)


def report(step, ok, detail):
    global failed
    failed |= not ok
    detail = re.sub(r'\s+', ' ', str(detail))[:300]
    print(f"{step}\t{'PASS' if ok else 'FAIL'}\t{detail}", flush=True)
    return ok


def why(status, headers, body):
    """A short reason for an unexpected answer."""
    reason = headers.get('X-Rupal-Not-Implemented', '') if headers else ''
    if reason:
        return f'{status} not implemented: {reason}'
    m = re.search(r'<title>(.*?)</title>', body, re.S)
    text = m.group(1) if m else body[:200]
    return f'{status} {text}'


def theme_check(step, body, theme):
    """The page renders with the Rupal theme `theme` and loads nothing below /core/."""
    themes = set(re.findall(r'(?:href|src)="/rupal/themes/([a-z_]+)/', body))
    # An aggregate of Rupal's libraries names them: include=rupal_base/global,...
    for include in re.findall(r'(?:href|src)="/rupal/assets/[a-z]+/[^"?]+\?include=([^"&]+)', body):
        themes.update(i.split('/')[0] for i in include.split(','))
    themes = sorted(themes)
    core = re.findall(r'(?:href|src)="(/core/[^"]*)"', body)
    missing = len(re.findall(r'<!-- rupal: no template for', body))
    expected = sorted({BASE_THEME, theme})
    ok = themes == sorted(expected) and not core
    report(step, ok, f"themes {','.join(themes) or 'none'}; /core/ assets {len(core)}"
           f"{' (' + core[0] + ')' if core else ''}; missing templates {missing}")


def form_fields(body, form_id):
    """The hidden and default fields of the form with this form_id."""
    for m in re.finditer(r'<form\b.*?</form>', body, re.S):
        form = m.group(0)
        if f'value="{form_id}"' not in form:
            continue
        fields = {}
        for inp in re.finditer(r'<input\b[^>]*>', form):
            tag = inp.group(0)
            name = re.search(r'\bname="([^"]*)"', tag)
            if not name:
                continue
            typ = re.search(r'\btype="([^"]*)"', tag)
            typ = typ.group(1) if typ else 'text'
            if typ in ('submit', 'button', 'image', 'file'):
                continue
            if typ in ('checkbox', 'radio') and 'checked' not in tag:
                continue
            value = re.search(r'\bvalue="([^"]*)"', tag)
            fields[name.group(1)] = value.group(1) if value else ''
        return {k: v.replace('&amp;', '&') for k, v in fields.items()}
    return None


# 1. The login page (default theme).
status, headers, body = request('/user/login')
login = form_fields(body, 'user_login_form') if status == 200 else None
report('login page', status == 200 and login is not None, why(status, headers, body))
if status == 200:
    theme_check(f'theme /user/login ({DEFAULT_THEME})', body, DEFAULT_THEME)

# 2. Log in through the form.
logged_in = False
if login is not None:
    login.update({'name': 'admin', 'pass': PASSWORD, 'op': 'Log in'})
    status, headers, body = request('/user/login', login)
    logged_in = status in (302, 303) and any(c.name.startswith('SESS') or c.name.startswith('SSESS') for c in jar)
    report('login', logged_in, f"{status} {headers.get('Location', '') if headers else ''}" if logged_in else why(status, headers, body))
else:
    report('login', False, 'no login form')

# 3. Admin pages (admin theme).
pages = ['/admin', '/admin/content', '/admin/structure', '/admin/config', '/admin/people',
         '/admin/modules', '/admin/config/system/site-information',
         '/admin/config/people/accounts', '/admin/reports/dblog', '/admin/reports',
         '/admin/reports/status']
if PROFILE == 'standard':
    pages += ['/admin/structure/types', '/admin/structure/block']
# What each list of a site without views shows (minimal).
MINIMAL_LISTS = {
    '/admin/content': 'There are no content items yet.',
    '/admin/people': 'title="sort by Username"',
    '/admin/reports/dblog': 'value="dblog_filter_form"',
}
for page in pages:
    if not logged_in:
        report(f'admin {page}', False, 'not logged in')
        continue
    status, headers, body = request(page)
    report(f'admin {page}', status == 200, why(status, headers, body))
    if page == '/admin/reports' and status == 200:
        linked = '/admin/reports/status"' in body
        report('reports index links to the status report', linked,
               'link found' if linked else 'no link to /admin/reports/status')
    if page == '/admin/reports/status' and status == 200:
        cards = 'r-status-counter' in body and 'r-status-info__run-cron' in body
        report('status report counters and cards', cards,
               'counters and "Run cron" button' if cards else 'no counters or no "Run cron" button')
    if page == '/admin' and status == 200:
        theme_check(f'theme /admin ({ADMIN_THEME})', body, ADMIN_THEME)
    # minimal has no views: the list builders and dblog's own overview answer, as in
    # PHP Drupal 12.0.0-rc1 (node's RouteSubscriber, UserListBuilder,
    # DbLogController::overview()).
    if PROFILE == 'minimal' and status == 200 and page in MINIMAL_LISTS:
        marker = MINIMAL_LISTS[page]
        report(f'list {page} (no views)', marker in body,
               f'{marker!r} found' if marker in body else f'no {marker!r}')
    # standard: the views of these routes take them over (an exposed filter form).
    if PROFILE == 'standard' and status == 200 and page in MINIMAL_LISTS:
        ok = 'views-exposed-form' in body
        report(f'view {page}', ok, 'views exposed form' if ok else 'no views exposed form')
    if page == '/admin/structure/types' and status == 200:
        types = [t for t in ('article', 'page') if f'/admin/structure/types/manage/{t}' in body]
        report('content types article, page', types == ['article', 'page'],
               f"listed: {', '.join(types) or 'none'}")

# 4. An article through the node form (standard): save, then its page.
if PROFILE == 'standard':
    nid = None
    if logged_in:
        status, headers, body = request('/node/add/article')
        fields = form_fields(body, 'node_article_form') if status == 200 else None
        if fields is None:
            report('node add form /node/add/article', False, why(status, headers, body))
        else:
            report('node add form /node/add/article', True, status)
            theme_check(f'theme /node/add/article ({ADMIN_THEME})', body, ADMIN_THEME)
            fields.update({'title[0][value]': 'Standalone check', 'body[0][value]': '<p>Hello</p>',
                           'field_category': 'news', 'field_topics[rust]': 'rust', 'op': 'Save'})
            status, headers, body = request('/node/add/article', fields)
            location = headers.get('Location', '') if headers else ''
            m = re.search(r'/node/(\d+)$', location)
            nid = m.group(1) if m else None
            report('node save', status in (302, 303) and nid is not None,
                   f'{status} {location}' if nid else why(status, headers, body))
        status, headers, body = request('/node/add/page')
        report('node add form /node/add/page', status == 200 and form_fields(body, 'node_page_form') is not None,
               why(status, headers, body))
    else:
        report('node add form /node/add/article', False, 'not logged in')
        report('node save', False, 'not logged in')
    if nid:
        status, headers, body = request(f'/node/{nid}')
        ok = status == 200 and 'Standalone check' in body and 'News' in body and 'Rust' in body
        report('node view', ok, why(status, headers, body))
        if status == 200:
            theme_check(f'theme /node/{nid} ({DEFAULT_THEME})', body, DEFAULT_THEME)
    else:
        report('node view', False, 'no node')

# 5. Log out through the confirm form.
if logged_in:
    status, headers, body = request('/user/logout/confirm')
    fields = form_fields(body, 'user_logout_confirm') if status == 200 else None
    if fields is None:
        report('logout', False, why(status, headers, body))
    else:
        fields['op'] = 'Log out'
        status, headers, body = request('/user/logout/confirm', fields)
        status2, headers2, body2 = request('/admin')
        report('logout', status in (302, 303) and status2 == 403,
               f'{status}, then /admin {status2}')
else:
    report('logout', False, 'not logged in')

sys.exit(1 if failed else 0)
