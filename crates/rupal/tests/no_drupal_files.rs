//! Guard (phase 13.1): Rupal runs without
//! any Drupal file.
//!
//! The test scans the non-test source of every crate in `crates/*` and
//! `modules/*` for code that reads a Drupal file (the docroot, `core/...`
//! paths, Twig templates, Drupal YAML definition files, config directories,
//! `.po` translations, embedded copies) and compares the count of matching
//! lines per file and kind with the committed allowlist
//! `docs/guides/independence-allowlist.txt`.
//!
//! - A new file or kind, or a higher count: the test fails. Do not add a
//!   read of a Drupal file; write the Rust declaration or Rupal's own file
//!   (`docs/guides/independence.md`).
//! - A lower count: the test fails too (the allowlist is a ratchet) and
//!   prints the command that rewrites it:
//!   `RUPAL_INDEPENDENCE_UPDATE=1 cargo test -p rupal --test no_drupal_files`.
//!
//! What is scanned: `src/**/*.rs` and `build.rs` without comments and without
//! items under `#[cfg(test)]`; scripts (`.py`, `.php`, `.sh`, `.js`) outside
//! `tests/` (kind `generator`); files outside `tests/` whose names are
//! Drupal file names (kind `copied`). Not scanned: `tests/`, `benches/`,
//! `examples/` of a crate, `fuzz/`, `parity/`, `scripts/`, and the test-only
//! crate `crates/rupal-test-support` (the oracle tier), which
//! [`test_support_is_only_a_dev_dependency`] keeps out of every build.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const ALLOWLIST: &str = "docs/guides/independence-allowlist.txt";
/// The test-only crate of the oracle tier: not scanned, never linked.
const TEST_SUPPORT: &str = "crates/rupal-test-support";
const UPDATE_ENV: &str = "RUPAL_INDEPENDENCE_UPDATE";

