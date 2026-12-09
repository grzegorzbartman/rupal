#!/usr/bin/env python3
"""Compare the rows of a `drush locale:import` and a `rupal locale:import`
. Input: two files of `parity/locale/db.sh rows`.

The configuration part of the import (drush's
`locale_config_batch_update_components()` and the refresh step: a source
string with a `configuration` location for each translatable string of the
shipped config, the `language.*` config collections) is ported.
Every row is compared:

  locales_target     every row
  locales_source     every row (lid, source, context, version)
  locales_location   every row (the configuration rows and the others
                     reported apart)
  config             the rows of the `language.*` collections
  state              every locale key and system.javascript_parsed
  watchdog (locale)  every row (the configuration-step messages counted)
Usage: compare_rows.py php-rows.txt rupal-rows.txt
"""
import sys


def sections(path):
    out, cur = {}, None
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("## "):
            cur = line[3:]
            out[cur] = []
        elif cur is not None:
            out[cur].append(line)
    return out


CONFIG_MESSAGES = tuple(
    m.encode().hex().upper()
    for m in (
        "The configuration was successfully updated.",
        "No configuration objects have been updated.",
    )
)


def main():
    php, rup = sections(sys.argv[1]), sections(sys.argv[2])
    ok = True
    config_lids = {
        int(l.split("\t")[1])
        for l in php["locales_location"]
        if l.split("\t")[2] == "configuration"
    }

    def report(name, equal, total, note=""):
        nonlocal ok
        ok &= equal == total
        print(f"{name}: {equal}/{total} equal{note}")

    t_php, t_rup = php["locales_target"], rup["locales_target"]
    report("locales_target", len(set(t_php) & set(t_rup)), max(len(t_php), len(t_rup)))

    s_php = {int(l.split("\t")[0]): l for l in php["locales_source"]}
    s_rup = {int(l.split("\t")[0]): l for l in rup["locales_source"]}
    both = sorted(set(s_php) & set(s_rup))
    equal = sum(1 for k in both if s_php[k] == s_rup[k])
    version_only = [
        k
        for k in both
        if s_php[k] != s_rup[k]
        and s_php[k].rsplit("\t", 1)[0] == s_rup[k].rsplit("\t", 1)[0]
        and k in config_lids
    ]
    php_only = sorted(set(s_php) - set(s_rup))
    rup_only = sorted(set(s_rup) - set(s_php))
    report(
        "locales_source",
        equal,
        max(len(s_php), len(s_rup)),
        f" ({len(version_only)} differ only in version; PHP-only {len(php_only)}, Rupal-only {len(rup_only)})",
    )

    for kind in ("configuration", "other"):
        sel = (lambda l: "\tconfiguration\t" in l) if kind == "configuration" else (lambda l: "\tconfiguration\t" not in l)
        l_php = [l for l in php["locales_location"] if sel(l)]
        l_rup = [l for l in rup["locales_location"] if sel(l)]
        report(f"locales_location ({kind})", len(set(l_php) & set(l_rup)), max(len(l_php), len(l_rup)))

    report("state", len(set(php["state"]) & set(rup["state"])), max(len(php["state"]), len(rup["state"])))

    def is_config(line):
        return any(line.split("\t")[2].startswith(m) for m in CONFIG_MESSAGES)

    w_php = php["watchdog (locale)"]
    w_rup = rup["watchdog (locale)"]
    n_config = sum(1 for l in w_php if is_config(l))
    report(
        "watchdog (locale)",
        sum(1 for a, b in zip(w_php, w_rup) if a == b),
        max(len(w_php), len(w_rup)),
        f" ({n_config} configuration-step messages)",
    )
    for i in range(max(len(w_php), len(w_rup))):
        a = w_php[i] if i < len(w_php) else ""
        b = w_rup[i] if i < len(w_rup) else ""
        if a != b:
            msg = bytes.fromhex(a.split("\t")[2]).decode() if a else "-"
            msg_r = bytes.fromhex(b.split("\t")[2]).decode() if b else "-"
            print(f"  row {i}: PHP {msg!r} | Rupal {msg_r!r}")

    c_php, c_rup = php["config (language collections)"], rup["config (language collections)"]
    report("config (language collections)", len(set(c_php) & set(c_rup)), max(len(c_php), len(c_rup)))
    for l in sorted(set(c_php) ^ set(c_rup)):
        side = "PHP" if l in c_php else "Rupal"
        print(f"  {side} only: {l.split(chr(9))[0]} {l.split(chr(9))[1]}")
    print("RESULT:", "equal" if ok else "DIFFERENT")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
