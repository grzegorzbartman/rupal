# Component (`rupal-component`): Graph, Uuid, Transliteration, Gettext, Datetime, Diff

Port of the `Drupal\Component` parts outside `Utility` (Drupal 12.0.0-rc1).
 `Utility` is in [component-utility.md](component-utility.md);
the method is the same.

## Golden fixtures

`crates/rupal-component/tests/fixtures/generate_component.php` runs in the
DDEV reference site (PHP 8.5). Regenerate all parts, or some, with
`crates/rupal-component/tests/fixtures/generate-component.sh [part ...]`
(parts: `graph uuid transliteration gettext datetime diff`; the script copies
itself into the DDEV project). Inputs: the data providers of
Drupal's unit tests in `core/tests/Drupal/Tests/Component/*` (loaded with a
stub `PHPUnit\Framework\TestCase`), hand-picked edge cases, real core data
(module `.info.yml` dependencies, `.po` files) and seeded random input
(`mt_srand(20261202)`). Outputs come from the real PHP classes.

Each test prints `PASSRATE <function>: n/total`
(`cargo test -p rupal-component -- --nocapture`).

| Class | Function | Cases | Pass | Accepted differences |
|---|---|---|---|---|
| Graph | searchAndSort (paths, reverse_paths, component, weight; exact order) | 310 | 310 | 0 |
| Uuid | isValid | 220 | 220 | 0 |
| Uuid | Php::generate (same random bytes) | 203 | 203 | 0 |
| Transliteration | transliterate (provider, random, `?` hash cases) | 655 | 655 | 0 |
| Transliteration | transliterate, each code point (en: U+0000–U+FFFF + 2 astral ranges; da/de/eo/kg/uk: U+0000–U+04FF, U+2000–U+20FF) | 72256 | 72256 | 0 |
| Transliteration | removeDiacritics | 198 | 198 | 0 |
| Gettext | PoHeader::parsePluralForms (provider, 40 real formulas, 60 edge cases, 250 random, 150 mutated; includes PHP errors and endless loops) | 473 | 473 | 0 |
| Gettext | PoHeader::setFromString + __toString | 16 | 16 | 0 |
| Gettext | PoItem::__toString (provider) / setFromArray + __toString (random) | 5 / 400 | all | 0 |
| Gettext | PoStreamReader (core .po files, synthetic file, 300 line mutations, 100 random files: items, seeks, error messages, exceptions) | 410 | 410 | 0 |
| Gettext | PoStreamWriter + PoMemoryWriter (core .po files) | 10 | 10 | 0 |
| Datetime | createFromTimestamp + format: 149 timestamps x 17 zones, all 38 `date()` characters, escapes | 2533 | 2532 | 1 (PHP bug, below) |
| Datetime | format with `settings['timezone']` (core date formats) + render | 200 | 200 | 0 |
| Datetime | constructor with a time string (provider, DST gaps/overlaps, invalid dates, `@ts`, random ISO) | 266 | 259 | 7 (timelib error texts) |
| Datetime | createFromArray (provider, invalid provider, 300 random) | 312 | 312 | 0 |
| Datetime | arrayToISO / checkArray / datePad | 347 | 347 | 0 |
| Datetime | createFromFormat (provider, 400 random and mutated, with/without validate_format) | 405 | 404 | 1 |
| Datetime | DST flag `I` in negative-DST eras (5 zones, 2 links; PHP 8.5 probe values in the test) | 22 | 22 | 0 |
| Diff | Diff::getEdits (providers, core fixture files, config files of two profiles, 250 random line lists, 40 edited config files, 1000-line case for the memory-efficient LCS) | 335 | 335 | 0 |
| Diff | DiffFormatter::format (5 context/header settings per case) | 1675 | 1675 | 0 |
| Diff | WordLevelDiff edits + orig() + closing() (every change op) | 332 | 332 | 0 |

## Graph

| PHP | Rust |
|---|---|
| `(new Graph($graph))->searchAndSort()` | `graph::search_and_sort(IndexMap<K, IndexMap<K, V>>) -> IndexMap<K, SortedVertex<K, V>>` |

- The input is `$graph[$vertex]['edges']`: vertices in order, each with its
  ordered edges and edge values (`TRUE`, a `Dependency`, ...). `K` and `V`
  are generic; the fixture test uses `rupal_php_compat::ArrayKey` vertices.
- `SortedVertex { edges, paths, reverse_paths, component, weight }`. The order
  of `paths` and `reverse_paths` is PHP's (Drupal copies them to
  `$module->requires` / `required_by`). Values are copied like PHP: the value
  of the edge that reached the vertex; a later direct edge overwrites the
  value in place.
