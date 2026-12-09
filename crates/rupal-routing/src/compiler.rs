//! The route compiler: `Drupal\Core\Routing\RouteCompiler` on top of
//! `Symfony\Component\Routing\RouteCompiler` (Symfony 8.2).

use fancy_regex::Regex;

use crate::RoutingError;
use crate::route::{Route, is_name_char};

/// `RouteCompiler::SEPARATORS`.
const SEPARATORS: &str = "/,;.:-_~+*=@|";

/// `RouteCompiler::VARIABLE_MAXIMUM_LENGTH`.
const VARIABLE_MAXIMUM_LENGTH: usize = 32;

/// The compiled form of a route (`Drupal\Core\Routing\CompiledRoute`).
#[derive(Debug, Clone)]
pub struct CompiledRoute {
    /// `getFit()`: a bit for each path part, 1 for a static part.
    pub fit: i64,
    /// `getPatternOutline()`: the path without trailing placeholders that have
    /// a default, with `%` for each other placeholder, lower case.
    pub pattern_outline: String,
    /// `getNumParts()`: the number of path parts, optional ones included.
    pub num_parts: usize,
    /// `getRegex()`: the PCRE source that PHP uses (`{^/node/(?P<node>\d+)$}sDu`).
    pub regex: String,
    /// `getPathVariables()`.
    pub path_variables: Vec<String>,
    /// `getVariables()` (path and host variables).
    pub variables: Vec<String>,
    /// The same regex for Rust, case-sensitive.
    pub(crate) matcher: Regex,
    /// The same regex for Rust, case-insensitive (Drupal's second pass).
    pub(crate) matcher_ci: Regex,
    /// The path tokens in path order (Symfony stores them reversed); the
    /// URL generator walks them from the end.
    pub(crate) tokens: Vec<Token>,
}

#[derive(Debug, Clone)]
pub(crate) enum Token {
    Text(String),
    Variable {
        separator: String,
        /// The requirement as PHP has it.
        regex: String,
        /// The requirement for Rust (`[^/]++` → `[^/]+`).
        rust_regex: String,
        name: String,
        important: bool,
    },
}

/// `preg_quote()` without a delimiter.
fn preg_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '.' | '\\' | '+' | '*' | '?' | '[' | '^' | ']' | '$' | '(' | ')' | '{' | '}' | '='
            | '!' | '<' | '>' | '|' | ':' | '-' | '#' => {
                out.push('\\');
                out.push(c);
            }
            '\0' => out.push_str("\\000"),
            _ => out.push(c),
        }
    }
    out
}