/// `(kind, pattern)` for lines of Rust code (comments removed, string
/// literals kept). One line counts once per kind.
const RUST_KINDS: &[(&str, &str)] = &[
    // The docroot and the Drupal source checkout passed around.
    (
        "docroot",
        r"\bdocroot\b|\bdrupal_root\b|\bcore_dir\b|RUPAL_DRUPAL_ROOT|tmp/drupal",
    ),
    // Paths below `core/` of the docroot (files, directories, URLs of core
    // assets).
    (
        "core-path",
        r"core/(modules|themes|profiles|misc|assets|lib|config|help_topics|includes|recipes|scripts)\b",
    ),
    // Twig templates (`*.html.twig`, SDC `*.twig`).
    ("twig", r"\.twig\b"),
    ("libraries", r"\.libraries\.yml"),
    ("routing", r"\.routing\.yml"),
    ("info", r"\.info\.yml"),
    ("links", r"\blinks\.(menu|task|action|contextual)\b"),
    ("services", r"\.services\.yml"),
    ("permissions", r"\.permissions\.yml"),
    ("breakpoints", r"\.breakpoints\.yml"),
    ("ckeditor5", r"\.ckeditor5\.yml"),
    ("icons", r"\.icons\.yml"),
    ("sdc", r"\.component\.yml"),
    // Config schema and default config directories of extensions.
    (
        "config-dir",
        r#"config/(schema|install|optional)\b|join\("config"\)|\.schema\.yml"#,
    ),
    // PHP source of the docroot (`*.install`, `*.post_update.php`, `*.module`,
    // class files scanned for attributes, `core/lib/Drupal.php`).
    (
        "php-source",
        r#"\.(post_update|api)\.php|ends_with\("\.(php|module|install)"\)|\}\.(install|module)"|Drupal\.php""#,
    ),
    // Interface translations of the docroot (`translations://`, `*.po`).
    ("po", r#"translations://|\.po""#),
    // Files compiled into the binary (copies or data derived from Drupal).
    ("embed", r"\binclude_(str|bytes)!"),
];

/// Names of Drupal core asset libraries (`core/drupal.dialog.ajax`): each
/// attachment makes the asset resolver read `core/core.libraries.yml` and
/// serve core's JS and CSS.
const CORE_LIBRARY: &str = r#""core/([A-Za-z0-9_.{}-]+)""#;

/// Scripts that generate Rupal data from the Drupal source.
const GENERATOR: &str = r"tmp/drupal|RUPAL_DRUPAL_ROOT|docroot|drupal_root|core/(modules|themes|profiles|lib|misc|assets)\b";

/// File names of Drupal files (copied into a crate).
const COPIED: &str = r"\.(html\.twig|twig|info\.yml|libraries\.yml|services\.yml|routing\.yml|schema\.yml|permissions\.yml|breakpoints\.yml|ckeditor5\.yml|icons\.yml|component\.yml|pcss\.css|po)$|\.links\.[a-z]+\.yml$";

/// Directory names below `core/` that are paths, not library names.
const CORE_DIRS: &[&str] = &[
    "modules",
    "themes",
    "profiles",
    "misc",
    "assets",
    "lib",
    "config",
    "help_topics",
    "includes",
    "recipes",
    "scripts",
];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Rust source with comments replaced by spaces. `in_str[i]` is true for
/// the characters of string and char literals (their braces do not count).
fn lex(text: &str) -> (Vec<char>, Vec<bool>) {
    let s: Vec<char> = text.chars().collect();
    let n = s.len();
    let mut out = s.clone();
    let mut in_str = vec![false; n];
    let blank = |out: &mut Vec<char>, from: usize, to: usize| {
        for c in out.iter_mut().take(to).skip(from) {
            if *c != '\n' {
                *c = ' ';
            }
        }
    };
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = 0;
    while i < n {
        let c = s[i];
        let next = s.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            let mut j = i;
            while j < n && s[j] != '\n' {
                j += 1;
            }
            blank(&mut out, i, j);
            i = j;
            continue;
        }
        if c == '/' && next == Some('*') {
            let (mut j, mut depth) = (i + 2, 1);
            while j < n && depth > 0 {
                if s[j] == '/' && s.get(j + 1) == Some(&'*') {
                    depth += 1;
                    j += 2;
                } else if s[j] == '*' && s.get(j + 1) == Some(&'/') {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(&mut out, i, j);
            i = j;
            continue;
        }
        // Raw strings: r"..", r#".."#, br"..".
        if (c == 'r' || (c == 'b' && next == Some('r'))) && (i == 0 || !ident(s[i - 1])) {
            let mut j = if c == 'b' { i + 2 } else { i + 1 };
            let mut hashes = 0;
            while j < n && s[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < n && s[j] == '"' {
                let start = i;
                j += 1;
                loop {
                    if j >= n {
                        break;
                    }
                    if s[j] == '"' && (0..hashes).all(|h| s.get(j + 1 + h) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                for flag in in_str.iter_mut().take(j).skip(start) {
                    *flag = true;
                }
                i = j;
                continue;
            }
        }
        if c == '"' {
            let start = i;
            let mut j = i + 1;
            while j < n && s[j] != '"' {
                j += if s[j] == '\\' { 2 } else { 1 };
            }
            j = (j + 1).min(n);
            for flag in in_str.iter_mut().take(j).skip(start) {
                *flag = true;
            }
            i = j;
            continue;
        }
        if c == '\'' {
            // A char literal ('x', '\n', '\u{..}'); else a lifetime.
            let end = if next == Some('\\') {
                (i + 2..n.min(i + 12)).find(|&j| s[j] == '\'')
            } else if s.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            if let Some(end) = end {
                for flag in in_str.iter_mut().take(end + 1).skip(i) {
                    *flag = true;
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    (out, in_str)
}

/// The code lines of a Rust file: comments removed, items under
/// `#[cfg(test)]` removed.
fn code_lines(text: &str) -> Vec<String> {
    code_lines_of(text, Build::All)
}

/// Which code a scan sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Build {
    /// Every non-test line, the `drupal-themes` code included (the
    /// allowlist).
    All,
    /// The default feature set of the `rupal` binary: items and attributes
    /// under `#[cfg(feature = "drupal-themes")]` (and `cfg(any(test, ..))`
    /// of it) are removed too.
    Default,
}

/// The cargo feature of the legacy Drupal-theme path.
const FEATURE: &str = "drupal-themes";

/// What an attribute removes from a build.
enum Gate {
    /// The attribute and the item that follows it (`#[cfg(test)]`); the
    /// attribute ends before this index.
    Item(usize),
    /// Only the attribute (`#[cfg_attr(feature = "drupal-themes", ..)]`).
    Attribute(usize),
}

/// The attribute at `i` that removes code from `build`: `#[cfg(test)]`, and
/// in [`Build::Default`] every `#[cfg(..)]`/`#[cfg_attr(..)]` whose
/// predicate needs the feature (`feature = "drupal-themes"` outside a
/// `not(..)`).
fn gated_attribute(code: &[char], in_str: &[bool], i: usize, build: Build) -> Option<Gate> {
    let starts = |m: &str| {
        let m: Vec<char> = m.chars().collect();
        i + m.len() <= code.len() && code[i..i + m.len()] == m[..]
    };
    if in_str[i] || code[i] != '#' {
        return None;
    }
    if starts("#[cfg(test)]") {
        return Some(Gate::Item(i + "#[cfg(test)]".len()));
    }
    if build == Build::All || !(starts("#[cfg(") || starts("#[cfg_attr(")) {
        return None;
    }
    // The attribute up to its closing `]` (string literals do not count).
    let (mut j, mut depth) = (i + 1, 0usize);
    while j < code.len() {
        if !in_str[j] {
            match code[j] {
                '[' | '(' => depth += 1,
                ']' | ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && code[j] == ']' {
                        break;
                    }
                }
                _ => {}
            }
        }
        j += 1;
    }
    let attr: String = code[i..j.min(code.len())].iter().collect();
    if !cfg_needs_feature(&attr) {
        return None;
    }
    let end = (j + 1).min(code.len());
    Some(if starts("#[cfg_attr(") {
        Gate::Attribute(end)
    } else {
        Gate::Item(end)
    })
}

/// Whether a `#[cfg(..)]` predicate holds only with the feature: it names
/// `feature = "drupal-themes"` outside `not(..)`, and is not an `any(..)`
/// with a branch that holds without it (other than `test`).
fn cfg_needs_feature(attr: &str) -> bool {
    let flat: String = attr.chars().filter(|c| !c.is_whitespace()).collect();
    let feature = format!("feature=\"{FEATURE}\"");
    if !flat.contains(&feature) || flat.contains(&format!("not({feature}")) {
        return false;
    }
    if let Some(rest) = flat
        .strip_prefix("#[cfg(any(")
        .or_else(|| flat.strip_prefix("#[cfg_attr(any("))
    {
        // any(test, feature = ..) holds in a test build only.
        let inner = rest.split("))").next().unwrap_or_default();
        return inner
            .split(',')
            .all(|b| b == "test" || b == feature.as_str());
    }
    true
}

/// The code lines of a Rust file in `build`: comments removed, gated items
/// removed.
fn code_lines_of(text: &str, build: Build) -> Vec<String> {
    let (mut code, in_str) = lex(text);
    let mut i = 0;
    while i < code.len() {
        let end = match gated_attribute(&code, &in_str, i, build) {
            None => {
                i += 1;
                continue;
            }
            Some(Gate::Attribute(end)) => {
                for c in code.iter_mut().take(end).skip(i) {
                    if *c != '\n' {
                        *c = ' ';
                    }
                }
                i = end;
                continue;
            }
            Some(Gate::Item(end)) => end,
        };
        // Skip the attributed item: up to `;` before any `{`, or to the
        // matching `}`.
        let mut j = end;
        let mut depth = 0usize;
        while j < code.len() {
            if !in_str[j] {
                match code[j] {
                    '{' => depth += 1,
                    '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    ';' if depth == 0 => {
                        j += 1;
                        break;
                    }
                    _ => {}
                }
            }
            j += 1;
        }
        for c in code.iter_mut().take(j).skip(i) {
            if *c != '\n' {
                *c = ' ';
            }
        }
        i = j;
    }
    code.into_iter()
        .collect::<String>()
        .split('\n')
        .map(str::to_owned)
        .collect()
}

/// `(path, kind) -> count`, and the matching lines for the report.
type Counts = BTreeMap<(String, String), usize>;

struct Scanner {
    rust: Vec<(&'static str, Regex)>,
    core_library: Regex,
    generator: Regex,
    copied: Regex,
    /// Embedded files that are Rupal's own (allowlist lines `own <name>`).
    own: Vec<String>,
    /// Which code the scan sees.
    build: Build,
}

impl Scanner {
    fn new(own: Vec<String>) -> Self {
        Self::for_build(own, Build::All)
    }

    fn for_build(own: Vec<String>, build: Build) -> Self {
        Self {
            build,
            rust: RUST_KINDS
                .iter()
                .map(|(k, p)| (*k, Regex::new(p).unwrap()))
                .collect(),
            core_library: Regex::new(CORE_LIBRARY).unwrap(),
            generator: Regex::new(GENERATOR).unwrap(),
            copied: Regex::new(COPIED).unwrap(),
            own,
        }
    }

    /// The module files of a crate that the build does not compile: the
    /// files of `mod x;` declarations that only the feature compiles
    /// (`#[cfg(feature = "drupal-themes")] mod legacy;`), and files whose
    /// inner attribute gates them (`#![cfg(feature = "drupal-themes")]`).
    /// Paths end with `/` for a module directory.
    fn gated_files(&self, dir: &Path) -> Vec<PathBuf> {
        if self.build == Build::All {
            return Vec::new();
        }
        let decl = Regex::new(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;").unwrap();
        let inner =
            Regex::new(&format!(r#"#!\[cfg\(\s*feature\s*=\s*"{FEATURE}"\s*\)\]"#)).unwrap();
        let mut gated = Vec::new();
        let mut stack = vec![dir.join("src")];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                let (lexed, _) = lex(&text);
                let lexed: String = lexed.into_iter().collect();
                if inner.is_match(&lexed) {
                    gated.push(path.clone());
                }
                let all: String = code_lines_of(&text, Build::All).join("\n");
                let default: String = code_lines_of(&text, Build::Default).join("\n");
                let kept: BTreeSet<String> = decl
                    .captures_iter(&default)
                    .map(|c| c[1].to_owned())
                    .collect();
                let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                let parent = path.parent().unwrap();
                let base = if matches!(stem.as_str(), "lib" | "main" | "mod") {
                    parent.to_path_buf()
                } else {
                    parent.join(&stem)
                };
                for c in decl.captures_iter(&all) {
                    if !kept.contains(&c[1]) {
                        gated.push(base.join(format!("{}.rs", &c[1])));
                        let mut sub = base.join(&c[1]).into_os_string();
                        sub.push("/");
                        gated.push(PathBuf::from(sub));
                    }
                }
            }
        }
        gated
    }

    /// The kinds that one line of Rust code matches.
    fn rust_line(&self, line: &str) -> BTreeSet<&'static str> {
        let mut kinds = BTreeSet::new();
        for (kind, re) in &self.rust {
            if re.is_match(line) {
                if *kind == "embed" && self.own.iter().any(|o| line.contains(o.as_str())) {
                    continue;
                }
                kinds.insert(*kind);
            }
        }
        if self
            .core_library
            .captures_iter(line)
            .any(|c| !CORE_DIRS.contains(&c[1].split('/').next().unwrap_or_default()))
        {
            kinds.insert("core-library");
        }
        kinds
    }

    fn scan_rust(&self, rel: &str, text: &str, counts: &mut Counts, lines: &mut Vec<String>) {
        for (n, line) in code_lines_of(text, self.build).iter().enumerate() {
            for kind in self.rust_line(line) {
                *counts.entry((rel.to_owned(), kind.to_owned())).or_default() += 1;
                lines.push(format!("{rel}:{}: [{kind}] {}", n + 1, line.trim()));
            }
        }
    }

    fn scan_crate(&self, root: &Path, dir: &Path, counts: &mut Counts, lines: &mut Vec<String>) {
        let gated = self.gated_files(dir);
        let is_gated = |p: &Path| {
            gated.iter().any(|g| {
                let g = g.to_string_lossy();
                match g.strip_suffix('/') {
                    Some(d) => p.starts_with(d),
                    None => p == Path::new(g.as_ref()),
                }
            })
        };
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    let top = d == dir;
                    if name.starts_with('.')
                        || name.starts_with("target")
                        || (top && matches!(name.as_str(), "tests" | "benches" | "examples"))
                    {
                        continue;
                    }
                    stack.push(path);
                    continue;
                }
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if name.ends_with(".rs") {
                    if is_gated(&path) {
                        continue;
                    }
                    let text = std::fs::read_to_string(&path).unwrap();
                    self.scan_rust(&rel, &text, counts, lines);
                } else if self.copied.is_match(&name) {
                    *counts.entry((rel.clone(), "copied".into())).or_default() += 1;
                    lines.push(format!("{rel}: [copied]"));
                } else if [".py", ".php", ".sh", ".js"]
                    .iter()
                    .any(|e| name.ends_with(e))
                {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for (n, line) in text.lines().enumerate() {
                        if self.generator.is_match(line) {
                            *counts.entry((rel.clone(), "generator".into())).or_default() += 1;
                            lines.push(format!("{rel}:{}: [generator] {}", n + 1, line.trim()));
                        }
                    }
                }
            }
        }
    }

    fn scan_workspace(&self, root: &Path) -> (Counts, Vec<String>) {
        let (mut counts, mut lines) = (Counts::new(), Vec::new());
        let feature_only = match self.build {
            Build::All => BTreeSet::new(),
            Build::Default => feature_only_crates(root),
        };
        for top in ["crates", "modules", "themes"] {
            let mut crates: Vec<PathBuf> = std::fs::read_dir(root.join(top))
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("Cargo.toml").is_file())
                .filter(|p| !p.ends_with(TEST_SUPPORT))
                .filter(|p| !feature_only.contains(&package_name(p)))
                .collect();
            crates.sort();
            for dir in crates {
                self.scan_crate(root, &dir, &mut counts, &mut lines);
            }
        }
        lines.sort();
        (counts, lines)
    }
}

/// The package name of the crate in `dir`.
fn package_name(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    text.lines()
        .find_map(|l| {
            let l = l.trim();
            let v = l.strip_prefix("name")?.trim_start().strip_prefix('=')?;
            Some(v.trim().trim_matches('"').to_owned())
        })
        .unwrap_or_default()
}

/// The workspace crates that only the feature links: every
/// `[dependencies]`/`[build-dependencies]` entry on them in the workspace is
/// `optional = true` (`rupal-asset`, Drupal's library system).
fn feature_only_crates(root: &Path) -> BTreeSet<String> {
    let (mut optional, mut required) = (BTreeSet::new(), BTreeSet::new());
    for top in ["crates", "modules", "themes"] {
        for entry in std::fs::read_dir(root.join(top)).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("Cargo.toml")) else {
                continue;
            };
            let mut section = String::new();
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    section = line.to_owned();
                    continue;
                }
                let build = section == "[dependencies]"
                    || section == "[build-dependencies]"
                    || (section.starts_with("[target.") && !section.contains("dev-dependencies"));
                let Some((name, spec)) = line.split_once('=') else {
                    continue;
                };
                let name = name.trim().to_owned();
                if !build || !name.starts_with("rupal") {
                    continue;
                }
                if spec.contains("optional = true") || spec.contains("optional=true") {
                    optional.insert(name);
                } else {
                    required.insert(name);
                }
            }
        }
    }
    optional.difference(&required).cloned().collect()
}

