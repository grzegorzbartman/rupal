# Twig (rupal-twig)

Crate: `crates/rupal-twig`. (spike S1), (long term: "the contract is the language").

Twig templates run on MiniJinja 3.1: `translate.rs` turns Twig source into MiniJinja source, `engine.rs`
adds Twig/PHP semantics (helpers `__*`, filters, the Drupal extension), `attribute.rs` is `Attribute`,
`sandbox.rs` is the host object model and `TwigSandboxPolicy`.

## Tests

| Test | What it proves |
|---|---|
| `tests/fixtures_parity.rs` | 20 core templates byte-identical to PHP Twig (spike S1) |
| `tests/compile_core.rs` | all core `*.html.twig` translate and compile |
| `tests/twig_conformance.rs` | Twig 3.31.1 integration fixtures (this guide, below) |
| `tests/sandbox_parity.rs` | sandbox policy and inline templates vs PHP `TwigSandboxPolicy` |
| `tests/embedder_api.rs` | the API that rupal-theme uses (render callback, `attach_library`, active theme, `path`/`url`) |

Print the conformance report: `cargo test -p rupal-twig --test twig_conformance -- --nocapture`
(add `RUPAL_TWIG_CONFORMANCE_VERBOSE=1` for each failure with expected/actual output). CI prints it too.

## Single-directory components and `icon()`

- `TwigEngine::set_component_loader(Arc<ComponentLoader>)`: template names that match
  `ComponentNodeVisitor`'s ID pattern (`provider:name`, `is_component_id()`) are asked from the
  loader first; it returns a `ComponentTemplate` (negotiated ID, library, Twig source,
  `componentMetadata`). rupal-theme's `ComponentRegistry::template()` is the loader.