/// Escapes literal text for the Rust regex syntax.
fn rust_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(
            c,
            '\\' | '.'
                | '+'
                | '*'
                | '?'
                | '('
                | ')'
                | '|'
                | '['
                | ']'
                | '{'
                | '}'
                | '^'
                | '$'
                | '#'
                | '&'
                | '-'
                | '~'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escapes one character for a Rust character class.
fn rust_class_char(c: char) -> String {
    if matches!(c, '\\' | ']' | '[' | '^' | '-' | '&' | '~') {
        format!("\\{c}")
    } else {
        c.to_string()
    }
}

/// `RouteCompiler::getPathWithoutDefaults()`: `str_replace()` of
/// `/{<default key>}` for each default key (anywhere in the path).
pub fn path_without_defaults(route: &Route) -> String {
    let mut path = route.path().to_owned();
    for (key, _) in route.defaults().iter() {
        let search = format!("/{{{}}}", String::from_utf8_lossy(&key.to_php_string()));
        path = path.replace(&search, "");
    }
    path
}

/// PHP `1 << n` on a 64-bit int (0 for `n >= 64`).
pub(crate) fn php_shl(n: usize) -> i64 {
    u32::try_from(n)
        .ok()
        .and_then(|n| 1i64.checked_shl(n))
        .unwrap_or(0)
}

/// `RouteCompiler::getFit()`.
pub fn fit(path: &str) -> i64 {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let slashes = parts.len() - 1;
    let mut fit = 0i64;
    for (k, part) in parts.iter().enumerate() {
        if !part.contains('{') {
            fit |= php_shl(slashes - k);
        }
    }
    fit
}

/// `RouteCompiler::getPatternOutline()`: `preg_replace('#\{\w+\}#', '%', $path)`.
pub fn pattern_outline(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let n = after
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'_'))
            .unwrap_or(after.len());
        if n > 0 && after[n..].starts_with('}') {
            out.push('%');
            rest = &after[n + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `findNextSeparator()`.
fn find_next_separator(pattern: &str) -> Option<char> {
    if pattern.is_empty() {
        return None;
    }
    let stripped = strip_placeholders(pattern);
    let first = stripped.chars().next()?;
    SEPARATORS.contains(first).then_some(first)
}

/// `preg_replace('#\{[\w\x80-\xFF]+\}#', '', $pattern)`.
fn strip_placeholders(pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let n = name_len(after);
        if n > 0 && after[n..].starts_with('}') {
            rest = &after[n + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn name_len(s: &str) -> usize {
    s.char_indices()
        .find(|&(_, c)| !is_name_char(c))
        .map_or(s.len(), |(i, _)| i)
}

/// True if `s` starts with `{name}`.
fn starts_with_placeholder(s: &str) -> bool {
    let Some(after) = s.strip_prefix('{') else {
        return false;
    };
    let n = name_len(after);
    n > 0 && after[n..].starts_with('}')
}

/// `transformCapturingGroupsToNonCapturings()`.
fn non_capturing(regex: &str) -> String {
    let mut r: Vec<char> = regex.chars().collect();
    let mut i = 0;
    while i < r.len() {
        if r[i] == '\\' {
            i += 2;
            continue;
        }
        if r[i] != '(' || i + 2 >= r.len() {
            i += 1;
            continue;
        }
        i += 1;
        if r[i] == '*' || r[i] == '?' {
            // `?P<name>`, `?<name>` or `?'name'` → `?:`.
            if let Some(len) = named_group_prefix(&r[i..]) {
                r.splice(i..i + len, ['?', ':']);
            }
            i += 2;
            continue;
        }
        r.insert(i, '?');
        r.insert(i + 1, ':');
        i += 2;
    }
    r.into_iter().collect()
}

/// The length of `\?(?:P?<(?![=!])[^>]++>|'[^']++')` at the start of `s`.
fn named_group_prefix(s: &[char]) -> Option<usize> {
    if s.first() != Some(&'?') {
        return None;
    }
    let mut i = 1;
    if s.get(i) == Some(&'P') {
        i += 1;
    }
    match s.get(i) {
        Some('<') => {
            if matches!(s.get(i + 1), Some('=' | '!')) {
                return None;
            }
            let close = s[i + 1..].iter().position(|&c| c == '>')?;
            (close > 0).then_some(i + 1 + close + 1)
        }
        Some('\'') if i == 1 => {
            let close = s[2..].iter().position(|&c| c == '\'')?;
            (close > 0).then_some(2 + close + 1)
        }
        _ => None,
    }
}

/// `compilePattern()` for a path (not a host).
fn compile_pattern(
    route: &Route,
    pattern: &str,
) -> Result<(Vec<Token>, Vec<String>), RoutingError> {
    let mut tokens = Vec::new();
    let mut variables: Vec<String> = Vec::new();
    let mut pos = 0;
    let default_separator = '/';
    let mut search = 0;
    while let Some(rel) = pattern[search..].find('{') {
        let start = search + rel;
        let after = &pattern[start + 1..];
        let (important, name_start) = match after.strip_prefix('!') {
            Some(_) => (true, start + 2),
            None => (false, start + 1),
        };
        let n = name_len(&pattern[name_start..]);
        if n == 0 || !pattern[name_start + n..].starts_with('}') {
            search = start + 1;
            continue;
        }
        let var_name = &pattern[name_start..name_start + n];
        let end = name_start + n + 1;
        let preceding_text = &pattern[pos..start];
        pos = end;
        search = end;
        let preceding_char = preceding_text.chars().last();
        let is_separator = preceding_char.is_some_and(|c| SEPARATORS.contains(c));

        if var_name.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(RoutingError::Compile(format!(
                "Variable name \"{var_name}\" cannot start with a digit in route pattern \"{pattern}\". Please use a different name."
            )));
        }
        if variables.iter().any(|v| v == var_name) {
            return Err(RoutingError::Compile(format!(
                "Route pattern \"{pattern}\" cannot reference variable name \"{var_name}\" more than once."
            )));
        }
        if var_name.len() > VARIABLE_MAXIMUM_LENGTH {
            return Err(RoutingError::Compile(format!(
                "Variable name \"{var_name}\" cannot be longer than {VARIABLE_MAXIMUM_LENGTH} characters in route pattern \"{pattern}\". Please use a shorter name."
            )));
        }

        let separator = match (is_separator, preceding_char) {
            (true, Some(c)) => {
                let before = &preceding_text[..preceding_text.len() - c.len_utf8()];
                if !before.is_empty() {
                    tokens.push(Token::Text(before.to_owned()));
                }
                c.to_string()
            }
            _ => {
                if !preceding_text.is_empty() {
                    tokens.push(Token::Text(preceding_text.to_owned()));
                }
                String::new()
            }
        };

        let (regex, rust_regex) = match route.requirement(var_name) {
            None => {
                let following = &pattern[pos..];
                let next = find_next_separator(following);
                let extra = next.filter(|&c| c != default_separator);
                let mut php = format!(
                    "[^{}{}]+",
                    preg_quote(&default_separator.to_string()),
                    extra
                        .map(|c| preg_quote(&c.to_string()))
                        .unwrap_or_default()
                );
                let rust = format!(
                    "[^{}{}]+",
                    rust_class_char(default_separator),
                    extra.map(rust_class_char).unwrap_or_default()
                );
                if (next.is_some() && !starts_with_placeholder(following)) || following.is_empty() {
                    // Possessive: no backtracking. Rust: the same matches
                    // without it (the next character cannot be in the class).
                    php.push('+');
                }
                (php, rust)
            }
            Some(req) => {
                let r = non_capturing(req);
                (r.clone(), r)
            }
        };
        tokens.push(Token::Variable {
            separator,
            regex,
            rust_regex,
            name: var_name.to_owned(),
            important,
        });
        variables.push(var_name.to_owned());
    }
    if pos < pattern.len() {
        tokens.push(Token::Text(pattern[pos..].to_owned()));
    }
    Ok((tokens, variables))
}

/// The regex of one token (`computeRegexp()`), for PHP and for Rust.
fn compute_regexp(tokens: &[Token], index: usize, first_optional: usize, rust: bool) -> String {
    match &tokens[index] {
        Token::Text(t) => {
            if rust {
                rust_quote(t)
            } else {
                preg_quote(t)
            }
        }
        Token::Variable {
            separator,
            regex,
            rust_regex,
            name,
            ..
        } => {
            let sep = if rust {
                rust_quote(separator)
            } else {
                preg_quote(separator)
            };
            let re = if rust { rust_regex } else { regex };
            if index == 0 && first_optional == 0 {
                return format!("{sep}(?P<{name}>{re})?");
            }
            let mut out = format!("{sep}(?P<{name}>{re})");
            if index >= first_optional {
                out = format!("(?:{out}");
                let nb = tokens.len();
                if nb - 1 == index {
                    let close = nb - first_optional - usize::from(first_optional == 0);
                    out.push_str(&")?".repeat(close));
                }
            }
            out
        }
    }
}

/// `RouteCompiler::compile()`.
///
/// # Errors
///
/// [`RoutingError::Compile`] for invalid variable names (as PHP
/// `DomainException`/`LogicException`) and requirements that are not a
/// valid regex for the Rust engine.
pub fn compile(route: &Route) -> Result<CompiledRoute, RoutingError> {
    let path = route.path();
    let (tokens, variables) = compile_pattern(route, path)?;

    let mut first_optional = usize::MAX;
    for i in (0..tokens.len()).rev() {
        match &tokens[i] {
            Token::Variable {
                name, important, ..
            } if !important && route.has_default(name) => first_optional = i,
            _ => break,
        }
    }
    let mut php = String::new();
    let mut rust = String::new();
    for i in 0..tokens.len() {
        php.push_str(&compute_regexp(&tokens, i, first_optional, false));
        rust.push_str(&compute_regexp(&tokens, i, first_optional, true));
    }
    let regex = format!("{{^{php}$}}sDu");
    let build = |flags: &str| {
        Regex::new(&format!("(?{flags})^{rust}$"))
            .map_err(|e| RoutingError::Compile(format!("route regex {regex} for path {path}: {e}")))
    };
    let matcher = build("s")?;
    let matcher_ci = build("si")?;

    let stripped = path_without_defaults(route);
    let num_parts = path.trim_matches('/').split('/').count();
    Ok(CompiledRoute {
        fit: fit(&stripped),
        pattern_outline: pattern_outline(&stripped).to_lowercase(),
        num_parts,
        regex,
        path_variables: variables.clone(),
        variables,
        matcher,
        matcher_ci,
        tokens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::RouteDefinition;
    use rupal_php_compat::{PhpArray, Value};

    fn compiled(path: &str, defaults: &[(&str, Value)], reqs: &[(&str, &str)]) -> CompiledRoute {
        let mut d = PhpArray::new();
        for (k, v) in defaults {
            d.insert(*k, v.clone());
        }
        let route = Route::new(RouteDefinition {
            path: path.into(),
            defaults: d,
            requirements: reqs
                .iter()
                .map(|(a, b)| ((*a).into(), (*b).into()))
                .collect(),
            ..RouteDefinition::default()
        })
        .unwrap();
        compile(&route).unwrap()
    }

    #[test]
    fn node_edit() {
        let c = compiled("/node/{node}/edit", &[], &[("node", "\\d+")]);
        assert_eq!(c.fit, 5);
        assert_eq!(c.pattern_outline, "/node/%/edit");
        assert_eq!(c.num_parts, 3);
        assert_eq!(c.regex, "{^/node/(?P<node>\\d+)/edit$}sDu");
    }

    #[test]
    fn optional_trailing_parameters() {
        let c = compiled("/admin/content/{type}", &[("type", Value::str("all"))], &[]);
        assert_eq!(c.pattern_outline, "/admin/content");
        assert_eq!(c.fit, 3);
        assert_eq!(c.num_parts, 3);
        assert_eq!(c.regex, "{^/admin/content(?:/(?P<type>[^/]++))?$}sDu");
    }

    #[test]
    fn capturing_groups_become_non_capturing() {
        assert_eq!(non_capturing("0|([A-Z]{3,5})"), "0|(?:[A-Z]{3,5})");
        assert_eq!(non_capturing("(?P<x>a)(?!b)"), "(?:a)(?!b)");
        assert_eq!(non_capturing("\\(a"), "\\(a");
    }
}