/// The allowlist: counts and `own` entries.
fn read_allowlist(text: &str) -> (Counts, Vec<String>) {
    let (mut counts, mut own) = (Counts::new(), Vec::new());
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["own", name] => own.push((*name).to_owned()),
            [count, kind, path] => {
                let count = count
                    .parse()
                    .unwrap_or_else(|_| panic!("{ALLOWLIST}: bad count in `{line}`"));
                counts.insert(((*path).to_owned(), (*kind).to_owned()), count);
            }
            _ => panic!("{ALLOWLIST}: bad line `{line}`"),
        }
    }
    (counts, own)
}

fn write_allowlist(old: &str, counts: &Counts) -> String {
    let mut out = String::new();
    for line in old.lines() {
        let t = line.trim();
        if t.starts_with("# total:") {
            continue;
        }
        if t.starts_with('#') || t.starts_with("own ") || t.is_empty() {
            if t.is_empty() && out.ends_with("\n\n") {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    let total: usize = counts.values().sum();
    let _ = writeln!(out, "# total: {total}");
    for ((path, kind), count) in counts {
        let _ = writeln!(out, "{count}\t{kind}\t{path}");
    }
    out
}

#[test]
fn no_new_reads_of_drupal_files() {
    let root = workspace_root();
    let list_path = root.join(ALLOWLIST);
    let old = std::fs::read_to_string(&list_path).unwrap_or_default();
    let (allowed, own) = read_allowlist(&old);
    let scanner = Scanner::new(own);
    let (counts, lines) = scanner.scan_workspace(&root);

    if std::env::var_os(UPDATE_ENV).is_some() {
        std::fs::write(&list_path, write_allowlist(&old, &counts)).unwrap();
        if let Some(report) = std::env::var_os("RUPAL_INDEPENDENCE_REPORT") {
            std::fs::write(report, lines.join("\n") + "\n").unwrap();
        }
        return;
    }

    let mut grown: Vec<(&str, &str, usize, usize)> = Vec::new();
    let mut shrunk = Vec::new();
    for (key, &count) in &counts {
        let limit = allowed.get(key).copied().unwrap_or(0);
        if count > limit {
            grown.push((&key.0, &key.1, count, limit));
        } else if count < limit {
            shrunk.push(format!(
                "  {}  [{}]: {count} (allowlist {limit})",
                key.0, key.1
            ));
        }
    }
    for (key, &limit) in &allowed {
        if !counts.contains_key(key) {
            shrunk.push(format!("  {}  [{}]: 0 (allowlist {limit})", key.0, key.1));
        }
    }
    let mut msg = String::new();
    if !grown.is_empty() {
        let _ = writeln!(
            msg,
            "New reads of Drupal files (docs/guides/independence.md).\n\
             Rupal runs without Drupal files: declare the data in Rust or ship Rupal's own \
             file instead."
        );
        for (path, kind, count, limit) in &grown {
            let _ = writeln!(msg, "  {path}  [{kind}]: {count} (allowed {limit})");
            let tag = format!("[{kind}]");
            for line in lines
                .iter()
                .filter(|l| l.starts_with(&format!("{path}:")) && l.contains(&tag))
            {
                let _ = writeln!(msg, "      {line}");
            }
        }
    }
    if !shrunk.is_empty() {
        let _ = write!(
            msg,
            "\nFewer reads of Drupal files than the allowlist says (good). Lower the \
             allowlist:\n  {UPDATE_ENV}=1 cargo test -p rupal --test no_drupal_files\n\
             and commit {ALLOWLIST}.\n{}\n",
            shrunk.join("\n")
        );
    }
    assert!(msg.is_empty(), "{msg}");
}

/// The default build: the code that `cargo build -p
/// rupal-cli` compiles, without the `drupal-themes` feature, has 0 lines of
/// every kind. The legacy Drupal-theme path (items under
/// `#[cfg(feature = "drupal-themes")]`, modules declared under it, crates that
/// only the feature links) is covered by the allowlist of
/// [`no_new_reads_of_drupal_files`].
#[test]
fn default_build_reads_no_drupal_files() {
    let root = workspace_root();
    let (_, own) =
        read_allowlist(&std::fs::read_to_string(root.join(ALLOWLIST)).unwrap_or_default());
    let scanner = Scanner::for_build(own, Build::Default);
    let (_, lines) = scanner.scan_workspace(&root);
    if let Some(report) = std::env::var_os("RUPAL_INDEPENDENCE_REPORT_DEFAULT") {
        std::fs::write(report, lines.join("\n") + "\n").unwrap();
    }
    let (reads, names) = split_names(&lines);
    assert!(
        reads.is_empty(),
        "The default build (without the `drupal-themes` feature) reads \
         Drupal files: {} lines. Put the code behind #[cfg(feature = \"drupal-themes\")] if \
         it is part of the legacy Drupal-theme path, else give it a Rupal-owned source:\n{}",
        reads.len(),
        reads.join("\n")
    );
    // Every listed name is still there (a stale entry would hide a new line
    // of its kind in the file).
    for (path, kind, needle, _) in DEFAULT_BUILD_NAMES {
        let tag = format!("[{kind}]");
        assert!(
            names.iter().any(|l| l.starts_with(&format!("{path}:"))
                && l.contains(&tag)
                && l.contains(needle)),
            "DEFAULT_BUILD_NAMES entry {path} [{kind}] `{needle}` matches no line: remove it"
        );
    }
}

/// Lines of the default build that match a kind's pattern but read no file:
/// data values and messages that Rupal keeps for PHP compatibility. `(path, kind, text of the line, why it is no read)`. The
/// library map's keys (`RUPAL_THEME_PATH_NAME_TABLES`)
/// are names too.
const DEFAULT_BUILD_NAMES: &[(&str, &str, &str, &str)] = &[
    (
        "modules/field_ui/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/field-ui",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/taxonomy/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/taxonomy",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/content_translation/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/content-translation",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/contextual/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/contextual",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/jsonapi/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/rest",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/layout_builder/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/layout-builder",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/media/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/media",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/media_library/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/media-library-module",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/rest/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/workspaces/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/workspace/overview",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/workspaces_ui/src/help.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/workspace/overview",
        "a drupal.org documentation URL of PHP's `hook_help()` text, printed on the legacy path \
         only; no file is read",
    ),
    (
        "modules/contextual/src/help.rs",
        "core-path",
        "/core/misc/icons/bebebe/pencil.svg",
        "the `src` of the sample picture in PHP's `hook_help()` text, printed on the legacy path \
         only (a Rupal theme leaves the picture out; no file is \
         read",
    ),
    (
        "modules/inline_form_errors/src/lib.rs",
        "core-path",
        "https://www.drupal.org/docs/8/core/modules/inline-form-errors",
        "the drupal.org documentation URL of PHP's `hook_help()` text (a link); no file is read",
    ),
    (
        "crates/rupal-extension/src/lib.rs",
        "info",
        ".info.yml\", self.drupal_path()",
        "PHP's `Extension::getPathname()`, a data value (`system.profile.files`, \
         `system.theme.files` state, the update module's project info); no file is read",
    ),
    (
        "crates/rupal-update/src/updatedb.rs",
        "php-source",
        "not found in file {module}.install",
        "PHP's message text of a missing update function",
    ),
    (
        "modules/locale/src/status.rs",
        "po",
        "translations://",
        "the URI of the site's own translations directory (`locale_file.uri` rows, \
         `file_translations_path`), not a Drupal file",
    ),
    (
        "modules/locale/src/export.rs",
        "po",
        "format!(\"{id}.po\")",
        "the file name of the `.po` download that the export form builds from the site's \
         `locales_*` rows (`ExportForm::submitForm()`), not a Drupal file",
    ),
    (
        "modules/locale/src/import_form.rs",
        "po",
        "translations://",
        "the upload location of the `.po` file a user imports: the site's own translations \
         directory (`ImportForm`), not a Drupal file",
    ),
    (
        "modules/locale/src/language_delete.rs",
        "po",
        "strip_suffix(\".po\")",
        "the name test of the translation files of a deleted language in the site's own \
         translations directory (`deleteTranslationFiles()`), not a Drupal file",
    ),
    (
        "crates/rupal-recipe/src/recipe.rs",
        "config-dir",
        "path.join(\"config\")",
        "the `config/` folder of the recipe being applied (input of `rupal recipe`)",
    ),
];

/// `(reads, names)` of the matching lines of the default build.
fn split_names(lines: &[String]) -> (Vec<String>, Vec<String>) {
    lines.iter().cloned().partition(|l| {
        let table = RUPAL_THEME_PATH_NAME_TABLES
            .iter()
            .any(|t| l.starts_with(&format!("{t}:")) && l.contains("[core-library]"));
        let listed = DEFAULT_BUILD_NAMES.iter().any(|(path, kind, needle, _)| {
            l.starts_with(&format!("{path}:"))
                && l.contains(&format!("[{kind}]"))
                && l.contains(needle)
        });
        !(table || listed)
    })
}

#[test]
fn default_build_scan_drops_feature_code() {
    let src = r##"
#[cfg(feature = "drupal-themes")]
fn legacy(docroot: &Path) { read(docroot.join("core/misc/drupal.js")); }
#[cfg(not(feature = "drupal-themes"))]
fn stub() {}
#[cfg(any(test, feature = "drupal-themes"))]
const T: &str = "x.html.twig";
#[cfg(any(unix, feature = "drupal-themes"))]
const U: &str = "y.html.twig";
struct Args {
    #[cfg_attr(feature = "drupal-themes", arg(alias = "docroot"))]
    site_root: PathBuf,
}
"##;
    let count = |build| {
        let scanner = Scanner::for_build(Vec::new(), build);
        let mut counts = Counts::new();
        let mut lines = Vec::new();
        scanner.scan_rust("x.rs", src, &mut counts, &mut lines);
        counts.values().sum::<usize>()
    };
    // All: docroot + core-path on one line (2), the two twig consts, the alias.
    assert_eq!(count(Build::All), 5);
    // Default: only the `any(unix, ..)` const holds without the feature.
    assert_eq!(count(Build::Default), 1);
}

/// Test code (`tests/` and `#[cfg(test)]` items) gets the Drupal source and
/// the reference site only through `rupal_test_support`: a
/// test that reads `RUPAL_DRUPAL_ROOT`, `tmp/drupal` or the reference docroot
/// itself skips silently when they are missing and escapes
/// `RUPAL_ORACLE=off|require` and `scripts/check.sh --standalone`.
#[test]
fn oracle_inputs_come_from_test_support() {
    let pattern =
        Regex::new(r"RUPAL_DRUPAL_ROOT|tmp/drupal|/home/dev/rupal-ref|RUPAL_TEST_DOCROOT").unwrap();
    let root = workspace_root();
    let mut found = Vec::new();
    let mut stack: Vec<PathBuf> = ["crates", "modules", "themes"]
        .iter()
        .map(|d| root.join(d))
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !name.starts_with('.')
                    && !name.starts_with("target")
                    && !path.ends_with(TEST_SUPPORT)
                {
                    stack.push(path);
                }
                continue;
            }
            if !name.ends_with(".rs") || path.ends_with("crates/rupal/tests/no_drupal_files.rs") {
                continue;
            }
            let rel = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(&path).unwrap();
            let (lexed, _) = lex(&text);
            let lexed: String = lexed.into_iter().collect();
            let is_test_file = rel.split('/').nth(2) == Some("tests");
            // Lines of `#[cfg(test)]` items: blank in `code_lines`.
            let code = code_lines(&text);
            for (n, line) in lexed.split('\n').enumerate() {
                let test_line = is_test_file || code.get(n).is_some_and(|c| c.trim().is_empty());
                if test_line && pattern.is_match(line) {
                    found.push(format!("  {rel}:{}: {}", n + 1, line.trim()));
                }
            }
        }
    }
    found.sort();
    assert!(
        found.is_empty(),
        "Test code reads an oracle input itself. Use \
         rupal_test_support::drupal_root() / drupal_core() / drupal_root_with() / \
         reference_docroot() / env() (crates/rupal-test-support), which skip visibly and obey \
         RUPAL_ORACLE:\n{}",
        found.join("\n")
    );
}

