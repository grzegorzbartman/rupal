#!/usr/bin/env python3
"""Writes the icon block of themes/rupal_base/files/css/sidebar.css between
the markers `/* icons:start */` and `/* icons:end */`. Rupal's own icons, drawn for Rupal (no icon file of Drupal or of an
icon set): simple outline drawings on a 20x20 grid (16x16 for chevrons),
stroke 1.5, round caps and joins, used as CSS masks (the color is
`currentColor`). A menu link plugin ID `a.b_c` gets the class `r-icon--a-b-c`.

    scripts/rupal-ui/admin-icons.py [sidebar.css]
"""
import os
import sys

S = "fill='none' stroke='%23000' stroke-width='1.5' stroke-linecap='round' stroke-linejoin='round'"

ICONS = {
    # name: (viewBox size, body)
    "default": (20, "<circle cx='10' cy='10' r='7.25'/><circle cx='10' cy='10' r='2.25'/>"),
    "node-add-page": (20, "<circle cx='10' cy='10' r='7.25'/><path d='M10 6.75v6.5M6.75 10h6.5'/>"),
    "system-admin-content": (20, "<rect x='3' y='3.75' width='14' height='12.5' rx='1.5'/><path d='M6.5 7.75h7M6.5 10.25h7M6.5 12.75h4'/>"),
    "entity-block-content-collection": (20, "<rect x='3.25' y='3.25' width='5.5' height='5.5' rx='1'/><rect x='11.25' y='3.25' width='5.5' height='5.5' rx='1'/><rect x='3.25' y='11.25' width='5.5' height='5.5' rx='1'/><rect x='11.25' y='11.25' width='5.5' height='5.5' rx='1'/>"),
    "files": (20, "<path d='M6.75 2.75h5.5l3 3v9.5h-8.5z'/><path d='M12.25 2.75v3h3M4.75 5.25v12h8.5M9.25 10h3.5M9.25 12.5h3.5'/>"),
    "media": (20, "<rect x='2.75' y='3.75' width='14.5' height='12.5' rx='1.5'/><circle cx='7.25' cy='8' r='1.5'/><path d='m3 14.5 4.25-4 3 2.75 2.5-2.25 4.25 3.75'/>"),
    "comment": (20, "<path d='M3.25 4.75h13.5v9H9l-4 3v-3H3.25z'/>"),
    "standard-welcome": (20, "<path d='M3.5 5h11.25l2 2.25-2 2.25H3.5zM10 9.5v7.75M7.5 17.25h5M10 2.75V5'/>"),
    "system-admin-structure": (20, "<rect x='2.75' y='8.25' width='3.5' height='3.5' rx='.75'/><rect x='12.5' y='3' width='4.75' height='4.25' rx='.75'/><rect x='12.5' y='12.75' width='4.75' height='4.25' rx='.75'/><path d='M6.25 10h3.5M9.75 5.1v9.8M9.75 5.1h2.75M9.75 14.9h2.75'/>"),
    "system-themes-page": (20, "<path d='M3.25 16.75c0-2.1 1.3-3.6 3.2-3.6 1.35 0 2.3.95 2.3 2.15 0 1.45-1.2 2.45-3.05 2.45z'/><path d='m8.4 13.5 8.1-8.85a1.55 1.55 0 0 0-2.3-2.1l-7.95 8.95'/>"),
    "system-modules-list": (20, "<path d='M3.75 6.5h3.1a1.9 1.9 0 1 1 3.8 0h3.1v3.1a1.9 1.9 0 1 1 0 3.8v3.1h-3.1a1.9 1.9 0 1 0-3.8 0h-3.1v-3.1a1.9 1.9 0 1 0 0-3.8z'/>"),
    "system-admin-config": (20, "<path d='M5 2.75v4.25M5 10v7.25M10 2.75v8M10 14v3.25M15 2.75v2M15 8v9.25'/><circle cx='5' cy='8.5' r='1.5'/><circle cx='10' cy='12.5' r='1.5'/><circle cx='15' cy='6.5' r='1.5'/>"),
    "entity-user-collection": (20, "<circle cx='7.5' cy='7' r='3'/><path d='M2.5 16.75c.45-2.85 2.5-4.6 5-4.6s4.55 1.75 5 4.6M12.75 4.25a2.75 2.75 0 0 1 0 5.5M14.75 12.4c1.55.65 2.5 2.1 2.75 4.35'/>"),
    "system-admin-reports": (20, "<circle cx='10' cy='10' r='7.25'/><path d='M10 2.75V10l5.15 5.1M10 10 2.9 11.5'/>"),
    "help-main": (20, "<circle cx='10' cy='10' r='7.25'/><path d='M7.85 7.9a2.2 2.2 0 1 1 3.05 2.05c-.6.3-.9.8-.9 1.4v.4'/><circle cx='10' cy='14.1' r='.4'/>"),
    "announcements-feed-announcement": (20, "<path d='M3.25 8v4h2.5l7.75 4.25V3.75L5.75 8zM5.75 12l1.2 4.5h2.1L8.1 13.1M15.75 8.1a2.6 2.6 0 0 1 0 3.8'/>"),
    "user-page": (20, "<circle cx='10' cy='10' r='7.25'/><circle cx='10' cy='8.25' r='2.5'/><path d='M5.35 15.35c1-1.65 2.6-2.6 4.65-2.6s3.65.95 4.65 2.6'/>"),
    "menu": (20, "<path d='M3 5.5h14M3 10h14M3 14.5h14'/>"),
    "close": (20, "<path d='m5 5 10 10M15 5 5 15'/>"),
    "chevron-right": (16, "<path d='m5.75 2.25 5.75 5.75-5.75 5.75'/>"),
    "chevron-left": (16, "<path d='M10.25 2.25 4.5 8l5.75 5.75'/>"),
    "chevron-down": (16, "<path d='M2.25 5.75 8 11.5l5.75-5.75'/>"),
}

# Menu link plugin IDs (after `clean_class`) that share an icon.
ALIASES = {
    "node-add-page": ["navigation-create"],
    "system-admin-content": ["navigation-content"],
    "entity-block-content-collection": ["navigation-blocks"],
    "files": ["navigation-files", "view-files-page-1"],
    "media": ["navigation-media", "entity-media-collection"],
    "comment": ["comment-admin"],
}


def uri(size, body):
    svg = f"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {size} {size}' {S}>{body}</svg>"
    return "url(\"data:image/svg+xml," + svg.replace("<", "%3C").replace(">", "%3E") + "\")"


def block():
    lines = [":root {"]
    for name, (size, body) in ICONS.items():
        lines.append(f"  --r-icon-{name}: {uri(size, body)};")
    lines.append("}")
    for name in ICONS:
        sels = [f".r-icon--{name}"] + [f".r-icon--{a}" for a in ALIASES.get(name, [])]
        if name == "default":
            continue
        lines.append(f"{', '.join(sels)} {{ --r-icon: var(--r-icon-{name}); }}")
    return "\n".join(lines)


here = os.path.dirname(os.path.abspath(__file__))
path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "..", "themes", "rupal_base", "files", "css", "sidebar.css")
text = open(path).read()
start = text.index("/* icons:start */") + len("/* icons:start */")
end = text.index("/* icons:end */")
text = text[:start] + "\n" + block() + "\n" + text[end:]
open(path, "w").write(text)
print("icons:", len(ICONS))