- The translated component source starts with a prologue (`component::prologue()`):
  `attach_library('core/components.provider--name')`, `attributes` through
  `__component_attributes()` (a new `Attribute` with `data-component-id` and, for a non-empty
  `variant`, `data-component-variant`; an existing `Attribute` is merged in place: PHP objects are
  handles, so the caller's object changes too), `componentMetadata`. Validation of props is not
  ported (PHP runs it only with assertions on). Blocks of an `{% embed %}` see these variables.
- `icon(pack, icon, settings)` returns the `#type icon` render array (`[]` without a pack or
  icon); printing it goes through the render callback (rupal-theme renders the pack template).
- Function names vs variables: Twig keeps them apart, MiniJinja does not (a variable hides a
  global function; an undefined variable resolves to the function). `icon()`, `url()`, `path()`,
  `link()` are translated to `__icon()`, `__url()`, `__path()`, `__link()`. Add a function name
  here when a template uses a variable of the same name.
- Inline templates are named `__string_template__<hash>`; their `{% embed %}` templates are
  registered (they were lost before, so an inline `{% embed %}` failed).
- `Attribute::merge()`, the `merge` method in templates; `|join` of a string is the string
  (`(array) $value`).
- Test: `tests/components.rs` (loader, prologue, embed blocks, shared attributes, `icon()`).

## Twig conformance suite

- Fixtures: `tests/conformance/twig-3.31.1/Fixtures/**/*.test`, copied unchanged from `twig/twig` 3.31.1
  (`vendor/twig/twig/tests/Fixtures` of the reference site), with Twig's `LICENSE` (BSD-3-Clause) and a `NOTICE`.
- The `--DATA--`, `--CONFIG--` and `--CONDITION--` sections are PHP code. `tests/conformance/generate.sh`
  runs `tests/conformance/data.php` once in the DDEV site (PHP 8.5) and writes `<name>.test.json` next to each
  fixture. Encoding: PHP lists are JSON arrays, other arrays JSON objects; `Twig\Markup` is `{"__markup"}`;
  `stdClass` is an object; `ArrayObject`/`ArrayIterator` become arrays; any other object (and non-UTF-8
  strings) is `{"__php_object": "<class>"}` and the case is **skipped** with the reason `php-object: <class>`.
- The runner parses the `.test` format itself (`--TEST--`, `--TEMPLATE--`, `--TEMPLATE(name)--`, `--DATA--`,
  `--CONFIG--`, `--EXPECT--`, `--EXCEPTION--`, `--CONDITION--`, `--DEPRECATION--`) with the same rules as
  `Twig\Test\IntegrationTestCase` (see "Format details" below), adds the global `global = 'global'`, renders
  `index.twig` and compares the output trimmed of `"\n "`.
- A fixture passes when all its cases pass. An `--EXCEPTION--` fixture passes when rupal-twig fails with an
  error that is **not** an "unsupported" error (class level; the message is not compared).
- `strict_variables`: the fixtures run with `strict_variables: true`, Drupal with `false`.
  `tests/conformance/strict_off.php` (run by `generate.sh`) renders every `--EXCEPTION--` fixture in PHP with
  the option on and off; the 9 that fail **only** with it on are in `strict_variables_off.json` with their PHP
  output when it is off. The runner reports them as "not used: strict_variables (Drupal: off)" (outside the
  Drupal subset) and accepts an error or PHP's strict-off output.
- `tests/conformance/passing.txt` is the list of passing fixtures; `MIN_PASS` is their count. A fixture in the
  list that fails is a regression and fails the test. After a fix: `RUPAL_TWIG_CONFORMANCE_BLESS=1 cargo test
  -p rupal-twig --test twig_conformance`, then raise `MIN_PASS`.

### Round 2 results (2026-12-02)

Before round 2: **259 / 441 = 58.7 %**, Drupal subset **245 / 368 = 66.6 %**. After: **362 / 441 = 82.1 %**,
Drupal subset **341 / 358 = 95.3 %**. The subset lost 10 fixtures to classification: 9 strict_variables-only
fixtures (7 of them pass: an error or PHP's strict-off output) and `functions/deprecated.test`
(`deprecated_function()` comes from the test harness). With the round 1 definition (strict-only fixtures in
the subset, `deprecated.test` too) it is 348 / 368 = 94.6 %.

| category | total | skip | pass | fail | round 1 | round 2 |
|---|---:|---:|---:|---:|---:|---:|
| autoescape | 18 | 1 | 12 | 5 | 41.2 % | 70.6 % |
| embed | 9 | 0 | 9 | 0 | 66.7 % | 100.0 % |
| exceptions | 14 | 0 | 12 | 2 | 42.9 % | 85.7 % |
| expressions | 55 | 9 | 46 | 0 | 67.4 % | 100.0 % |
| filters | 72 | 17 | 49 | 6 | 45.5 % | 89.1 % |
| functions | 70 | 6 | 47 | 17 | 59.4 % | 73.4 % |
| macros | 70 | 0 | 64 | 6 | 70.0 % | 91.4 % |
| operators | 5 | 0 | 5 | 0 | 60.0 % | 100.0 % |
| other | 18 | 2 | 13 | 3 | 68.8 % | 81.2 % |
| sandbox | 4 | 0 | 0 | 4 | 0.0 % | 0.0 % |
| tags | 127 | 5 | 91 | 31 | 62.3 % | 74.6 % |
| tests | 26 | 7 | 14 | 5 | 36.8 % | 73.7 % |
| **all** | **488** | **47** | **362** | **79** | **58.7 %** | **82.1 %** |

The remaining failures outside the Drupal subset are features Drupal does not use (`use` 21, test-harness
extensions 20, `guard` 6, `sandbox` tag 4, `template_from_string` 4, `dump` 2, enum 2) and 2 strict-only
fixtures (macro imports in blocks, below).

Fixed classes, with the agent time (`date -u` at start and end of each class, commit per class) and the
Drupal-subset gain:

| class | time (UTC) | minutes | subset gain |
|---|---|---:|---:|
| strict_variables classification (PHP strict on/off run) | 07:03–07:06 | 3 | (−9 from the subset) |
| PHP arithmetic (`+ - * / // % **` with numeric strings, int overflow), `-1**0`, number literals (`_`, exponents), bitwise operators, `'a'..'z'`, spread in arrays/hashes/calls | 07:07–07:11 | 4 | +12 |
| arrow functions as values (1–3 parameters, values through a namespace), `reduce`, `find`, `invoke`, `sort(arrow)`, `column`, `has some`/`has every`, `map`/`filter` keep keys | 07:11–07:13 | 2 | +10 |
| escaping strategies `js`, `css`, `url`, `html_attr`, `html_attr_relaxed`; `{% autoescape 'js' %}`; `autoescape` option with a strategy or `name`; explicit `|escape` escapes markup again (Drupal `escapeFilter()`); `pre_escape` of `nl2br`/`spaceless` | 07:13–07:17 | 4 | +11 |
| filters: named arguments by signature (+ required/unknown argument errors), `batch`, `split`, `url_encode` of arrays, `reverse(preserve_keys)`, `round`, `number_format`, `striptags(allowed)`, `trim` (safe strings, side check), `shuffle`, `random`, `cycle` on empty | 07:17–07:20 | 3 | +18 |
| compile-time checks (CorrectnessNodeVisitor: output outside blocks in a child, block under a tag, `extends` in a block/macro), macro argument checks, reserved names, `defined` on complex expressions | 07:20–07:22 | 2 | +13 |
| `loop.parent`, `{% with %}` (any mapping, `only`, globals) — the S1 probe `s1-loops` is identical now | 07:22–07:24 | 2 | +5 |
| `extends [list]`, `block(name, template)`, `source()`, embed `ignore missing` | 07:24–07:25 | 1 | +9 |
| `matches` (preg_match on fancy-regex) | 07:25–07:27 | 1 | +4 |
| variadic macros (`...rest`, implicit `varargs`, named extra arguments) | 07:27–07:28 | 1 | +5 |
| dynamic macro names `m.(name)()`, calls without parentheses, `defined` on macros | 07:28–07:29 | 1 | +7 |
| include variables must be iterable, `defined` on `obj.(name)` | 07:29–07:30 | 1 | +2 |
| a child template prints no whitespace outside blocks | 07:34–07:34 | 1 | +1 |
| embedder API for rupal-theme (not a fixture class; see below) | 07:31–07:34 | 3 | theme goldens default_admin 81 → 83/85 |

Total round 2: about 31 minutes of agent time (by `date -u`) for +96 Drupal-subset fixtures, plus 3 minutes
of API work. The minutes are rounded and include the checks before each commit.

### Failure classes now (Drupal subset, 17 fixtures)

| # | class | fix | estimate |
|---:|---|---|---|
| 6 | PHP objects that the JSON data cannot carry: `stdClass` vs array (`iterable`, `replace` error), the class of an `ArrayObject` (`constant('X', object)` ×3), `Markup` safe only for some strategies | encode these objects in `data.php` (markers) and support them in the runner | 1–2 h, mostly data |
| 2 | `date` filter/function with time zones | needs a time zone database (chrono-tz) and PHP `date()` formats; Drupal uses `format_date` (a service) | 2–3 h |
| 2 | `_context` (`for k in _context`, with Twig's `_parent` key and key order) | a `__context()` with Twig's order; contrib only | 1 h |
| 2 | `block()` from `parent()` renders the child's override (`block_expr`) | MiniJinja's block stack: needs `render_block` from the root template | 1–2 h, engine internals |
| 2 | a block inside a capturing `set` at the root of a child template (`capturing_block`) | render the block in place and register it | 1–2 h |
| 2 | macro imports scoped to blocks (`from_nested_blocks`, `import_local_override`) | per-block import scopes in the translator | 1 h |
| 1 | `convert_encoding` to ISO-2022-JP and back | an encoder (encoding_rs) and byte values | 1 h, not used by Drupal |

Projection: **95 % of the Drupal subset is reached** (341/358 = 95.3 %; the threshold is 341). The rest is 7
classes / 17 fixtures; about half of them (6) are limits of the PHP-to-JSON data, not of the translator.
100 % of the subset is an estimated 8–12 hours more; two classes (`block_expr`, `capturing_block`) touch
MiniJinja's inheritance model and are the only ones where the translator approach itself is the risk.

### Embedder API (for rupal-theme)

- `TwigEngine::set_render_callback(Arc<RenderCallback>)`: renders arrays that templates print
  (`{{ content }}`, `render_var()`, `|render`, render arrays in `|t` arguments and in `|escape`). Arrays stay
  plain maps/lists, so `|without`, loops, `is empty` and filters work before they print. `Ok(None)` uses the
  built-in renderer. The callback is active for the duration of `TwigEngine::render()` (thread-local).
- `set_attach_library_callback`, `set_active_theme(name, path)`, `set_url_callback` (`path()`: relative,
  `url()`: absolute), `add_global`, `set_auto_escape_strategy`.
- `link(text, url)`: `url` is a `Url` (the generated string) or a `LinkUrl` (string plus the
  attributes of `LinkGenerator::generate()`: the URL's `attributes` option and, with
  `set_active_class`, `data-drupal-link-query` / `data-drupal-link-system-path`; rupal-theme makes
  it). Floats print as PHP `(string)` (`rupal_php_compat::float_to_string`, `1.0E+14`).
- A method call on null is null (`attributes.addClass()` when `attributes` is null), like Twig with
  `strict_variables` off.
- Re-exports: `Object`, `ObjectRepr`, `Enumerator`, `Kwargs`, `Rest`, `ValueKind`, `Error`, `ErrorKind`, `State`
  (embedders need no direct MiniJinja dependency).

### Round 1 results (2026-12-02)

Before the fixes of this task: **199 / 441 = 45.1 %** (488 fixtures, 47 skipped). After: **259 / 441 = 58.7 %**.
Drupal-relevant subset (fixtures without the features in the second table): **245 / 368 = 66.6 %** (before: 187 / 371 = 50.4 %).

| category | total | skip | pass | fail | rate before | rate now |
|---|---:|---:|---:|---:|---:|---:|
| autoescape | 18 | 1 | 7 | 10 | 17.6 % | 41.2 % |
| embed | 9 | 0 | 6 | 3 | 0.0 % | 66.7 % |
| exceptions | 14 | 0 | 6 | 8 | 42.9 % | 42.9 % |
| expressions | 55 | 9 | 31 | 15 | 63.0 % | 67.4 % |
| filters | 72 | 17 | 25 | 30 | 38.2 % | 45.5 % |
| functions | 70 | 6 | 38 | 26 | 32.8 % | 59.4 % |
| macros | 70 | 0 | 49 | 21 | 45.7 % | 70.0 % |
| operators | 5 | 0 | 3 | 2 | 60.0 % | 60.0 % |
| other (regression, whitespace, extensions) | 18 | 2 | 11 | 5 | 56.2 % | 68.8 % |
| sandbox | 4 | 0 | 0 | 4 | 0.0 % | 0.0 % |
| tags | 127 | 5 | 76 | 46 | 56.6 % | 62.3 % |
| tests | 26 | 7 | 7 | 12 | 31.6 % | 36.8 % |
| **all** | **488** | **47** | **259** | **182** | **45.1 %** | **58.7 %** |

Categories: `tags/autoescape` and `autoescape/` → autoescape, `tags/embed` → embed, `tags/sandbox` → sandbox,
`tags/macro` and `macros/` → macros, other `tags/*` → tags.

Features that Drupal 12 core templates do not use (grep over the 587 non-test `core/**/*.twig`: 0 files each).
The runner reports them separately:

| feature | fixtures | pass |
|---|---:|---:|
| `{% use %}` | 21 | 0 |
| test-harness extensions (`Twig\Tests\TwigTestExtension`: `§`, `*_path`, `static_call`, ...) | 19 | 0 |
| `{% guard %}` | 6 | 0 |
| `template_from_string()` (StringLoaderExtension, not in Drupal) | 5 | 0 |
| `enum()`, `enum_cases()` | 10 | 8 (exception cases) |
| `{% sandbox %}` | 4 | 0 |
| `{% deprecated %}` | 4 | 4 |
| `include(..., sandboxed)` | 3 | 2 |
| `dump()` (DebugExtension, only with Twig debug) | 2 | 0 |

Core does use: `block()` (3 templates, `block('label') is defined`), `source()` (2), `_self.macro()` (1),
`random()` (2), `|map`/`|filter` with one-parameter arrows (3), `attribute()` (21), `include()` (27).
Core does not use `matches`, `_context`, `has some/every`, spread or `{% with %}` (contrib may).

Skipped (47 fixtures): 30 with PHP objects with methods (`TwigTestFoo` 10, `DateTime`/`DateTimeImmutable`/`DateInterval` 6, iterators and stubs), 10 data sections
that need `$twig` (data-eval error), 5 non-UTF-8 strings, 2 `--CONDITION--` false on PHP 8.5, ... (the report
lists all).

### Round 1 failure classes (fixtures)

| # | class | Drupal relevance / next step |
|---:|---|---|
| 29 | expected an exception, rendered | mostly `strict_variables` (fixtures use `true`, Drupal `false`) and compile-time checks Twig does (macro argument names, `extends` in blocks, content outside blocks in a child). Add a strict mode option; port the checks. |
| 29 | output mismatch | escaping strategies `js`/`css`/`url`/`html_attr`, `loop.parent`, `**` with negative/float results, `split`/`batch` edge cases, `url_encode` of arrays, `iterable` test, printing arrays (Drupal renders arrays as render arrays: intended difference) |
| 21 | `{% use %}` | not used by Drupal |
| 6 | dynamic macro call `macros.(name)()` / call without parentheses | rare |
| 6 | `{% guard %}` | not used by Drupal |
| 4 | arrow functions with two parameters (`(v, k) => ...`), `reduce` | core uses one-parameter arrows only |
| 4 | macro varargs `...` | rare |
| 4 | `§` and other non-ASCII names | test extension |
| 4 | `matches` operator (needs a PCRE-compatible regex) | not in core; contrib: later |
| 3 | `extends [list]` | rare |
| 3 | `~` vs `+`/`-` precedence with strings | PHP numeric strings in `+` |
| 3 | spread `...` | rare |
| 2 | `_context` | not in core; contrib: later |

### Round 1 fixes (199 → 259)

- `{% autoescape false %}` and the `autoescape: false` option print unescaped: the formatter checks
  `State::auto_escape()` (before, it always escaped). `TwigEngine::set_auto_escape()`.
- `from _self import a as b` (alias = variable for the hoisted macro), `_self.macro()` calls.
- `lower`, `upper`, `title`, `format` cast `null` to `''` (MiniJinja's own filters printed `none`).
- `starts with` / `ends with` are true only for two strings (`__starts_with`, `__ends_with`).
- `{% verbatim %}` keeps the newline after `%}` (Twig's raw-data regexes do not eat it).
- `block('name')` → `State::render_block()`; `block('name') is defined` → render probe.
- `include_only()`, `include()` with a list of names (first existing), `variables:` named argument, `sandboxed:`
  accepted (no effect: Drupal sandboxes all templates).

### Format details (IntegrationTestCase)

- Template bodies start right after the `--TEMPLATE--` line (the leading newline is part of the template).
- In the `--EXPECT--` form, the **last** template loses one trailing `"\n"`: `parseTemplates()` ends it with `$`,
  which matches before a final newline in PCRE without the `D` modifier. Missing this adds an extra blank line
  to every `include`/`embed` output.
- In the `--EXCEPTION--` form, trailing whitespace of the templates is not part of them.
- Case `i` appends `i` spaces to every template (forces recompilation in PHP).
- Default options of the fixtures: `strict_variables: true` (Drupal: `false`), `autoescape: 'html'`.

## Sandbox

Drupal enables Twig's sandbox for **every** template (`TwigEnvironment`: `new SandboxExtension(new
TwigSandboxPolicy(), TRUE)`), not only for `inline_template`. `TwigSandboxPolicy` allows all tags, filters,
functions and properties. It checks only method calls on objects: allowed when the object is an instance of an
allowed class (`Drupal\Core\Template\Attribute`, `Twig\Extra\Html\Cva`), the method is in the allowed list
(`id`, `label`, `bundle`, `get`, `__toString`, `toString`), starts with an allowed prefix (`get`, `has`, `is`;
plain `str_starts_with`, so `issue()` passes), or has `#[TwigAllowed]`. Settings `twig_sandbox_allowed_classes`,
`twig_sandbox_allowed_methods`, `twig_sandbox_allowed_prefixes` replace the defaults.

Rupal design (`sandbox.rs`):

- `TwigObject` (trait): a Rust value that templates see as a PHP object: `php_class()`, `instance_of()`,
  `property()` (public or magic properties), `methods()` (declared names), `twig_allowed()`, `call()`.
  `call()` returns `TwigReturn::Value` or `TwigReturn::Object` (another host object).
- `HostObject` (the MiniJinja object) always carries an `Arc<SandboxPolicy>`. It resolves `obj.name` like
  `CoreExtension::getAttribute()`: property first, then methods `name`, `getName`, `isName`, `hasName`
  (case-insensitive); `obj.name(args)` the same without the property step. Every resolved method goes through
  `SandboxPolicy::check_method_allowed()` with the declared method name (so `probe.DELETE()` reports
  `"delete"`, like PHP). Returned objects are wrapped with the **same** policy, so no path through the object
  graph escapes it. Printing checks `__toString`.
- A forbidden call fails the render with a MiniJinja error whose detail starts with `SecurityError: ` and whose
  source is `SecurityError` (message identical to PHP: `Calling "delete" method on a "X" object is not
  allowed.`); `security_error_message(&err)` extracts it. In `get_value()` (no error channel in MiniJinja) the
  error becomes an invalid value that fails when the template uses it.
- `TwigEngine` has a policy (default `SandboxPolicy::drupal_default()`; `set_sandbox_policy()` for
  settings); `engine.host_object(obj)` wraps objects for the context.

Golden tests (`tests/fixtures/sandbox/generate.sh` → `sandbox.json`, PHP Drupal 12.0.0-rc1):

- 25 inline templates (`#type => inline_template` through the real renderer) on an entity-like probe class:
  **19 allowed with identical output, 6 forbidden with identical `SecurityError` message** (25/25).
- 100 direct `checkMethodAllowed()` calls under 5 settings sets: 100/100 in class (allowed/forbidden);
  identical messages except 5 calls for methods that do not exist, where PHP throws `ReflectionException`
  (templates never reach that: Twig resolves the method first).

Gaps: `Attribute` and `Url` are not `TwigObject`s; their methods are always allowed (true for `Attribute` with
the default policy; `Url::setAbsolute()` etc. would be forbidden in PHP). Entities, field item lists and other
host objects must implement `TwigObject` when they are exposed to templates (owners: rupal-entity,
rupal-render). `checkSecurity`/`checkPropertyAllowed` are empty in Drupal, so there is nothing to port.
`Display` of a `HostObject` whose `__toString` is forbidden renders `""` (only reachable with custom settings
through `~` concatenation; printing reports the error).