/// `rupal-test-support` names the Drupal source (the oracle tier): it may
/// be a `[dev-dependencies]` entry only, so no build of Rupal links it.
#[test]
fn test_support_is_only_a_dev_dependency() {
    let root = workspace_root();
    let mut wrong = Vec::new();
    let mut users = 0;
    for top in ["crates", "modules", "themes"] {
        for entry in std::fs::read_dir(root.join(top)).unwrap().flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path().join("Cargo.toml")) else {
                continue;
            };
            let mut section = String::new();
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    section = line.to_owned();
                } else if line.starts_with("rupal-test-support") {
                    if section == "[dev-dependencies]" {
                        users += 1;
                    } else {
                        wrong.push(format!("{}: {section}", entry.path().display()));
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "rupal-test-support outside [dev-dependencies]:\n{}",
        wrong.join("\n")
    );
    assert!(users > 0, "no crate uses rupal-test-support");
}

#[test]
fn scanner_skips_comments_and_test_items() {
    let scanner = Scanner::new(vec!["own.txt".into()]);
    let src = r##"
// let a = docroot.join("x.info.yml");
/* "core/modules" */
const A: &str = include_str!("own.txt");
fn f(docroot: &Path) -> PathBuf {
    docroot.join(format!("{name}.routing.yml"))
}
fn g() -> &'static str { "}" }
#[cfg(test)]
mod tests {
    fn t() { let _ = "{"; read("core/modules/node/node.info.yml"); }
}
#[cfg(test)]
use std::path::Path as _P;
fn h() { attach("core/drupal.dialog.ajax"); attach("core/modules"); }
let raw = r#"{% include "@x/y.html.twig" %}"#;
"##;
    let mut counts = Counts::new();
    let mut lines = Vec::new();
    scanner.scan_rust("x.rs", src, &mut counts, &mut lines);
    let got: BTreeMap<&str, usize> = counts.iter().map(|((_, k), c)| (k.as_str(), *c)).collect();
    let want: BTreeMap<&str, usize> = [
        ("docroot", 2),
        ("routing", 1),
        ("core-library", 1),
        ("core-path", 1),
        ("twig", 1),
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want, "{lines:#?}");
}

