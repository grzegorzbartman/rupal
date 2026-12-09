# Component Utility (`rupal-component`)

Port of `Drupal\Component\Utility` (Drupal 12.0.0-rc1): `Html`, `Xss`,
`Unicode`, `UrlHelper`, `NestedArray`, `Crypt`.

## Design

- Each PHP class is a Rust module with free functions. PHP `camelCase` becomes
  `snake_case`: `Html::decodeEntities()` is `html::decode_entities()`.
- PHP static state is an explicit value:
  - `Html::$seenIds` / `Html::$isAjax` → `html::HtmlIds` (one per response).
    `get_unique_id()`, `reset_seen_ids()`, `set_is_ajax()` are methods.
  - `UrlHelper::$allowedProtocols` → `url_helper::AllowedProtocols`, passed to
    every function that uses it (`strip_dangerous_protocols`,
    `filter_bad_protocol`, `is_external`, `xss::filter`). `Default` is the PHP
    default `['http', 'https']`. Drupal sets the list from
    `system.filter:protocols` at boot; the Rupal kernel builds one value.
  - `Html::$classes` (a cache in `getClass()`) is not kept: it does not change results.
- Text functions take `&str`. Invalid UTF-8 is rejected at the boundary.
  Functions that PHP uses on raw bytes take `&[u8]`:
  `html::escape_bytes`, `xss::filter_bytes`, `unicode::validate_utf8`,
  `unicode::truncate_bytes`, `unicode::encoding_from_bom`,
  `unicode::convert_to_utf8`, `crypt::*`.
- PHP built-ins that the classes depend on are ported in the private module
  `php` (`rawurlencode`, `urldecode`, `parse_str`, `parse_url`, string
  conversion of scalars, loose string `==`). They are tested through the
  public functions.

### Value type for PHP arrays (decision)

`NestedArray` and the query arrays of `UrlHelper` use
`rupal_php_compat::Value` / `PhpArray`:

- It is the type that `unserialize()` already returns for config, cache and
  `key_value` data, so form/render arrays read from PHP storage need no conversion.
- It keeps PHP key semantics: integer vs. string keys (`ArrayKey::Int` /
  `ArrayKey::Str`), insertion order, overwrite in place. `ArrayKey::php(b"1")`
  normalizes numeric strings to integer keys like `ZEND_HANDLE_NUMERIC_STR`.
- `serde_json::Value` cannot tell `[0 => 'a']` from `['0' => 'a']` and has no
  `$a[] = ...` (next free integer key), which `mergeDeep()` and `parse_str()` need.

Added to `PhpArray` for this work: `get_mut`, `contains_key`, `remove`,
`next_index`/`push` (`$a[] =`: largest integer key + 1, PHP 8.3+ rules for
negative keys), `iter_mut`, `retain`, `IntoIterator`, `FromIterator`.
Limit: `PhpArray` does not track PHP's `nNextFreeElement` after `unset()`, so
`push()` after removing the largest integer key differs from PHP (not used by
the ported functions). `PhpArray` lookups are linear; fine for form-sized
arrays, revisit if profiling shows it.

## API mapping

