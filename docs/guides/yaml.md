# YAML: Drupal-compatible decode and encode

Crate: `rupal-yaml`. PHP source: `Drupal\Component\Serialization\Yaml` (Drupal 12.0.0-rc1),
which uses Symfony YAML **8.2.0-RC1** (`vendor/symfony/yaml`: `Dumper.php`, `Inline.php`,
`Escaper.php`, `Parser.php`, `Unescaper.php`). (config export must be byte-identical).

## API

```rust
let value: rupal_yaml::Value = rupal_yaml::decode(bytes)?;   // Yaml::decode()
let text: String = rupal_yaml::encode(&value)?;              // Yaml::encode()
```

- The data model is the PHP value model of `rupal-php-compat` (`Value`, `PhpArray`, `ArrayKey`).
  YAML config and PHP-serialized config (`config` table) are the same Rust type.
- `decode` gives the same PHP value as Symfony: same types (int / float / string / bool / null),
  same key types (`1:` is an int key, `'01':` a string key) and the same key order.
- `encode` output is byte-identical to PHP `Yaml::encode()`.
- A custom tag (`!foo bar`) decodes to a `Symfony\Component\Yaml\Tag\TaggedValue` object
  (`rupal_yaml::tagged()`, `rupal_yaml::as_tagged()`), the value that PHP `serialize()` would write.
- Errors: `YamlError { message, line, kind }`. Messages are the Symfony messages where the check
  is the same. Rust fails where PHP fails (tested on 28 invalid documents and 8 failing core test files).

## Pass counts (golden fixtures from PHP, `crates/rupal-yaml/tests/fixtures/`)

| Set | What is compared | Pass |
|---|---|---|
| `cex-mysql/` (config:export of `~/rupal-ref`, MySQL, standard) | decode = PHP decode; encode(decode(file)) = file bytes | 126/126 |
| `cex-postgres/` (config:export of `~/rupal-ref-postgres`) | same | 118/118 |
| `core-yml.json.gz`: all non-test `core/**/*.yml` | decode = PHP decode; encode = PHP encode of that value | 984/984 |
| `core-tests-yml.json.gz`: all test `core/**/tests/**/*.yml` | same, errors where PHP errors | 1909/1909 |
| `tricky.json`: tricky strings, keys, ints, floats, nested empty arrays | encode = PHP encode; decode(PHP output) = PHP decode | 611/611 |
| `random.json.gz`: 3000 seeded random nested values | same | 3000/3000 |
| `docs.json`: 149 YAML documents for parser edge cases | decode = PHP decode, or error where PHP errors | 148/148 (+1 known: `!php/const`) |
| `mutations.json.gz`: 5934 seeded random edits of those documents and 3 core config files | same | 5928/5928 (+6 known) |
| ad hoc, not committed: `mutations 60000 7` | same | 59332/59332 (+60 known) |
| ad hoc, not committed: `mutations 40000 99 all` (seeds: all non-test core YAML files) | same | 39927/39927 (+3 known) |
| ad hoc, not committed: `random 20000 5` | as `random.json.gz` | 20000/20000 |
| `tests/robustness.rs`: 20000 mutated inputs, 100000-deep flow nesting, 2000-deep blocks | no panic, no stack overflow | pass |

About 2100 of the committed mutations are invalid YAML: Rust must fail on exactly those.
The differential mutation runs found 8 differences that the real files did not show (root
anchor removal, short `\x`/`\u`/`\U` escapes, timelib date rules, the `%YAML` directive form,
tag-only keys, the PHP-falsy rest `"0"`, custom tags in the multi-line fallback, float keys);
all are fixed.

Run a bigger ad hoc set: copy `generate.php` to the DDEV project (see `generate.sh`), run
`ddev exec php rupal-spikes/yaml/generate.php mutations <out.json> <count> <seed> [all]` or
`... random <out.json> <count> <seed>`, then
`RUPAL_YAML_EXTRA_DOCS=<out.json>` or `RUPAL_YAML_EXTRA_VALUES=<out.json>`
`cargo test --release -p rupal-yaml --test fixtures extra`.

"decode = PHP decode" compares PHP `serialize(Yaml::decode($raw))` with
`rupal_php_compat::serialize(&rupal_yaml::decode(raw)?)`. `serialize()` keeps every type, key type
and the key order; JSON does not.

The core sets read the inputs from `tmp/drupal/core` (or `$RUPAL_DRUPAL_ROOT/core`). Without
the Drupal tree, these two tests print `SKIP` and pass. Regenerate all fixtures with
`crates/rupal-yaml/tests/fixtures/generate.sh --with-tests` (as root; DDEV sites must run).

## Encode rules (Symfony `Dumper` with indentation 2, `$inline = PHP_INT_MAX`)

- Flags: `DUMP_EXCEPTION_ON_INVALID_TYPE | DUMP_MULTI_LINE_LITERAL_BLOCK`. Objects (except
  `TaggedValue`), enums and references are an error.
- A non-empty array is a block. An empty array is inline `{}` (Symfony 8.2; older Symfony
  wrote `{  }`, see "Differences found").
- List or map: keys exactly `0, 1, 2, ...` in order make a list (`Inline::isHash()`).
  A list item that is a non-empty array is written as `-` and the array on the next lines,
  indented by 2. A map value that is a non-empty array is written as `key:` and the array
  indented by 2.