- The search is iterative (explicit stack): no recursion depth limit.
- Fixtures: `GraphTest`'s graph, cycles, self loops, edges to missing
  vertices, int/string vertex mixes, all core modules and profiles
  (`dependencies` + `install`, as `ModuleHandler::buildModuleDependencies()`),
  the same graph in reverse order, 300 random graphs.
- Not ported: PHP compares components with loose `!=`. Two different keys
  that PHP finds loosely equal (`"1e1"` and `10`) are different components
  here. Vertex names are machine names, so this does not occur.

## Uuid

| PHP | Rust |
|---|---|
| `Uuid::VALID_PATTERN` | `uuid::VALID_PATTERN` |
| `Uuid::isValid($uuid)` | `uuid::is_valid(&str)` |
| `\Drupal::service('uuid')->generate()` (`Uuid\Php`) | `uuid::generate()` |
| — | `uuid::from_random_bytes([u8; 16])`: the UUID `Php::generate()` makes from these `random_bytes(16)` |

- `isValid()` keeps the PCRE `$` quirk: one trailing `"\n"` is accepted
  (`"<uuid>\n"` is valid, `"<uuid>\n\n"` and `"<uuid>\r"` are not). Uppercase
  hex is invalid.
- The fixture runs the real `Uuid\Php::generate()` on known bytes: the
  generator defines `Drupal\Component\Uuid\random_bytes()`, which PHP's
  namespace fallback calls instead of the global function.
- `Pecl` / `Com` generators are not ported; all give lowercase v4 UUIDs.

## Transliteration

| PHP | Rust |
|---|---|
| `PhpTransliteration::transliterate($s, $langcode, $unknown, $max_length)` | `transliteration::transliterate(&str, &str, &str, Option<usize>)`, `transliterate_bytes(&[u8], ...)` |
| `PhpTransliteration::removeDiacritics($s)` | `transliteration::remove_diacritics(&str)` |

- Data: `src/transliteration_data.rs` is Rupal's data, drafted once by
  `scripts/draft-from-drupal/transliteration_data.php` (it includes each
  `data/x??.php` and `data/<langcode>.php` file as PHP does; `#[rustfmt::skip]`):
  one string per bank of 256 code points (U+001F separates entries, U+001E is
  "no mapping") and the overrides of `da`, `de`, `eo`, `kg`, `uk`. The table
  is split once, on first use. Rupal edits the file by hand; the drafting tool is
  not part of the build or the release.
- Overrides apply only to the exact langcode (`de`, not `de-ch` or `DE`):
  PHP includes `data/<sanitized langcode>.php` but reads `$overrides[$langcode]`.
- Ported quirks: overrides for ASCII code points never apply (`eo` has
  `0x18`/`0x19`, probably meant `0x108`/`0x109`; `uk` has `0x27`), because
  `replace()` returns ASCII first. Code points above U+FFFF have no table:
  they become the unknown character.
- Invalid UTF-8 (`transliterate_bytes`): each maximal invalid subpart becomes
  the unknown character before the loop (as `mb_convert_encoding()`), so a
  non-ASCII unknown character is transliterated too (`'Ö'` → `O`). The PHP
  sha256 trick that keeps the input's `?` is ported with the real hash.
- `max_length` counts bytes of the result; a replacement that does not fit
  ends the result.
- The `Drupal\Core\Transliteration\PhpTransliteration` subclass
  (`hook_transliteration_overrides_alter`) is not in the component.

## Gettext

| PHP | Rust |
|---|---|
| `PoHeader::parsePluralForms($s)` | `gettext::parse_plural_forms(&str) -> Result<Option<PluralForms>, PluralFormulaError>` (also `PoHeader::parse_plural_forms`) |
| `[$nplurals, $plurals]` | `PluralForms { nplurals: String, plurals: Vec<(u32, i64)>, default: i64 }`, `index(n)` |
| `new PoHeader($langcode)` | `PoHeader::new(langcode, po_date)` (PHP calls `date("Y-m-d H:iO")`; the caller passes the date) |
| `PoHeader::setFromString()`, `__toString()` | `set_from_string(&str)`, `Display` |
| `PoItem` getters/setters | public fields of `PoItem` (`source`/`translation`: `PoValue::Text` or `PoValue::List` keyed like PHP) |
| `PoItem::setFromArray()`, `__toString()` | `set_from_array(PoItemValues)`, `format() -> Result<String, PoFormatError>` |
| `PoStreamReader` (`open`, `readItem`, `getHeader`, `getSeek`, `setSeek`) | `PoStreamReader::open(Vec<u8>, langcode)`, `read_item()`, `header()`, `seek()`, `set_seek()`, plus `errors()` |
| `PoStreamWriter` (`setHeader`, `open`, `writeItem(s)`) | `write_po(&PoHeader, items) -> String` (the caller writes the file) |
| `PoMemoryWriter::getData()` | `memory_data(items) -> IndexMap<context, IndexMap<source, PoValue>>` |

