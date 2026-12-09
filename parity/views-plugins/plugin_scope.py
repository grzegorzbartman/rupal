"""The lists: which Views plugin IDs are in scope, which of them Rupal ports.

Usage (a dev tool; it reads Drupal's source, Rupal never runs it):

    python3 -I parity/views-plugins/plugin_scope.py <drupal root> [--write]

Inputs:
- the plugin declarations of core (`#[Views<Type>('<id>')]` attributes,
  the same rule as `modules/views/tests/fixtures/list_plugins.py`);
- the views that core ships: `core/modules/*/config/{install,optional}`,
  the profiles `minimal`, `standard`, `demo_umami` and `core/recipes`;
- the Views UI wizards' defaults: the default wizard of `ViewAddForm`
  (`node`, or `users` without node), parsed from `WizardPluginBase` and the
  wizard class, plus the few IDs that come from the views data at run time
  (`WIZARD_DATA` below, each with its PHP source);
- Rupal's ported set: `modules/views/src/plugins.rs` `PORTED`.

Output: `modules/views/tests/fixtures/plugin_scope.tsv` (type, id, module,
scope, uses, sources, ported), checked by the test
`plugins::tests::scope_list_matches_ported`, and with `--write` the guide
section "Plugins in scope" of `docs/guides/modules/views.md` (between
the `d97:begin`/`d97:end` markers). Without `--write` it prints the section.
"""

import glob
import os
import re
import sys

import yaml

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TSV = os.path.join(REPO, "modules/views/tests/fixtures/plugin_scope.tsv")
GUIDE = os.path.join(REPO, "docs/guides/modules/views.md")
PLUGINS_RS = os.path.join(REPO, "modules/views/src/plugins.rs")

# Display option key -> plugin type.
OPTION_TYPES = {
    "access": "Access",
    "cache": "Cache",
    "query": "Query",
    "exposed_form": "ExposedForm",
    "pager": "Pager",
    "style": "Style",
    "row": "Row",
}
# Handler section -> plugin type.
HANDLER_TYPES = {
    "fields": "Field",
    "filters": "Filter",
    "sorts": "Sort",
    "arguments": "Argument",
    "relationships": "Relationship",
    "header": "Area",
    "footer": "Area",
    "empty": "Area",
}

# The wizard IDs that come from the views data at run time, not from the
# wizard's code: (wizard, type, id, PHP source).
WIZARD_DATA = [
    ("node", "Sort", "date", "defaultDisplaySorts(): $data['created']['sort']['id'] (EntityViewsData)"),
    ("node", "Filter", "bundle", "defaultDisplayFiltersUser(): $table_data['type']['filter']['id']"),
    ("node", "Row", "node_rss", "page feed: key(fetchPluginNames('row', 'feed', ['node_field_data']))"),
    ("node", "Row", "data_entity", "REST export: RestExport::defineOptions() row default"),
    ("users", "Sort", "date", "defaultDisplaySorts(): $data['created']['sort']['id'] (EntityViewsData)"),
    ("users", "Row", "entity:user", "rowStyleOptions(): fetchPluginNames('row', 'normal', ['users_field_data'])"),
    ("users", "Row", "rss_fields", "page feed: key(fetchPluginNames('row', 'feed', ['users_field_data']))"),
    ("users", "Row", "data_entity", "REST export: RestExport::defineOptions() row default"),
]

# Handlers whose views data ID differs from the stored `plugin_id` (the
# views data decides the handler): (view, type, id, why).
VIEWS_DATA_HANDLERS = [
    ("moderated_content", "Field", "moderation_state_field",
     "content_moderation's views data of `moderation_state` (stored `plugin_id: field`)"),
]

# Joins come from the views data, not from a view: `standard` joins every
# table; `field_or_language_join` only a field translatable on some bundles
# (site config), `casted_int_field_join` only `file_usage` to entity tables
# (no shipped view), `subquery` no core views data.
JOINS_IN_SCOPE = {"standard": "every join of the views data"}


def declared(root):
    pat = re.compile(r"""#\[Views(\w+)\(\s*(?:id:\s*)?["']([^"']+)["']""", re.S)
    out = {}
    for d, _, files in os.walk(os.path.join(root, "core")):
        if "/tests/" in d + "/" or "/node_modules" in d:
            continue
        for f in files:
            if not f.endswith(".php"):
                continue
            p = os.path.join(d, f)
            s = open(p, encoding="utf-8", errors="replace").read()
            for m in pat.finditer(s):
                mod = re.search(r"core/(?:modules|lib/Drupal/Core)/?(\w*)", p)
                out[(m.group(1), m.group(2))] = (mod.group(1) if mod else "?", p)
    return out