#[test]
fn allowlist_round_trip() {
    let mut counts = Counts::new();
    counts.insert(("crates/a/src/lib.rs".into(), "twig".into()), 3);
    let text = write_allowlist("# header\n\nown timezones.txt\n", &counts);
    let (back, own) = read_allowlist(&text);
    assert_eq!(back, counts);
    assert_eq!(own, vec!["timezones.txt".to_owned()]);
}

/// The Rupal-theme path: the code that builds the
/// templates and assets of a page in a Rupal theme. It reaches no Drupal
/// file and no part of the legacy Drupal theme path: no line of any kind
/// above, no `rupal_asset` (Drupal's library system), no `legacy_theme`.
/// Directories end with `/`.
const RUPAL_THEME_PATH: &[&str] = &[
    "crates/rupal-template/src/",
    "themes/",
    "crates/rupal-page/src/rupal_assets.rs",
    "crates/rupal-http/src/rupal_assets.rs",
    // Rupal's own help topics; Drupal's topics of a
    // Drupal theme are read by `modules/help/src/legacy.rs` only.
    "modules/help/src/topics/",
];

/// Files of the Rupal-theme path that may name Drupal libraries: the library
/// map, whose keys are the Drupal library names that server code attaches
/// (data, resolved to Rupal's libraries; never loaded).
const RUPAL_THEME_PATH_NAME_TABLES: &[&str] = &["crates/rupal-template/src/library_map.rs"];