- The plural formula is parsed and evaluated with PHP's own algorithm
  (shunting-yard to postfix, the operator-count check, the stack evaluation
  for 0–199) and PHP 8 values: numeric strings, ints with overflow to float,
  float division, `%` on ints (float operands wrap modulo 2^64, float strings
  saturate), loose comparisons, bools. `nplurals` is the raw string
  (`"2"`); `nplurals=0` (also `00`, `0.0`) gives `{default: 0}`.
- PHP errors are values: `Unparsable` (`\Exception`), `DivisionByZero`
  (`DivisionByZeroError`, e.g. `n%0`, `100/n` at n = 0), `Type` (`TypeError`:
  arithmetic on an operator token, e.g. `1++`), `Endless`: PHP's
  `evaluatePlural()` loops forever (e.g. `((n` passes the operator-count
  check but never reduces). The fixture generator runs each formula in a
  child PHP process with `timeout 2` and records `hang`.
- `PoStreamReader` keeps PHP's state machine, recovery (a bad line is
  skipped and recorded) and messages (`PoReadError::message(uri)`). PHP
  throws a `TypeError` in two places, which are `PoStreamError` here: the
  header item is a plural item, and the file ends inside an item (PHP builds
  the "ended unexpectedly" `FormattableMarkup` with an undefined `$log_vars`).
  An empty line inside an item is the recorded "ended unexpectedly" error.
- The first item is the header and is not returned by `read_item()`, as in
  PHP (even if it is not a header).
