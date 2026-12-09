#!/usr/bin/env python3
"""Generate the hook_theme() registrations of the module crates ONCE.

Usage (from the repository root, with tmp/drupal = Drupal 12.0.0-rc1):

    python3 -I crates/rupal-theme/tests/fixtures/gen_hook_theme.py . [path/to/drupal]

Reads `crates/rupal-theme/tests/fixtures/registry.json` (the inputs PHP gave
`Registry::build()`: hook_theme() of each module, module preprocess
implementations, the theme hook lists) and writes Rust registrations
:

- `crates/rupal-theme/src/hook_theme/core.rs`: `ThemeCommonElements::
  commonElements()` (the "core" bundle; system's hook_theme() merges it).
- `modules/<name>/src/hook_theme.rs` for the module crates that exist.
- `crates/rupal-theme/src/hook_theme/recorded.rs`: stand-ins for modules
  without a crate, and the themes default_admin and stark.

The generated files are source code from then on: the module crates own
them. Run the script again only to start over; it overwrites the files.
Only the hook_theme() definitions and the names of the implemented preprocess
hooks are generated; the registry test then checks that the registry Rust
builds from them (template discovery, preprocess lists, base hooks,
suggestion completion) equals PHP.
"""

import json
import os
import re
import sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else "."
FIXTURE = os.path.join(ROOT, "crates/rupal-theme/tests/fixtures/registry.json")
DRUPAL = sys.argv[2] if len(sys.argv) > 2 else os.path.join(ROOT, "tmp/drupal")
COMMON_PHP = os.path.join(DRUPAL, "core/lib/Drupal/Core/Theme/ThemeCommonElements.php")

# Module crates that exist (modules/<name>); the others are recorded stand-ins.
CRATES = ["block", "filter", "image", "link", "node", "system", "user"]

PROPS = {
    "variables": "variables",
    "render element": "render_element",
    "template": "template",
    "path": "path",
    "base hook": "base_hook",
    "file": "file",
    "pattern": "pattern",
    "initial preprocess": "initial_preprocess",
}


def rust_str(s):
    out = '"'
    for ch in s:
        if ch == "\\":
            out += "\\\\"
        elif ch == '"':
            out += '\\"'
        elif ch == "\n":
            out += "\\n"
        else:
            out += ch
    return out + '"'


def value(v):
    if v is None:
        return "Value::Null"
    if isinstance(v, bool):
        return "Value::Bool(true)" if v else "Value::Bool(false)"
    if isinstance(v, int):
        return f"Value::Int({v})"
    if isinstance(v, float):
        return f"Value::Float({v!r})"
    if isinstance(v, str):
        return f"Value::str({rust_str(v)})"
    if isinstance(v, dict):
        if not v:
            return "empty()"
        items = ", ".join(f"({rust_str(k)}, {value(x)})" for k, x in v.items())
        return f"map([{items}])"
    if isinstance(v, list):
        if not v:
            return "empty()"
        return "list([" + ", ".join(value(x) for x in v) + "])"
    raise ValueError(v)


def hook_def(name, info, indent):
    pad = " " * indent
    lines = [f"{pad}ThemeHookDef::new({rust_str(name)})"]
    for key, v in info.items():
        method = PROPS[key]
        if key == "variables":
            if not v:
                lines.append(f"{pad}    .variables([])")
            else:
                inner = "\n".join(
                    f"{pad}        ({rust_str(k)}, {value(x)})," for k, x in v.items()
                )
                lines.append(f"{pad}    .variables([\n{inner}\n{pad}    ])")
        else:
            lines.append(f"{pad}    .{method}({rust_str(v)})")
    return "\n".join(lines)


def hooks_fn(name, doc, hooks, indent=4):
    if not hooks:
        return f"/// {doc}\npub fn {name}() -> Vec<ThemeHookDef> {{\n    Vec::new()\n}}\n"
    defs = ",\n".join(hook_def(h, info, indent + 4) for h, info in hooks.items())
    return f"/// {doc}\npub fn {name}() -> Vec<ThemeHookDef> {{\n    vec![\n{defs},\n    ]\n}}\n"


def common_keys():
    src = open(COMMON_PHP).read()
    body = src[src.index("function commonElements"):]
    return re.findall(r"^      '([a-z0-9_]+)' => \[", body, re.M)


def preprocess_of(data, module):
    return [h for h, mods in data["module_preprocess"].items() if module in mods]


def helpers(names, body):
    """The `use super::{...}` list: the names and the value helpers the body calls."""
    used = list(names) + [h for h in ("empty", "list", "map") if re.search(rf"\b{h}\(", body)]
    return "use super::{" + ", ".join(used) + "};\n\n"


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    print("wrote", path)


HEADER = (
    "// hook_theme() registration. Generated once from the PHP\n"
    "// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;\n"
    "// edit it by hand from now on.\n"
)


