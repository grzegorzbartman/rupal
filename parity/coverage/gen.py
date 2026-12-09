"""Builds the route inventory of the `standard` profile from routes.json (the PHP router dump of routes.php).

Usage: python3 gen.py <a watchdog wid of the site> (writes inventory.json and scen/{admin,anonymous}.yml).
"""
import json, re, sys, os

here = os.path.dirname(os.path.abspath(__file__))
routes = json.load(open(os.path.join(here, 'routes.json')))

# Values from existing content on the shared `db` (ids.json).
FILL = {
    'node': '1', 'node_revision': '1', 'node_type': 'article',
    'taxonomy_vocabulary': 'tags', 'taxonomy_term': '1', 'taxonomy_term_revision': '1',
    'user': '1', 'user_role': 'content_editor', 'block': 'default_admin_help',
    'block_content_type': 'basic', 'menu': 'main', 'filter_format': 'basic_html',
    'editor': 'basic_html', 'image_style': 'thumbnail', 'view': 'content',
    'date_format': 'medium', 'entity_form_mode': 'user.register',
    'entity_view_mode': 'node.teaser', 'field_config': 'node.article.body',
    'theme': 'default_admin', 'file': '1', 'js': 'nojs', 'event_id': None,
    'entity_type_id': 'node', 'abbreviation': 'CET', 'offset': '3600',
    'is_daylight_saving_time': '0', 'menu_link_plugin': 'system.admin_content',
}

# Per-route fills where a generic value does not fit.
ROUTE_FILL = {
    'view': {'display_id': 'page_1'},
}

SKIP_REASON = {
    'block_content': 'no block_content entity on db',
    'block_content_revision': 'no block_content entity on db',
    'menu_link_content': 'no menu_link_content entity on db',
    'path_alias': 'no path_alias entity on db',
    'image_effect': 'image effect UUIDs (skipped)',
    'timestamp': 'one-time login / cancel hash (would log in or cancel)',
    'hash': 'one-time login / cancel hash (would log in or cancel)',
    'hashed_pass': 'one-time login / cancel hash',
    'uid': 'one-time login routes (skipped)',
    'section_storage_type': 'layout_builder section storage (not part of standard)',
    'filepath': 'image derivative generation writes files (skipped)',
    'scheme': 'file download / derivative routes (skipped)',
    'selection_settings_key': 'autocomplete key from a form (skipped)',
    'uuid': 'block/region UUIDs from a form (skipped)',
    'source_name': 'config sync diff (no sync dir changes)',
    'collection': 'config sync diff (no sync dir changes)',
    'node_preview': 'node preview needs a form tempstore',
    'key': 'cron key / tempstore key (skipped)',
    'plugin_id': None, 'field_name': None, 'type': None, 'operation': None,
    'id': None, 'name': None,
}

# GET routes with side effects that must not run on the shared site.
SKIP_ROUTE = {
    'user.logout': 'logs out the capture session',
    'Drupal\\user\\Controller\\UserController::logout': 'logs out the capture session',
    'big_pipe.nojs': 'sets the BigPipe no-JS cookie of the capture client',
    'system.cron': 'runs cron',
}


def fill(r, wid):
    path = r['path']
    vals = dict(FILL)
    vals['event_id'] = wid
    defaults = r['defaults'] if isinstance(r['defaults'], dict) else {}
    for v in r['vars']:
        if v in ROUTE_FILL.get(r['vars'][0], {}):
            vals[v] = ROUTE_FILL[r['vars'][0]][v]
    if 'view_mode_name' in r['vars']:
        vals['view_mode_name'] = 'teaser' if 'node' in path or 'types' in path else 'default'
    if 'form_mode_name' in r['vars']:
        vals['form_mode_name'] = 'register' if '/people/' in path else 'default'
    if 'view' in r['vars'] and 'display_id' in r['vars']:
        vals['display_id'] = 'page_1'
    if 'entity_type' in r['vars']:
        vals['entity_type'] = 'node'
    if 'field_name' in r['vars'] and 'node_type' in r['vars']:
        vals['field_name'] = 'body'
    if 'name' in r['vars'] and r['name'] == 'help.page':
        vals['name'] = 'node'
    if 'modules' in r['vars']:
        vals['modules'] = 'node'
    if 'langcode' in r['vars']:
        vals['langcode'] = 'en'
    if 'arg_0' in r['vars']:
        vals['arg_0'] = '1'
    if r['name'].startswith('views_ui.form_'):
        vals['type'] = 'title' if r['name'] == 'views_ui.form_display' else 'field'
        vals['id'] = 'title'
    if 'operation' in r['vars']:
        return None, 'toggles a view display (state change, skipped)'
    if 'plugin_id' in r['vars'] and 'BlockAdd' in r['name'] or r['name'].startswith('block.admin_add'):
        vals['plugin_id'] = 'system_powered_by_block'
    if 'config_type' in r['vars']:
        vals['config_type'] = ''
        vals['config_name'] = ''
    out = path
    for v in r['vars']:
        val = vals.get(v)
        if val is None and v in defaults:
            val = str(defaults[v]) if defaults[v] is not None else ''
        if val is None:
            return None, SKIP_REASON.get(v) or f'parameter {{{v}}} not filled'
        out = out.replace('{' + v + '}', str(val))
    out = re.sub(r'/+$', '', out) or '/'
    return out, None


def main():
    wid = sys.argv[1]
    rows = []
    seen = {}
    for r in routes:
        methods = r['methods'] or ['GET']
        if 'GET' not in methods:
            rows.append((r['name'], r['path'], None, 'POST only'))
            continue
        if r['name'] in SKIP_ROUTE:
            rows.append((r['name'], r['path'], None, SKIP_ROUTE[r['name']]))
            continue
        req = r['req'] if isinstance(r['req'], dict) else {}
        if '_csrf_token' in req or '_csrf_request_header_token' in req:
            rows.append((r['name'], r['path'], None, 'CSRF token route (side effect, excluded)'))
            continue
        if r['name'].startswith('layout_builder.'):
            rows.append((r['name'], r['path'], None, 'layout_builder (not part of standard; its UI writes tempstore rows)'))
            continue
        if r['path'] == '/batch':
            rows.append((r['name'], r['path'], None, 'batch page (side effect, excluded)'))
            continue
        if r['name'].startswith('<'):
            rows.append((r['name'], r['path'], None, 'special route'))
            continue
        url, why = fill(r, wid)
        rows.append((r['name'], r['path'], url, why))
    json.dump(rows, open(os.path.join(here, 'inventory.json'), 'w'), indent=0)
    urls = []
    for _, _, u, _ in rows:
        if u and u not in urls:
            urls.append(u)
    for who in ('admin', 'anonymous'):
        with open(os.path.join(here, 'scen', f'{who}.yml'), 'w') as f:
            f.write(f'name: inv-{who}\nuser: {who}\nrequests:\n')
            for u in urls:
                f.write(f'  - GET {u}\n')
    print(len(rows), 'routes,', len(urls), 'distinct URLs,', sum(1 for r in rows if not r[2]), 'skipped')
    for n, p, u, w in rows:
        if not u:
            print('SKIP', n, p, w)


main()
