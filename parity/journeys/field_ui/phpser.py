"""A small PHP `unserialize()` for journey dumps (arrays, scalars, objects).

Objects become {"__class": name, <property>: value}; protected and private
property names lose their "\\0*\\0" / "\\0Class\\0" prefix.
"""


class _P:
    def __init__(self, data):
        self.d = data
        self.i = 0

    def until(self, ch):
        j = self.d.index(ch, self.i)
        s = self.d[self.i:j]
        self.i = j + 1
        return s

    def value(self):
        t = self.d[self.i:self.i + 1]
        if t == b"N":
            self.i += 2
            return None
        self.i += 2
        if t == b"b":
            return self.until(b";") == b"1"
        if t == b"i":
            return int(self.until(b";"))
        if t == b"d":
            s = self.until(b";").decode()
            try:
                return float(s)
            except ValueError:
                return s
        if t == b"s":
            n = int(self.until(b":"))
            s = self.d[self.i + 1:self.i + 1 + n]
            self.i += n + 3
            return s.decode("utf-8", "replace")
        if t == b"a":
            n = int(self.until(b":"))
            self.i += 1
            out = {}
            for _ in range(n):
                k = self.value()
                out[str(k)] = self.value()
            self.i += 1
            return out
        if t == b"O":
            ln = int(self.until(b":"))
            cls = self.d[self.i + 1:self.i + 1 + ln].decode()
            self.i += ln + 3
            n = int(self.until(b":"))
            self.i += 1
            out = {"__class": cls}
            for _ in range(n):
                k = str(self.value())
                if k.startswith("\0"):
                    k = k.split("\0", 2)[2]
                out[k] = self.value()
            self.i += 1
            return out
        if t in (b"r", b"R"):
            return "__ref" + self.until(b";").decode()
        raise ValueError("unsupported %r at %d" % (t, self.i))


def unserialize(data):
    if isinstance(data, str):
        data = data.encode()
    return _P(data).value()
