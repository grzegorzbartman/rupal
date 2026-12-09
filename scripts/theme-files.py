#!/usr/bin/env python3
"""Rewrites the FILES list of each Rupal theme crate (themes/*/src/lib.rs) from
the files below themes/<theme>/files/. Run after adding
or removing a theme file; crates/rupal-template tests check the list."""
import os, re, subprocess, sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "themes")
for theme in sorted(os.listdir(root)):
    lib = os.path.join(root, theme, "src", "lib.rs")
    base = os.path.join(root, theme, "files")
    if not os.path.isfile(lib):
        continue
    files = []
    for d, _, names in os.walk(base):
        for n in names:
            files.append(os.path.relpath(os.path.join(d, n), base).replace(os.sep, "/"))
    files.sort()
    body = "".join(
        f'    ("{f}", include_bytes!("../files/{f}")),\n' for f in files
    )
    text = open(lib).read()
    new = re.sub(
        r"(pub static FILES: &\[\(&str, &\[u8\]\)\] = &\[\n).*?(\];)",
        lambda m: m.group(1) + body + m.group(2),
        text,
        flags=re.S,
    )
    if new != text:
        open(lib, "w").write(new)
        # rustfmt wraps the entries longer than 100 columns.
        subprocess.run(["rustfmt", "--edition", "2024", lib], check=True)
        print(f"{theme}: {len(files)} files")