- Multi-line strings (contain `\n`, valid UTF-8, no control characters except `\t` and `\n`,
  no U+0085/U+2028/U+2029) are literal blocks `|`. Chomping: `|-` without a final newline,
  `|` with one, `|+` with two or more (or the string `"\n"`). Indentation indicator `|2` when
  the first non-empty line starts with a space. Empty lines are written without indentation.
- Strings, in this order (`Inline::dump()`):
  1. PHP `is_numeric()` and no `\f\n\r\t\v` → single quotes (`'1'`, `'1.5'`, `'1e3'`, `' 1'`).
  2. `''` for the empty string.
  3. Not UTF-8, or a byte in `\x01-\x06`, `\x0e-\x1a`, `\x1c-\x1f` → `!!binary <base64>`
     (Drupal uses this for the plural separator `\x03` in views config).
  4. A control character, `\x7f`, U+0085, U+00A0, U+2028, U+2029 → double quotes with escapes
     (`\0 \a \b \t \n \v \f \r \e \N \_ \L \P`, others `\xNN` in lower case).
  5. `Escaper::requiresSingleQuoting()`: the words `null ~ true false y n yes no on off .inf .nan ...`
     (any case), or any of `\s ' " : { } [ ] , & * # ?` (Unicode white space), or a first
     character in `- ? | < > = ! % @` `` ` `` or a Unicode space separator or U+FEFF →
     single quotes (`''` for `'`). If the string has a `'`, double quotes are used when shorter.
  6. Integer-like with `_` (`1_000`), `0o17`, `0x1F`, a timestamp (`2026-01-01`) → single quotes.
  7. Otherwise plain.
- Keys: int keys plain, string keys with the same string rules.
- Floats: PHP `(string) $float`, which uses `precision = 14` (not `serialize_precision`):
  `0.1`, `0.33333333333333` (1/3 loses digits!), `1.0E+15`, `1.0E-5`. A whole number without `E`
  gets `.0` (`1.0`, `-0.0`). `.Inf`, `-.Inf`, `.NaN`.

## Decode rules (Symfony `Parser`, flags `PARSE_EXCEPTION_ON_INVALID_TYPE | PARSE_CUSTOM_TAGS | PARSE_CONSTANT`)

The parser is a port of the Symfony line parser, not a YAML 1.2 parser: each nested block is
parsed by a new parser on the text of the block, like PHP. Scalars (`Inline::evaluateScalar()`):

- `null`, `~`, empty → null (any case: `NULL`, `Null`). `true` / `false` in any case → bool.
- `yes`, `no`, `on`, `off`, `y`, `n` → **strings** (YAML 1.2 core schema).
- Decimal integers → int if the text is the canonical form of an `i64`; otherwise string:
  `0123` → `"0123"`, `-0` → `"-0"`, `9223372036854775808` → string. `+12` → 12, `1_000` → 1000.
- `0x1F` → 31, `0o17` → 15 (`-0o17` → -15). `017` is the string `"017"` (no YAML 1.1 octal).
- `1.5`, `1e3`, `.5`, `5.`, `1_000.5` → float. `.inf`, `-.inf`, `.nan` → float; `+.inf` → string.
- Unquoted timestamps (`2026-01-01`, `2026-01-01T10:00:00Z`) → int Unix time (float with
  a fraction). Drupal config quotes dates, so this is rare.
- Keys: a plain key is evaluated: `1:` → int key 1; `true:`, `null:` and float keys (`1.5:`)
  are errors. Quoted keys are strings, but PHP array rules apply: `'1':` → int key 1.
- Duplicate keys are an error, except after a merge key `<<`.
- Literal `|` and folded `>` blocks with chomping and indentation indicators, multi-line quoted
  and plain scalars, comments, flow collections over several lines, anchors / aliases, merge
  keys, `!!str`, `!!int`, `!!float`, `!!bool`, `!!null`, `!!binary`, custom tags.
- Multiple documents are an error (as in Symfony).

## Known differences

- `!php/const` and `!php/enum` are errors in Rupal ("not supported in Rupal YAML"). PHP
  evaluates PHP constants and enums. No non-test core file uses them; 7 test files do (they also
  fail in PHP because the test classes are not loaded).
- `!php/object` is an error, as in PHP with `PARSE_EXCEPTION_ON_INVALID_TYPE`.
- Line numbers in error messages can differ from Symfony.
- The root-node anchor removal of `Parser::cleanup()` and some `---` header forms are simplified.
- Unquoted dates follow the observed timelib rules: month 0-12 and day 0-31 (0 overflows
  backwards), hour 0-24, minute 0-59, second 0-60, month 0 rejected in the `T` form with a
  fraction; otherwise "invalid date" as in PHP. Other timelib corner cases can differ. Drupal
  YAML does not have unquoted dates.
- Nesting: Rupal counts block and flow levels together with a limit of 128 like Symfony,
  but the exact level where the error starts can differ by one or two.

## Differences found between Drupal files and PHP output

- Symfony 8.2 writes empty arrays as `{}`; the core `config/install` files were written by an
  older Symfony with `{  }`. So PHP `decode()` → `encode()` of a core config file is
  byte-identical for only 121 of 433 `config/install` + `config/optional` files, and for 220 of
  984 non-test core YAML files. A config export of an installed site always uses `{}`.
- `Yaml::encode()` writes floats with 14 significant digits: a float with more digits does not
  survive an encode/decode round trip in PHP either.