def main():
    data = json.load(open(FIXTURE))
    modules = {m["module"]: m for m in data["modules"]}
    common = common_keys()
    system = modules["system"]["hooks"]
    for k in common:
        assert k in system, k
    common_hooks = {k: system[k] for k in common}
    # array_merge(common, system own): the common keys come first.
    assert list(system)[: len(common)] == common
    own = {k: v for k, v in system.items() if k not in common_hooks}

    write(
        os.path.join(ROOT, "crates/rupal-theme/src/hook_theme/core.rs"),
        HEADER
        + "\n//! `ThemeCommonElements::commonElements()`: the theme hooks of\n"
        "//! `core/lib/Drupal/Core/Theme` (system's `hook_theme()` returns them first).\n\n"
        "use rupal_php_compat::Value;\n\n"
        + helpers(["ThemeHookDef"], hooks_fn("common_elements", "", common_hooks))
        + hooks_fn("common_elements", "`ThemeCommonElements::commonElements()`.", common_hooks),
    )

    for name in CRATES:
        if name == "system":
            hooks = own
            hook_fn = hooks_fn(
                "own_hooks",
                "The hooks of `SystemThemeHooks::theme()` after the common elements.",
                hooks,
            )
            hooks_expr = (
                "        hooks: rupal_theme::hook_theme::core::common_elements()\n"
                "            .into_iter()\n"
                "            .chain(own_hooks())\n"
                "            .collect(),\n"
            )
        else:
            hooks = modules.get(name, {}).get("hooks", {})
            hook_fn = hooks_fn("hook_theme", f"`hook_theme()` of the {name} module.", hooks)
            hooks_expr = "        hooks: hook_theme(),\n"
        pre = preprocess_of(data, name)
        pre_expr = ", ".join(rust_str(p) + ".into()" for p in pre)
        uses = "use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef"
        body_text = hook_fn
        for helper in ("empty", "list", "map"):
            if re.search(rf"\b{helper}\(", body_text):
                uses += f", {helper}"
        uses += "};\n"
        needs_value = "Value::" in body_text
        text = (
            HEADER
            + f"\n//! The theme registry data of the {name} module: `hook_theme()` and the\n"
            "//! preprocess hooks it implements.\n\n"
            + ("use rupal_php_compat::Value;\n" if needs_value else "")
            + uses
            + "\n"
            + f"rupal_theme::register_extension_theme!(module \"{name}\", registration);\n\n"
            + f"/// What the {name} module adds to the theme registry.\n"
            + "pub fn registration() -> ExtensionTheme {\n"
            + "    ExtensionTheme {\n"
            + hooks_expr
            + f"        preprocess: vec![{pre_expr}],\n"
            + "        registry_alter: None,\n"
            + "    }\n"
            + "}\n\n"
            + body_text
        )
        write(os.path.join(ROOT, f"modules/{name}/src/hook_theme.rs"), text)

    # Stand-ins: modules without a crate (hook_theme() or preprocess hooks).
    names = []
    for m in data["modules"]:
        if m["module"] not in CRATES:
            names.append(m["module"])
    for hook, mods in data["module_preprocess"].items():
        for m in mods:
            if m not in CRATES and m not in names:
                names.append(m)
    alters = data["registry_alter"]["modules"]
    for m in alters:
        if m not in names:
            names.append(m)
    parts = []
    regs = []
    for name in names:
        hooks = modules.get(name, {}).get("hooks", {})
        fn = name + "_hooks"
        parts.append(hooks_fn(fn, f"`hook_theme()` of the {name} module.", hooks))
        pre = ", ".join(rust_str(p) + ".into()" for p in preprocess_of(data, name))
        alter = (
            f"Some(crate::registry::core_alters::{name})" if name in alters else "None"
        )
        parts.append(
            f"/// The {name} module (stand-in until the module has a crate).\n"
            f"pub fn {name}() -> ExtensionTheme {{\n"
            f"    ExtensionTheme {{\n        hooks: {fn}(),\n"
            f"        preprocess: vec![{pre}],\n        registry_alter: {alter},\n    }}\n}}\n"
        )
        regs.append(f'crate::register_extension_theme!(module "{name}", {name});')
    for theme in ["default_admin", "stark"]:
        t = data["themes"][theme]
        implements = [
            h for h in data["theme_hook_list"].get(theme, {}) if h.startswith("preprocess")
        ]
        pre = ", ".join(rust_str(p) + ".into()" for p in implements)
        alter = (
            f"Some(crate::registry::core_alters::{theme})" if theme == "default_admin" else "None"
        )
        fn = theme + "_hooks"
        parts.append(hooks_fn(fn, f"`hook_theme()` of the {theme} theme.", t["theme_hooks"]))
        parts.append(
            f"/// The {theme} theme.\n"
            f"pub fn {theme}() -> ExtensionTheme {{\n"
            f"    ExtensionTheme {{\n        hooks: {fn}(),\n"
            f"        preprocess: vec![{pre}],\n        registry_alter: {alter},\n    }}\n}}\n"
        )
        regs.append(f'crate::register_extension_theme!(theme "{theme}", {theme});')
    text = (
        HEADER
        + "\n//! Stand-ins: the theme registry data of modules that have no crate yet\n"
        "//! and of the core themes. When a module gets a crate, move its part to\n"
        "//! `modules/<name>/src/hook_theme.rs` (two registrations of one\n"
        "//! extension fail the registry build).\n\n"
        "#![allow(clippy::too_many_lines)]\n\n"
        "use rupal_php_compat::Value;\n\n"
        + helpers(["ExtensionTheme", "ThemeHookDef"], "\n".join(parts))
        + "\n".join(regs)
        + "\n\n"
        + "\n".join(parts)
    )
    write(os.path.join(ROOT, "crates/rupal-theme/src/hook_theme/recorded.rs"), text)


main()