| PHP | Rust |
|---|---|
| `Html::escape($s)` | `html::escape(&str)`, `html::escape_bytes(&[u8])` (ENT_SUBSTITUTE like PHP `get_next_char`) |
| `Html::decodeEntities($s)` | `html::decode_entities(&str)` (HTML 4.01 table generated from PHP: `src/html_entities.rs`) |
| `Html::getClass($s)` | `html::get_class(&str)` |
| `Html::cleanCssIdentifier($s, $filter)` | `html::clean_css_identifier(&str, &[(&str, &str)])`, default `DEFAULT_CSS_IDENTIFIER_FILTER` |
| `Html::getId($s)` | `html::get_id(&str)` |
| `Html::getUniqueId()`, `resetSeenIds()`, `setIsAjax()` | `html::HtmlIds` methods |
| `Html::load()`, `serialize()`, `normalize()` | `html::load`, `html::serialize`, `html::normalize` (`HtmlDocument`); attribute rewrites `html::serialize_rewriting`; an owned tree of the body `html::body_nodes` (`DomNode`, `DomElement`) with `html::serialize_nodes` and `DOMNode::C14N()` as `html::c14n` |
| `Html::transformRootRelativeUrlsToAbsolute()` | `html::transform_root_relative_urls_to_absolute` |
| `Html::escapeCdataElement()` | not ported: html5ever makes no CDATA nodes in HTML content |
| `Xss::filter($s, $tags)` | `xss::filter(&str, Option<&[&str]>, &AllowedProtocols)`, `xss::filter_bytes` |
| `Xss::filterAdmin($s)` | `xss::filter_admin(&str, &AllowedProtocols)` |
| `Xss::getAdminTagList()`, `getHtmlTagList()` | `xss::ADMIN_TAGS`, `xss::HTML_TAGS` |
| `Unicode::ucfirst/lcfirst/ucwords` | `unicode::ucfirst/lcfirst/ucwords` |
| `Unicode::truncate($s, $max, $ws, $el, $min)` | `unicode::truncate(&str, i64, bool, bool, i64)` |
| `Unicode::truncateBytes` | `unicode::truncate_bytes(&[u8], usize) -> &[u8]` |
| `Unicode::strcasecmp` | `unicode::strcasecmp -> Ordering` |
| `Unicode::validateUtf8` | `unicode::validate_utf8(&[u8])` |
| `Unicode::encodingFromBOM` | `unicode::encoding_from_bom -> Option<&str>` |
| `Unicode::convertToUtf8` | `unicode::convert_to_utf8 -> Option<String>` (UTF-8, ASCII, ISO-8859-1/15, Windows-1252 only) |
| `Unicode::strlen/strtoupper/substr/mimeHeader*` | not in Drupal 12: use `chars().count()`, `to_uppercase()`, ... |
| `UrlHelper::buildQuery($q)` | `url_helper::build_query(&PhpArray)` |
| `UrlHelper::filterQueryParameters($q, $ex)` | `url_helper::filter_query_parameters(&PhpArray, &[&str])` |
| `UrlHelper::parse($url)` | `url_helper::parse(&str) -> ParsedUrl { path, query, fragment }` |
| `UrlHelper::encodePath` | `url_helper::encode_path` |
| `UrlHelper::isExternal` | `url_helper::is_external(&str, &AllowedProtocols)` |
| `UrlHelper::externalIsLocal` | `url_helper::external_is_local -> Result<bool, NotAbsoluteUrl>` |
| `UrlHelper::isValid($url, $abs)` | `url_helper::is_valid` |
| `UrlHelper::filterBadProtocol`, `stripDangerousProtocols` | same names, with `&AllowedProtocols` |
| `UrlHelper::compressQueryParameter`, `uncompressQueryParameter` | same names (`&[u8]` in, `Vec<u8>` out for uncompress) |
| `NestedArray::getValue` | `nested_array::get_value(&Value, &[ArrayKey]) -> Option<&Value>` (+ `get_value_mut`) |
| `NestedArray::setValue` | `nested_array::set_value(&mut Value, .., force) -> Result<(), NonArrayParent>` |
| `NestedArray::unsetValue`, `keyExists` | `nested_array::unset_value -> bool`, `key_exists` |
| `NestedArray::mergeDeep`, `mergeDeepArray` | `nested_array::merge_deep(&[PhpArray])`, `merge_deep_array(.., preserve_integer_keys)` |
| `NestedArray::filter($a, $cb)` | `nested_array::filter(&PhpArray, Option<&dyn Fn(&Value) -> bool>)` |
| `Crypt::hashBase64`, `hmacBase64`, `randomBytesBase64` | `crypt::hash_base64`, `hmac_base64`, `random_bytes_base64` |

## Golden fixtures

`crates/rupal-component/tests/fixtures/generate.php` runs in the DDEV
reference site (PHP 8.5). Regenerate with
`crates/rupal-component/tests/fixtures/generate.sh` (copies the script into
the DDEV project). Inputs: the data providers of Drupal's own unit
tests (`HtmlTest`, `XssTest`, `UnicodeTest`, `UrlHelperTest`, loaded with a
stub `PHPUnit\Framework\TestCase`), hand-picked edge cases, and random strings
(`mt_srand(20261202)`). Outputs always come from the real PHP functions.
PHP arrays are encoded as `{"__a": [[key, value], ...]}`, non-UTF-8 strings
as `{"__bytes": "<hex>"}`.

Each test prints `PASSRATE <function>: n/total` (`cargo test -p rupal-component -- --nocapture`).

