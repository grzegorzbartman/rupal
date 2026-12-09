"""Writes the golden fixture of the Field UI plugin settings forms.

python3 -I -B plugins.py <plugins.php output> <fixture>

The time zone lists of the `#options` (`TimeZoneFormHelper::getOptionsListByRegion()`, about 400
entries) are replaced by `{"$tz": true}` (the test does the same with Rupal's list); everything
else is kept as `plugins.php` printed it.
"""
import json
import sys


def compact(v):
    if isinstance(v, dict):
        if "$a" in v:
            items = v["$a"]
            # An `#options` array of a time zone select: the region groups.
            if any(k in ("Africa", "America", "Europe") and isinstance(x, dict) and "$a" in x
                   for k, x in items):
                kept = [[k, x] for k, x in items if not (isinstance(x, dict) and "$a" in x)]
                return {"$a": kept + [["$tz", True]]}
            return {"$a": [[k, compact(x)] for k, x in items]}
        return {k: compact(x) for k, x in v.items()}
    if isinstance(v, list):
        return [compact(x) for x in v]
    return v


def main():
    with open(sys.argv[1]) as f:
        data = json.load(f)
    with open(sys.argv[2], "w") as f:
        json.dump(compact(data), f, ensure_ascii=False, separators=(",", ":"))
        f.write("\n")


if __name__ == "__main__":
    main()