def shipped_views(root):
    files = glob.glob(os.path.join(root, "core/modules/*/config/install/views.view.*.yml"))
    files += glob.glob(os.path.join(root, "core/modules/*/config/optional/views.view.*.yml"))
    for profile in ("minimal", "standard", "demo_umami"):
        files += glob.glob(os.path.join(root, "core/profiles", profile, "**/views.view.*.yml"), recursive=True)
    files += glob.glob(os.path.join(root, "core/recipes/**/views.view.*.yml"), recursive=True)
    return sorted(set(files))


def resolve(decl, ptype, pid):
    """A config ID to a declared plugin: derivatives (`entity:taxonomy_term`)
    belong to their base plugin (`entity`)."""
    if (ptype, pid) in decl:
        return pid
    if ":" in pid and (ptype, pid.split(":")[0]) in decl:
        return pid.split(":")[0]
    raise SystemExit(f"unknown plugin {ptype} {pid}")


def view_uses(decl, path, root):
    view = yaml.safe_load(open(path, encoding="utf-8"))
    name = view["id"]
    rel = os.path.relpath(path, root)
    src = "view:" + name + (" (umami)" if "demo_umami" in rel else "")
    uses = []
    for display in (view.get("display") or {}).values():
        uses.append(("Display", display["display_plugin"]))
        opts = display.get("display_options") or {}
        for key, ptype in OPTION_TYPES.items():
            if isinstance(opts.get(key), dict) and opts[key].get("type"):
                uses.append((ptype, opts[key]["type"]))
        for key, ptype in HANDLER_TYPES.items():
            for item in (opts.get(key) or {}).values():
                if item.get("plugin_id"):
                    uses.append((ptype, item["plugin_id"]))
                if key != "arguments":
                    continue
                action = item.get("default_action")
                if item.get("validate", {}).get("type"):
                    uses.append(("ArgumentValidator", item["validate"]["type"]))
                if action == "default" and item.get("default_argument_type"):
                    uses.append(("ArgumentDefault", item["default_argument_type"]))
                if action == "summary" and item.get("summary", {}).get("format"):
                    uses.append(("Style", item["summary"]["format"]))
    uses += [(t, i) for v, t, i, _ in VIEWS_DATA_HANDLERS if v == name]
    return src, [(t, resolve(decl, t, i)) for t, i in uses]


def wizard_uses(decl, root):
    form = open(os.path.join(root, "core/modules/views_ui/src/ViewAddForm.php"), encoding="utf-8").read()
    m = re.search(r"moduleExists\('(\w+)'\) \? '(\w+)' : '(\w+)'", form)
    if not m:
        raise SystemExit("ViewAddForm: default wizard not found")
    wizards = [m.group(2), m.group(3)]
    base = open(os.path.join(root, "core/modules/views/src/Plugin/views/wizard/WizardPluginBase.php"), encoding="utf-8").read()
    out = {}
    for wizard in wizards:
        _, cls = decl[("Wizard", wizard)]
        code = base + open(cls, encoding="utf-8").read()
        uses = [("Wizard", wizard)]
        uses += [("Display", d) for d in re.findall(r"newDisplay\('(\w+)'", code)]
        for key, pid in re.findall(r"\$display_options\['(\w+)'\]\['type'\] = '([^']+)'", code):
            if key in OPTION_TYPES:
                uses.append((OPTION_TYPES[key], pid))
        for key, pid in re.findall(r"\$display_options\['(\w+)'\] = \['type' => '([^']+)'\]", code):
            if key in OPTION_TYPES:
                uses.append((OPTION_TYPES[key], pid))
        for key, pid in re.findall(r"\$display_options\['(\w+)'\]\['\w+'\]\['plugin_id'\] = '([^']+)'", code):
            uses.append((HANDLER_TYPES[key], pid))
        # The literal `'plugin_id' => '...'` items of the wizards are filters
        # (`$filters` of the wizard, the status filter, "tagged with").
        uses += [("Filter", pid) for pid in re.findall(r"'plugin_id' => '([^']+)'", code)]
        uses += [(t, i) for w, t, i, _ in WIZARD_DATA if w == wizard]
        out["wizard:" + wizard] = [(t, resolve(decl, t, i)) for t, i in uses]
    return out


