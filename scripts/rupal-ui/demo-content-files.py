#!/usr/bin/env python3
"""Rewrites modules/demo_umami/src/content_files.rs from the files below
modules/demo_umami/content/. Run after adding
or removing a demo content file; the crate's tests check the list."""
import os
import subprocess

here = os.path.dirname(os.path.abspath(__file__))
crate = os.path.join(here, "..", "..", "modules", "demo_umami")
base = os.path.join(crate, "content")
files = []
for d, _, names in os.walk(base):
    for n in names:
        files.append(os.path.relpath(os.path.join(d, n), base).replace(os.sep, "/"))
files.sort()
out = os.path.join(crate, "src", "content_files.rs")
with open(out, "w") as fh:
    fh.write("//! The embedded demo content (written by `scripts/rupal-ui/demo-content-files.py`).\n\n")
    fh.write("/// Path below `content/` => bytes.\n")
    fh.write("pub(crate) static FILES: &[(&str, &[u8])] = &[\n")
    for f in files:
        fh.write(f'    ("{f}", include_bytes!("../content/{f}")),\n')
    fh.write("];\n")
subprocess.run(["rustfmt", "--edition", "2024", out], check=True)
print(f"demo_umami: {len(files)} content files")
