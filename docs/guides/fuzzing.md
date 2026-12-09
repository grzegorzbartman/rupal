# Fuzzing the parsers

 Crate: `fuzz/` (package
`rupal-fuzz`, its own workspace, not a member of the root workspace).

## Setup

```sh
cargo install cargo-fuzz --locked          # once (0.13)
scripts/fuzz-seed.sh                       # seed corpora in fuzz/corpus/ (not in git)
scripts/fuzz-smoke.sh                      # every target for 30 s (FUZZ_SECONDS, FUZZ_JOBS)
```

cargo-fuzz uses nightly flags. The pinned stable toolchain accepts them with
`RUSTC_BOOTSTRAP=1`, which the script sets. By hand:

```sh
cd fuzz
export RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR=<checkout>/target-fuzz
cargo fuzz build -s none --codegen-units 16
cargo fuzz run -s none --codegen-units 16 twig_render corpus/twig_render -- \
  -max_total_time=600 -timeout=10 -rss_limit_mb=2048 -max_len=65536
cargo fuzz run -s none --codegen-units 16 twig_render fuzz/artifacts/twig_render/crash-...  # replay
```

- `-s none`: no AddressSanitizer (no `unsafe` code). The build is release with debug
  assertions and overflow checks, so an arithmetic overflow is a crash.
- The first build compiles the whole dependency tree of rupal-http with coverage
  instrumentation (about 7 minutes with 2 jobs). Use one target dir for all fuzz builds.
- Use at most 2 cores on the shared host (`FUZZ_JOBS=2`, one core per target).
- A crash writes `fuzz/artifacts/<target>/crash-<sha1>`; `scripts/fuzz-smoke.sh` also writes
  `fuzz/artifacts/<target>.log`. Minimize with `cargo fuzz tmin <target> <file>`.
- After a timeout `cargo fuzz run` rebuilds and re-runs the hanging input: replay a
  timeout with the binary, `$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/release/<target> <file>`.

## Targets and properties