| Class | Function | Cases | Pass | Accepted differences |
|---|---|---|---|---|
| Html | escape | 227 | 227 | 0 |
| Html | decodeEntities | 283 | 283 | 0 |
| Html | cleanCssIdentifier | 146 | 145 | 1 (invalid UTF-8 input, cannot be a `&str`) |
| Html | getId / getClass | 119 / 119 | all | 0 |
| Html | getUniqueId (sequence) | 19 | 19 | 0 |
| Html | normalize | 88 | 67 | 21 (parser, see below) |
| Html | transformRootRelativeUrlsToAbsolute | 241 | 199 | 42 (same parser inputs, 2 bases each) |
| Xss | filter (Drupal test protocols) | 548 | 548 | 0 |
| Xss | filterAdmin | 408 | 408 | 0 |
| Xss | filter (default protocols) | 150 | 150 | 0 |
| Unicode | ucfirst / lcfirst / ucwords | 216 each | all | 0 |
| Unicode | truncate | 446 | 446 | 0 |
| Unicode | truncateBytes | 103 | 103 | 0 |
| Unicode | validateUtf8 | 128 | 128 | 0 |
| Unicode | strcasecmp | 150 | 150 | 0 |
| Unicode | encodingFromBOM / convertToUtf8 | 14 / 10 | all | 0 |
| UrlHelper | buildQuery | 130 | 130 | 0 |
| UrlHelper | filterQueryParameters | 69 | 69 | 0 |
| UrlHelper | parse | 267 | 267 | 0 |
| UrlHelper | encodePath | 62 | 62 | 0 |
| UrlHelper | isExternal | 150 | 150 | 0 |
| UrlHelper | isValid | 265 | 265 | 0 |
| UrlHelper | externalIsLocal | 47 | 47 | 0 |
| UrlHelper | filterBadProtocol / stripDangerousProtocols | 244 / 244 | all | 0 |
| UrlHelper | compressQueryParameter | 37 | 19 | 18 (deflate bytes, see below) |
| UrlHelper | uncompressQueryParameter | 46 | 46 | 0 |
| NestedArray | getValue / keyExists | 246 / 246 | all | 0 |
| NestedArray | setValue (with/without force) | 492 | 492 | 0 |
| NestedArray | unsetValue | 246 | 246 | 0 |
| NestedArray | mergeDeepArray | 174 | 174 | 0 |
| NestedArray | filter (3 callbacks) | 309 | 309 | 0 |
| Crypt | hashBase64 / hmacBase64 | 36 / 36 | all | 0 |

## Accepted differences

1. **`Html::normalize()` parse tree.** PHP uses `masterminds/html5`, which is
   not the HTML5 tree construction algorithm. Rupal uses html5ever. For valid
   HTML (what Drupal renders) the output is the same; the serializer rules are
   ported exactly (empty attribute values are written without a value, `alt=""`
   → `alt`; NBSP → `&nbsp;`; `<` `>` escaped in attributes; SVG/MathML
   self-closing; raw text in `script`, `style`, `iframe`, `noframes`,
   `noembed`; scripting off so `<noscript>` content is HTML). For malformed
   input they differ: tables without `<tbody>`, cells outside tables,
   misnested formatting tags (adoption agency), nested `<a>`/headings, stray
   `</p>`, `<head>`/`<html>`/`<body>`/`<frameset>` inside the fragment,
   `<image>`, `<template>` content, the newline after `<pre>`, a lone `<`
   (masterminds drops it), `&#0;`/`&#128;` (masterminds drops them),
   `<![CDATA[...]]>` in HTML. The full list with reasons is
   `PARSER_DIFFERENCES` in `tests/html_normalize.rs`. Risk: text formats
   (`filter_html`, `filter_htmlcorrector`) normalize user HTML; parity for
   malformed user input needs a masterminds port (follow-up task).
2. **`UrlHelper::compressQueryParameter()` bytes.** PHP uses system zlib
   (level 6); flate2 (miniz_oxide) picks other matches for some inputs. The
   output is valid zlib and decodes to the same data in PHP and Rust (test
   checks the round trip). zlib-rs was tried: 26/37 identical, not exact.
   Parity harness already decodes `ajaxPageState.libraries`.
3. **Unicode tables.** Case mapping and `\p{C}` use Rust's Unicode tables, PHP
   uses mbstring's and PCRE2's. No difference in the fixtures; new code
   points can differ between Unicode versions.
4. **`HtmlIds` in Ajax mode** adds a random suffix (as PHP); not fixture-tested
   (random), unit-tested for shape.

## Ported PHP quirks (keep them)

- `Html::decodeEntities()`: `&apos;` is not decoded (HTML 4.01); numeric
  entities for C0/C1 controls (except tab/LF/CR), DEL and surrogates stay
  encoded; noncharacters (`&#xFFFE;`, `&#x10FFFF;`) are decoded.
- `Xss::filter()`: attribute garbage removal relies on `preg_replace()`
  retrying an empty match. `<a =x>` → `<a x>`.
- `UrlHelper::buildQuery()` / `filterQueryParameters()`: a parent key `"0"` is
  false in PHP: `[0 => ['a' => 'b']]` builds `a=b`, and the exclude list is
  flipped again.
- `UrlHelper::uncompressQueryParameter()`: the 10000-byte limit is checked
  between inflate rounds; 10001 bytes pass.
- `NestedArray::mergeDeepArray()`: integer keys of an existing nested array
  are renumbered too, not only the incoming ones.
- `NestedArray::unsetValue()` with empty parents unsets the key `""`.
- `Unicode::truncateBytes()` with only continuation bytes before the cut
  returns all but the last byte (`substr($s, 0, -1)`).
