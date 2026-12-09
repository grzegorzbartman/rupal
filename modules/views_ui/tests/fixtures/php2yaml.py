"""Transcribes `$form[...] = [...];` statements of a PHP method into the YAML of
modules/views_ui/src/form_tpl.rs. Unknown expressions become
{$php: "..."} for a manual fix; handler_options.yml was started this way (now src/data/handler_options.rs).

  php2yaml.py <file.php> <start marker> <end marker> [name]
"""
import json
import re
import sys

path, start, end = sys.argv[1:4]
name = sys.argv[4] if len(sys.argv) > 4 else "tpl"
src = open(path).read()
i = src.index(start)
j = src.index(end, i + len(start))
body = src[i:j]
body = re.sub(r"(?m)^\s*//.*$", "", body)

TOK = re.compile(r"""\s*(?:(?P<s1>'(?:[^'\\]|\\.)*')|(?P<s2>"(?:[^"\\]|\\.)*")|(?P<num>-?\d+(?:\.\d+)?)|(?P<op>=>|\[|\]|\(|\)|,|\.|;|=|!|\|\||&&|->|::|\?\?|\?|:)|(?P<id>\$?[A-Za-z_][A-Za-z0-9_\\]*))""", re.S)


def tokens(s):
    pos = 0
    out = []
    while pos < len(s):
        m = TOK.match(s, pos)
        if not m or m.end() == pos:
            if s[pos:].strip() == "":
                break
            out.append(("raw", s[pos]))
            pos += 1
            continue
        pos = m.end()
        for k in ("s1", "s2", "num", "op", "id"):
            if m.group(k) is not None:
                out.append((k, m.group(k)))
                break
    return out


def unq(tok):
    k, v = tok
    if k == "s1":
        return v[1:-1].replace("\\'", "'").replace("\\\\", "\\")
    return json.loads(v.replace("\\$", "$")) if "\\u" not in v else v[1:-1]


class P:
    def __init__(self, toks):
        self.t = toks
        self.i = 0

    def peek(self, n=0):
        return self.t[self.i + n] if self.i + n < len(self.t) else (None, None)

    def next(self):
        tok = self.peek()
        self.i += 1
        return tok

    def expect(self, v):
        tok = self.next()
        if tok[1] != v:
            raise ValueError("expected %r got %r at %d" % (v, tok, self.i))

    def source_until(self, stops):
        depth = 0
        parts = []
        while True:
            k, v = self.peek()
            if k is None:
                break
            if depth == 0 and v in stops:
                break
            if v in ("[", "("):
                depth += 1
            if v in ("]", ")"):
                depth -= 1
            parts.append(v)
            self.next()
        return " ".join(parts)

    def value(self, stops=(",", "]", ";")):
        start = self.i
        try:
            v = self.expr()
            if self.peek()[1] in stops:
                return v
        except ValueError:
            pass
        self.i = start
        return {"$php": self.source_until(stops)}

    def expr(self):
        parts = [self.atom()]
        while self.peek()[1] == ".":
            self.next()
            parts.append(self.atom())
        if len(parts) == 1:
            return parts[0]
        return {"$concat": parts}

    def atom(self):
        k, v = self.peek()
        if k in ("s1", "s2"):
            self.next()
            return unq((k, v))
        if k == "num":
            self.next()
            return float(v) if "." in v else int(v)
        if v == "[":
            return self.array()
        if v in ("TRUE", "FALSE", "NULL"):
            self.next()
            return {"TRUE": True, "FALSE": False, "NULL": None}[v]
        if v == "$this" and self.peek(1)[1] == "->" and self.peek(2)[1] == "t" and self.peek(3)[1] == "(":
            self.i += 4
            text = self.expr()
            out = {"$t": text}
            if self.peek()[1] == ",":
                self.next()
                out["$args"] = self.array()
            self.expect(")")
            return out
        if v == "$this" and self.peek(1)[1] == "->" and self.peek(2)[1] == "options":
            self.i += 3
            path = ["opt"]
            while self.peek()[1] == "[":
                self.next()
                path.append(str(self.atom()))
                self.expect("]")
            return {"$v": ".".join(path)}
        raise ValueError("atom %r" % (v,))

    def array(self):
        self.expect("[")
        out = {}
        idx = 0
        lst = True
        while self.peek()[1] != "]":
            start = self.i
            k = self.value(stops=("=>", ",", "]"))
            if self.peek()[1] == "=>":
                self.next()
                v = self.value(stops=(",", "]"))
                lst = False
                out[k if not isinstance(k, dict) else json.dumps(k)] = v
            else:
                out[idx] = k
                idx += 1
            if self.peek()[1] == ",":
                self.next()
        self.expect("]")
        if lst and out:
            return [out[i] for i in range(idx)]
        return out


def ykey(k):
    if isinstance(k, int):
        return str(k)
    if re.match(r"^[A-Za-z_][A-Za-z0-9_]*$", k) and k not in ("true", "false", "null", "yes", "no", "on", "off"):
        return k
    return "'" + k.replace("'", "''") + "'"


def yval(v, ind):
    if isinstance(v, bool):
        return " true" if v else " false"
    if v is None:
        return " null"
    if isinstance(v, (int, float)):
        return " " + str(v)
    if isinstance(v, str):
        return " " + json.dumps(v, ensure_ascii=False)
    if isinstance(v, list):
        if not v:
            return " []"
        return "".join("\n" + " " * ind + "-" + yval(x, ind + 2).replace("\n" + " " * (ind + 2), "\n" + " " * (ind + 2), 1) for x in v)
    if isinstance(v, dict):
        if not v:
            return " {}"
        if set(v) <= {"$t", "$args", "$v", "$php", "$concat"} and len(json.dumps(v)) < 150:
            return " " + json.dumps(v, ensure_ascii=False)
        return "".join("\n" + " " * ind + ykey(k) + ":" + yval(x, ind + 2) for k, x in v.items())
    return " " + json.dumps(str(v))


form = {}
order = []
p = P(tokens(body))
while p.peek()[0] is not None:
    k, v = p.peek()
    if v == "$form" and p.peek(1)[1] == "[":
        p.next()
        path = []
        while p.peek()[1] == "[":
            p.next()
            path.append(p.atom())
            p.expect("]")
        if p.peek()[1] == "=":
            p.next()
            val = p.value(stops=(";",))
            node = form
            for seg in path[:-1]:
                node = node.setdefault(seg, {})
            node[path[-1]] = val
            continue
    p.next()

print(name + ":" + yval(form, 2))