| Target | Code | Property |
|---|---|---|
| `yaml_decode` | `rupal_yaml::decode`, `encode` | no panic; `decode(encode(decode(x))) == decode(x)` (NaN equal, floats to 14 significant digits like PHP's `precision`); values with custom tags are excluded (Symfony does not round-trip them either: `!foo: {}`) |
| `php_unserialize` | `unserialize`, `unserialize_with` (no classes, any class, a short allowlist with depth 0..15) | no panic; `unserialize(serialize(v)) == v` |
| `settings_php` | `read_settings_php` | no panic |
| `twig_render` | `TwigEngine::render_inline` and `render` (translator + MiniJinja, sandbox policy, `Attribute`/`Url` objects, the input as `self.html.twig` for includes) | no panic, no stack overflow; fuel 200000 per render (`TwigEngine::set_fuel`) |
| `request_params` | `php::parse_str` (`$_GET`), `php::parse_post_body` (`$_POST`), `build_query`, `parse_url` | no panic; at most `max_input_vars` leaves (1001 for POST), depth ≤ `max_input_nesting_level` (64); `urldecode(rawurlencode(x)) == x` |
| `multipart` | `rupal_http::multipart::boundary`, `parse` | no panic; files ≤ `max_file_uploads`; no `/` or `\` in file names; file data ≤ `upload_max_filesize` |
| `xss_filter` | `Xss::filter` (default tags, a short list), `Xss::filterAdmin`, `Html::escape`, `UrlHelper::stripDangerousProtocols` | the filtered HTML, tokenized like a browser (HTML5 attribute rules, entities decoded, tab/new line removed in URLs), has no `on*` attribute, no `style` attribute and no URL attribute with a scheme outside `system.filter:protocols`; `Html::escape` output has no `<>"'`; `stripDangerousProtocols` is idempotent and leaves no disallowed scheme |
| `css_optimizer` | `rupal_asset::css_process` (`processCss()`), `css_rewrite_file_uri`, `css_hoist_imports` | no panic (fancy-regex backtrack limit), bounded time |
| `js_minify` | `rupal_asset::js_minify` (Peast compact port) | no panic; output parses again and minifies to itself |

Helpers (NaN-aware value equality, the HTML start tag scanner) are in `fuzz/src/lib.rs`.

## Seeds

`scripts/fuzz-seed.sh [drupal dir]` writes `fuzz/corpus/<target>/`:

- core `*.yml` (yaml), `*.html.twig` (twig), `*.css` and `*.js` outside `assets/vendor`
  (optimizers) of `tmp/drupal`, files up to 64 KB;
- `default.settings.php`;
- `config.data` and `key_value.value` of the reference database (read-only `SELECT HEX(...)`,
  skipped when DDEV is down), with a mode byte for the target;
- the `in` values of the rupal-component golden fixtures `xss.json`, `html.json`,
  `url_helper.json`;
- the query strings of the parity scenarios;
- `fuzz/seeds/<target>/` (hand-made: login and node form bodies, a multipart upload body,
  serialized objects, a settings.php, Twig with macros/embeds/includes, YAML with tags and
  anchors, CSS with `@import`, modern JS).

## Results of the first runs (2026-12-02)

One core per target, 8 minutes each (`FUZZ_SECONDS=480`), release build without sanitizer,
seeds from `scripts/fuzz-seed.sh`. Each bug has a regression unit test in the crate that had it.

| Target | Executions | Findings | Fix |
|---|---|---|---|
| `yaml_decode` | 1,266,636 until a property failure; rerun after the fix: 1,840,051 | 2 property failures, both PHP behavior: custom tags (`!foo: {}`) and floats with more than 14 digits (`(string)` cast, `precision` = 14) do not round-trip in Symfony either (checked in PHP 8.5) | property adjusted (`same_value_yaml`, tags skipped) |
| `php_unserialize` | 6,557,418 | no crash. Found while writing the property: duplicate keys and numeric string keys differed from PHP | `unserialize` keeps the last duplicate in place, `"1"` → `1` in arrays |
| `settings_php` | 747,168 | panic in 20 s: `str` slice inside a multibyte character before `<?php`; stack overflow on deep `[[[...` (review of the same code) | byte comparison; depth limit 128 |
| `twig_render` | 597,371 | stack overflow (process abort) on a template that includes itself | `MAX_NESTED_RENDERS` (100) |
| `request_params` | 6,005,710 | no crash. Review: no `max_input_vars`, quadratic `PhpArray` inserts | `MAX_INPUT_VARS`, `parse_post_body()` |
| `multipart` | 9,529,184 | no crash | `max_input_vars` for fields |
| `xss_filter` | 3,487,561 | none: no event handler, `style` or disallowed scheme in any output | — |
| `css_optimizer` | 50,500 (large inputs, fancy-regex) | none | — |
| `js_minify` | 144,293 until a timeout; rerun after the fix: 540,320 | timeout: exponential re-parse of nested `([` (18 levels: 7 s) | failed arrow starts memoized |

## Limits that came from fuzzing

- `rupal_component::php::MAX_INPUT_VARS` (1000): `parse_str()` stops before variable 1001
  (empty tokens do not count, `=x` does), `parse_post_body()` after it (1001 variables in
  `$_POST`, as PHP 8.5's `add_post_vars()`), multipart registers 1000 fields and logs
  "Input variables exceeded 1000" once (files are counted by `max_file_uploads`). Checked with
  PHP 8.5.13 `-d max_input_vars=1000` (the DDEV reference site uses 5000).
- `rupal_twig::engine::MAX_NESTED_RENDERS` (100): nested `include`, `block(name, template)`,
  `TwigEngine::render()`/`render_inline()` (also through printed render arrays). Each starts a
  new MiniJinja state, so MiniJinja's recursion limit (500) did not apply.
- `settings.php` reader: array literals nested deeper than 128 are skipped.

## Gaps

- Routing path matching, the config import archive (`.tar.gz`), JSON:API filter parsing, cookie
  parsing and the HTML DOM normalizer have no target yet.
- `PhpArray` lookups are linear: any parser that builds a large array from input is quadratic.
  The request parsers are bounded by `max_input_vars`; YAML and unserialize of large mappings
  (admin config import, database values) are not.