/// References to the legacy Drupal theme path.
const LEGACY_REFERENCES: &str =
    r"\brupal_asset\b|\blegacy_theme\b|\bLibraryDiscovery\b|\bAssetResolver\b|\brupal_twig\b";

/// The lines of the Rupal-theme path files `files` ((path, text)) that read
/// a Drupal file or reach the legacy path.
fn rupal_theme_path_findings(scanner: &Scanner, files: &[(String, String)]) -> Vec<String> {
    let legacy = Regex::new(LEGACY_REFERENCES).unwrap();
    let mut found = Vec::new();
    for (rel, text) in files {
        let mut counts = Counts::new();
        let mut lines = Vec::new();
        scanner.scan_rust(rel, text, &mut counts, &mut lines);
        let name_table = RUPAL_THEME_PATH_NAME_TABLES.contains(&rel.as_str());
        for line in lines {
            if name_table && line.contains("[core-library]") {
                continue;
            }
            found.push(format!("  {line}"));
        }
        for (n, line) in code_lines(text).iter().enumerate() {
            if legacy.is_match(line) {
                found.push(format!("  {rel}:{}: [legacy] {}", n + 1, line.trim()));
            }
        }
    }
    found
}

#[test]
fn rupal_theme_path_reads_no_drupal_files() {
    let root = workspace_root();
    // Rupal's own embedded files (the `own` entries of the allowlist) count
    // as nothing, as in the main rule.
    let (_, own) =
        read_allowlist(&std::fs::read_to_string(root.join(ALLOWLIST)).unwrap_or_default());
    let scanner = Scanner::new(own);
    let mut files = Vec::new();
    for entry in RUPAL_THEME_PATH {
        let mut stack = vec![root.join(entry)];
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                for e in std::fs::read_dir(&p).unwrap().flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if !name.starts_with('.') && !name.starts_with("target") && name != "tests" {
                        stack.push(e.path());
                    }
                }
                continue;
            }
            if p.extension().is_some_and(|x| x == "rs") {
                let rel = p
                    .strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.push((rel, std::fs::read_to_string(&p).unwrap()));
            }
        }
    }
    files.sort();
    assert!(files.len() > 6, "the Rupal-theme path files are missing");
    let mut found = rupal_theme_path_findings(&scanner, &files);
    // Nor through a dependency: the crates of the path do not depend on the
    // legacy crates.
    for manifest in [
        "crates/rupal-template/Cargo.toml",
        "themes/rupal_base/Cargo.toml",
        "themes/rupal_admin/Cargo.toml",
        "themes/rupal_front/Cargo.toml",
    ] {
        let text = std::fs::read_to_string(root.join(manifest)).unwrap();
        for dep in ["rupal-asset", "rupal-twig", "rupal-extension"] {
            if text.lines().any(|l| l.trim_start().starts_with(dep)) {
                found.push(format!("  {manifest}: depends on {dep}"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "The Rupal-theme path reaches Drupal files or the legacy Drupal theme path \
. Use Rupal's own libraries (rupal_template::libraries) and \
         name Drupal libraries only through rupal_template::library_map:\n{}",
        found.join("\n")
    );
}

#[test]
fn rupal_theme_path_rule_finds_planted_reads() {
    let scanner = Scanner::new(Vec::new());
    let planted = |rel: &str, line: &str| {
        rupal_theme_path_findings(
            &scanner,
            &[(rel.to_owned(), format!("fn f() {{ {line} }}\n"))],
        )
    };
    let rel = "crates/rupal-page/src/rupal_assets.rs";
    assert_eq!(planted(rel, r#"attach("core/drupal.ajax");"#).len(), 1);
    assert_eq!(planted(rel, r#"let p = docroot.join("x");"#).len(), 1);
    assert_eq!(
        planted(rel, "let r = rupal_asset::AssetResolver::new(d);").len(),
        1
    );
    assert_eq!(
        planted(rel, "let a = crate::legacy_theme::LegacyAssets::boot();").len(),
        1
    );
    assert_eq!(planted(rel, r#"let u = "/rupal/themes/x";"#).len(), 0);
    // The name table may hold core library names, nothing else.
    let table = RUPAL_THEME_PATH_NAME_TABLES[0];
    assert_eq!(
        planted(table, r#"const A: &str = "core/drupal.ajax";"#).len(),
        0
    );
    assert_eq!(planted(table, r#"read("core/misc/x.js");"#).len(), 1);
}