def ported():
    s = open(PLUGINS_RS, encoding="utf-8").read()
    body = s.split("pub const PORTED")[1].split("];")[0]
    return set(re.findall(r'\("(\w+)", "([^"]+)"\)', body))


def main():
    root = sys.argv[1]
    decl = declared(root)
    done = ported()
    sources = {}
    counts = {}
    views = shipped_views(root)
    for path in views:
        src, uses = view_uses(decl, path, root)
        for u in uses:
            sources.setdefault(u, set()).add(src)
            counts[u] = counts.get(u, 0) + 1
    for src, uses in wizard_uses(decl, root).items():
        for u in uses:
            sources.setdefault(u, set()).add(src)
            counts[u] = counts.get(u, 0) + 1
    for jid, why in JOINS_IN_SCOPE.items():
        sources.setdefault(("Join", jid), set()).add(why)
    rows = []
    for (t, i), (mod, _) in sorted(decl.items()):
        scope = "in" if (t, i) in sources else "deferred"
        rows.append((t, i, mod, scope, counts.get((t, i), 0), ",".join(sorted(sources.get((t, i), []))), "yes" if (t, i) in done else "no"))
    with open(TSV, "w", encoding="utf-8") as f:
        f.write("# type\tid\tmodule\tscope\tuses\tsources\tported (generated by parity/views-plugins/plugin_scope.py)\n")
        for r in rows:
            f.write("\t".join(str(x) for x in r) + "\n")
    n_profile = sum("/core/profiles/" in p for p in views)
    section = guide_section(rows, len(views), n_profile)
    if "--write" in sys.argv:
        g = open(GUIDE, encoding="utf-8").read()
        begin, end = "<!-- d97:begin -->", "<!-- d97:end -->"
        if begin not in g:
            raise SystemExit("guide: markers missing")
        head, rest = g.split(begin)
        _, tail = rest.split(end)
        open(GUIDE, "w", encoding="utf-8").write(head + begin + "\n" + section + end + tail)
    else:
        print(section)


def guide_section(rows, n_views, n_profile):
    total = len(rows)
    ins = [r for r in rows if r[3] == "in"]
    in_ported = [r for r in ins if r[6] == "yes"]
    in_missing = sorted((r for r in ins if r[6] == "no"), key=lambda r: (-r[4], r[0], r[1]))
    deferred = [r for r in rows if r[3] == "deferred"]
    def_ported = [r for r in deferred if r[6] == "yes"]
    lines = [
        f"Generated by `parity/views-plugins/plugin_scope.py` (`--write`) into this section and",
        "`modules/views/tests/fixtures/plugin_scope.tsv`; the test `plugins::tests::scope_list_matches_ported`",
        "fails when `PORTED` and the list disagree. Do not edit by hand.",
        "",
        f"- Declared plugin IDs: {total}. In scope: {len(ins)} (ported {len(in_ported)}, missing {len(in_missing)}).",
        f"  Deferred: {len(deferred)} (of them already ported: {len(def_ported)}).",
        f"- Sources: the {n_views} shipped views ({n_views - n_profile} of core modules, {n_profile} of the profiles; the recipes ship none,",
        "  they import module views), the default wizards of the Views UI (`node`; `users` on a site",
        "  without node, `ViewAddForm`) with every display they offer (page, block, feed; REST export with rest),",
        "  and the `standard` join. Uses = config items (or wizard lines) that name the plugin.",
        "",
        "### In scope, missing (most used first)",
        "",
        "| Type | ID | Module | Uses | Sources |",
        "|---|---|---|---|---|",
    ]
    for r in in_missing:
        lines.append(f"| {r[0]} | `{r[1]}` | {r[2]} | {r[4]} | {r[5]} |")
    if not in_missing:
        lines.append("| none | | | | |")
    lines += ["", "### In scope, ported", "", "| Type | IDs |", "|---|---|"]
    for t in sorted({r[0] for r in in_ported}):
        ids = ", ".join(f"`{r[1]}`" for r in in_ported if r[0] == t)
        lines.append(f"| {t} | {ids} |")
    lines += ["", "### Deferred (a view that uses one answers 501)", "", "| Type | Not ported | Ported anyway |", "|---|---|---|"]
    for t in sorted({r[0] for r in deferred}):
        no = ", ".join(f"`{r[1]}`" for r in deferred if r[0] == t and r[6] == "no") or "none"
        yes = ", ".join(f"`{r[1]}`" for r in deferred if r[0] == t and r[6] == "yes") or "none"
        lines.append(f"| {t} | {no} | {yes} |")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    main()