- Accepted difference: strings are `String`. Escapes such as `\xff` or
  `\377` in a `.po` file make bytes that are not UTF-8; they become U+FFFD
  (the fixture comparison applies the same conversion to PHP's bytes).
- Ported quirks: a singular `msgid` with `msgstr[n]` is a plural item whose
  `msgid` output is the first byte (`$source[0]` of a string); `!empty()`
  treats context `"0"` as empty; `wordwrap()` (byte-based, break `" \n"`)
  and `addcslashes()` octal escapes are ported exactly.

## Datetime

| PHP | Rust |
|---|---|
| `new DateTimePlus($time, $tz, $settings)` | `DateTimePlus::new(&str, Option<&str>, &Settings)`, `new_at(.., now: jiff::Timestamp)` |
| `DateTimePlus::createFromTimestamp/Array/Format` | `create_from_timestamp`, `create_from_array(&PhpArray, ..)`, `create_from_format(_at)` |
| `format($f, ['timezone' => $tz])` | `format(&str)`, `format_in(&str, Option<Zone>)` (`None` when the date has errors, as PHP `NULL`) |
| `hasErrors()`, `getErrors()`, `render()` | `has_errors()`, `errors()`, `render()` |
| `getTimestamp/getTimezone/setTimestamp/setTimezone/setDefaultDateTime` | same names in snake_case |
| `arrayToISO`, `prepareArray`, `checkArray`, `datePad` | `array_to_iso`, `prepare_array`, `check_array`, `date_pad` |
| `\InvalidArgumentException`, `\UnexpectedValueException` | `DateTimePlusError::InvalidArgument`, `UnexpectedValue`; unknown zone `UnknownTimezone` |
| `DateTimeZone` | `Zone::Named(jiff::tz::TimeZone)` or `Zone::Offset(seconds)` (`@ts`, `U`, `P`, `O` give offset zones: `e` = `+01:00`, `T` = `GMT+0100`) |
| `Time` / `TimeInterface` | `SystemTime` / `TimeInterface` (`request_time`, `request_micro_time`, `current_time`, `current_micro_time`) |

- `format()` implements every `date()` character (`d D j l N S w z W F m M n
  t L o Y y a A B g G h H i s u v e I O P p T Z c r U`, `\` escapes; a
  trailing `\` writes NUL like PHP). Names are English; translation is the
  caller's job (Drupal's `DateFormatter`).
- Zone abbreviations come from the tz database: `CET`, `CDT`; zones whose
  abbreviation is numeric use the tzdb `%z` form (`-03`, `+0545`), as PHP.
- Wall times in a DST gap move forward by the gap (`2009-03-08 02:30`
  Chicago is `03:30 CDT`); in an overlap the earlier (DST) instant is used.
- Time strings: `''`/`now`, `@<timestamp>`, `Y-m-d`, `Y-m-d H:i[:s]`,
  `Y-m-d\TH:i[:s]` (what Drupal produces). Day 0/29–31 beyond the month,
  hour 24, second 60 give PHP's "The date is invalid."; other strings give
  the error `Unexpected character` (timelib's exact messages, for example
  "Double timezone specification", are not ported: accepted, 7 cases).
- `createFromFormat()`: `d j D l S m n M F y Y a A g G h H i s u v U e T O P p
  ! |`, `\`, literals, and format whitespace (any run of spaces). Values
  roll over like PHP (`H` 84 is 3 days later); a day name moves the date
  forward to that weekday. Fields that are not in the format and not reset
  with `!`/`|` come from the current time (`create_from_format_at` takes
  it). Validation uses PHP's loose `!=` (numeric strings compare as numbers).
  Not ported: `z`, `X`/`x`, `#`, `?`, `*`, `+`, time zone abbreviations
  (`EST`) as input, timelib's offset parser for malformed offsets
  (accepted, 1 case).
- Time zone data: jiff (`jiff::tz`) with its bundled IANA database
  (`jiff-tzdb`, tzdata 2026f, feature `tzdb-bundle-always`, read through
  `TimeZoneDatabase::bundled()`): results do not depend on the host's
  `/usr/share/zoneinfo` or `TZDIR`, even if another crate turns on jiff's
  default features. Update the tzdata version by updating `jiff-tzdb`
  (`cargo update -p jiff-tzdb`); the PHP reference container uses the
  Debian `tzdata` package (2026f when the fixtures were made). Zone names
  are case-insensitive, as PHP. Future years use the zones' POSIX TZ rules,
  as timelib (years after 2099 match PHP; chrono-tz did not).
- `jiff-tzdb` is built from the tzdata *rearguard* format; PHP reads the
  *main* format, where Europe/Dublin (since 1971), Africa/Windhoek
  (1994–2017), Africa/Casablanca and Africa/El_Aaiun (since 2018) and
  Europe/Prague (winter 1946/47) have negative DST. Offsets and
  abbreviations are the same; the DST flag (`I`) is the opposite. Rupal
  flips the flag in those eras (`NEGATIVE_DST_ERAS`, test
  `negative_dst_flag_matches_php`, 22/22 cases from PHP 8.5).
- Instants are microseconds since the epoch and wall times use Rupal's own
  proleptic Gregorian arithmetic (`datetime/calendar.rs`): jiff's types stop
  at the years ±9999, PHP formats `9999-12-31 23:59:59` at `+13:00` as
  year 10000. Zone lookups outside jiff's range use the offset at the edge
  of the range.
- Accepted: PHP bug: `setTimestamp(1288486799)` on a `DateTime` in
  `Europe/Dublin` (negative DST) gives `01:59:59+00:00`, one hour later
  than the timestamp (PHP's own `new DateTime('@1288486799')` +
  `setTimezone()` gives the correct `01:59:59+01:00 IST`, which Rupal gives).
- `timezone` `None` is UTC (PHP: `date_default_timezone_get()`); Drupal
  callers pass the user's or the site's zone.

## Diff

| PHP | Rust |
|---|---|
| `new Diff($from, $to)`, `getEdits()` | `diff::Diff::new(&[S], &[S])`, `edits() -> &[DiffOp]` |
| `DiffOpCopy/Add/Delete/Change` (`type`, `orig`, `closing`) | `DiffOp { kind: DiffOpType, orig: Option<Vec<String>>, closing: Option<Vec<String>> }` (`None` = PHP `FALSE`) |
| `DiffFormatter` (`show_header`, `leading_context_lines`, `trailing_context_lines`, `format()`) | `DiffFormatter` with the same fields, `format(&Diff) -> String` |
| `MappedDiff` | `diff::mapped_diff(from, to, mapped_from, mapped_to)` |
| `WordLevelDiff` (`orig()`, `closing()`) | `WordLevelDiff::new`, `orig()`, `closing()` |
| `HWLDFWordAccumulator` | `WordAccumulator` (`add_words`, `lines`) |

- `Diff` uses sebastian/diff 7 `Differ::diffToArray()` in PHP. The port
  keeps its steps: common prefix/suffix removal, the choice of LCS
  implementation (memory-efficient Hirschberg when `144 * min(n, m)^2 > 100 MiB`,
  i.e. more than 853 differing lines on both sides, else the matrix one),
  the exact tie-breaking of both, and `DiffOpOutputBuilder::toOpsArray()`
  (removals followed by additions are one change). The line-ending warning
  pseudo-line is skipped by `toOpsArray()`, so it is not computed.
- `DiffFormatter` keeps PHP's `array_slice()` quirk for leading context: with
  `leading_context_lines` larger than the preceding copy, the offset is
  negative and counts from the end.
- `WordLevelDiff` splits lines with the byte rules of its regex (no `/u`):
  runs of horizontal white space, runs of `[0-9_A-Za-z\x80-\xff]`, or one
  byte, each with one following horizontal white space character. The
  `(?!< \n)` in the PHP regex is a lookahead for `<\n` (probably meant as a
  lookbehind); it never matches before white space, so it has no effect.
- The Core `DiffFormatter` (table rows for config sync) is not in the
  component; it builds on these types.
