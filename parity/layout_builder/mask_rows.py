"""Masks the rows of run-ui.sh.

python3 -I parity/layout_builder/mask_rows.py <before.raw> <after.raw>

Hex columns (serialized sections, config data) are decoded; NUL bytes are printed as \\0.
Each UUID that is not in the start state is replaced by U<n>, numbered in order of
appearance, and the `updated` time of tempstore rows by T, so the rows of two runs with random UUIDs compare.
"""
import re
import sys

UUID = re.compile(rb"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
HEX = re.compile(r"^[0-9A-F]{16,}$")
UPDATED = re.compile(rb's:7:"updated";i:\d+;')
# MoveBlockForm::submitForm() stores the form's weight strings (`setWeight("1")`) in the
# tempstore; Rupal's SectionComponent keeps integers. Masked in tempstore rows only.
WEIGHT = re.compile(rb's:9:"\0\*\0weight";s:\d+:"(-?\d+)";')


def decode(line):
    cols = line.rstrip("\n").split("\t")
    out = []
    for c in cols:
        if HEX.match(c):
            out.append(bytes.fromhex(c))
        else:
            out.append(c.encode())
    return out


def main():
    before = open(sys.argv[1]).read().encode()
    known = set()
    for line in open(sys.argv[1]):
        for c in decode(line):
            known.update(UUID.findall(c))
    names = {}

    def mask(m):
        u = m.group(0)
        if u in known:
            return u
        if u not in names:
            names[u] = b"U%d" % (len(names) + 1)
        return names[u]

    del before
    for line in open(sys.argv[2]):
        cols = [UPDATED.sub(b's:7:"updated";i:T;', UUID.sub(mask, c)) for c in decode(line)]
        if cols[0] == b"tempstore":
            cols = [WEIGHT.sub(rb's:9:"\0*\0weight";i:\1;', c) for c in cols]
        cols = [c.replace(b"\0", b"\\0") for c in cols]
        sys.stdout.buffer.write(b"\t".join(cols) + b"\n")


if __name__ == "__main__":
    main()
