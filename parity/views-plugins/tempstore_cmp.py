import re, sys
d = sys.argv[1]
pat = re.compile(rb'O:48:"Drupal\\Core\\StringTranslation\\TranslatableMarkup":3:\{s:9:"\x00\*\x00string";(s:\d+:"[^"]*";)s:12:"\x00\*\x00arguments";a:0:\{\}s:10:"\x00\*\x00options";a:0:\{\}\}')
def norm(b):
    b = pat.sub(rb'\1', b)
    b = re.sub(rb'i:\d{10}', b'i:T', b)
    b = re.sub(rb's:36:"[0-9a-f-]{36}"', b'UUID', b)
    b = re.sub(rb's:17:"stringTranslation";(O:\d+:"[^"]+":\d+:\{.*?\}|N;)', b'ST', b, flags=re.S)
    k = b.rfind(b"stringTranslation\";")
    return b[:k] if k >= 0 else b
for n in range(1, 30):
    try:
        a = open(f"{d}/php-{n}.tempstore", "rb").read()
        b = open(f"{d}/rupal-{n}.tempstore", "rb").read()
    except FileNotFoundError:
        continue
    na, nb = norm(a), norm(b)
    print(n, "equal after the markup mask" if na == nb else "DIFFER", len(a), len(b), len(pat.findall(a)))
    if na != nb:
        i = next(i for i in range(min(len(na), len(nb))) if na[i] != nb[i])
        print(na[i-100:i+150]); print(nb[i-100:i+150])
