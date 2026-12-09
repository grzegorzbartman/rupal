//! `FieldPluginBase::renderText()` after "Override the output of this field
//! with custom text": `trim_whitespace`,
//! `strip_tags` with `preserve_tags`, `trimText()` with the "more" link,
//! `nl2br` and `renderAsLink()` (`make_link`), in PHP's order, on the
//! rendered field output.
//!
//! The row renderer cannot render, so a field with one of these options is
//! a wrapper element ([`wrapper`]): its children are the field's output
//! (`value`, after `alter_text`'s inline template) and the outputs of the
//! fields its tokens name (`tokens`); the `#post_render` callback
//! [`POST_RENDER`] reads their markup and runs [`render_text`] with the
//! page's URL generator and path validator ([`LinkEnv`]).
//!
//! Tokens are `viewsTokenReplace()` on plain `{{ name }}` variables: the
//! values are the fields' rendered outputs (markup, not escaped), the
//! result goes through `Xss::filterAdmin()`. Twig filters and tags inside
//! a token text are not evaluated (they stay as written).

use rupal_component::url_helper::AllowedProtocols;
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{PathValidator, Url, UrlTarget};

/// The `#post_render` callback of a rewritten field ([`wrapper`]).
pub const POST_RENDER: &str = "rupal_views_field_render_text";

/// The `#post_render` callback of an entity link's URL as text
/// (`EntityLink::renderLink()` with `output_url_as_text`, [`url_text`]).
pub const URL_TEXT_POST_RENDER: &str = "rupal_views_field_url_text";

/// The element property with the field's `alter` options.
const ALTER_PROP: &str = "#views_alter";

/// The element property with the URL of [`url_text`].
const URL_PROP: &str = "#views_url";

/// The `alter` options whose effect is [`render_text`]'s (the others are
/// `alter_text` and the options of these).
pub const OPTIONS: [&str; 5] = [
    "make_link",
    "trim",
    "strip_tags",
    "nl2br",
    "trim_whitespace",
];

/// What `renderAsLink()` needs of the request: `Url::fromUri()`'s path
/// validator and protocols, `Url::toString()` and `base_path()`.
pub struct LinkEnv<'a> {
    /// `path.validator` (`internal:` paths to routes).
    pub validator: &'a dyn PathValidator,
    /// The allowed protocols (`filter_protocols`).
    pub protocols: &'a AllowedProtocols,
    /// `Url::toString()`.
    pub generate: &'a dyn Fn(&Url) -> Option<String>,
    /// `base_path()` (`/` on a site at the web root).
    pub base_path: &'a str,
}

impl std::fmt::Debug for LinkEnv<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkEnv")
            .field("base_path", &self.base_path)
            .finish_non_exhaustive()
    }
}

fn assoc(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn opt(a: &PhpArray, k: &str) -> String {
    rupal_form::php::to_str(a.get(k).unwrap_or(&Value::Null))
}

fn on(a: &PhpArray, k: &str) -> bool {
    rupal_form::php::truthy(a, k)
}

/// PHP `empty()` of a string.
fn empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// Whether a field's `alter` options need [`render_text`].
#[must_use]
pub fn needed(alter: &PhpArray) -> bool {
    OPTIONS.iter().any(|k| on(alter, k))
}

/// PHP `trim()` / `rtrim()` characters.
const PHP_WS: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

/// `viewsTokenReplace()`: the text as a Twig template on the tokens (plain
/// variables), then `Xss::filterAdmin()`. `tokens` are (name, rendered
/// value) pairs; an unknown variable prints nothing.
#[must_use]
pub fn token_replace(text: &str, tokens: &[(String, String)]) -> String {
    if text.is_empty() {
        return String::new();
    }
    let out = if tokens.is_empty() {
        text.to_owned()
    } else {
        // Twig's lexer reads `\r\n` and `\r` as `\n`.
        print_variables(&text.replace("\r\n", "\n").replace('\r', "\n"), tokens)
    };
    rupal_component::xss::filter_admin(&out, &rupal_routing::default_filter_protocols())
}

/// The `{{ name }}` prints of a Twig template with the tokens' values.
fn print_variables(text: &str, tokens: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else {
            break;
        };
        let inner = rest[start + 2..start + 2 + len].trim();
        let plain = !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        out.push_str(&rest[..start]);
        if plain {
            if let Some((_, v)) = tokens.iter().find(|(k, _)| k == inner) {
                out.push_str(v);
            }
        } else {
            out.push_str(&rest[start..start + 2 + len + 2]);
        }
        rest = &rest[start + 2 + len + 2..];
    }
    out.push_str(rest);
    out
}

/// PHP `strtr($text, $tokens)` with the `{{ name }}` placeholders: the
/// longest placeholder at each position, no replacement of replacements.
fn strtr_tokens(text: &str, tokens: &[(String, String)]) -> String {
    let pairs: Vec<(String, &str)> = tokens
        .iter()
        .map(|(k, v)| (format!("{{{{ {k} }}}}"), v.as_str()))
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let best = pairs
            .iter()
            .filter(|(k, _)| text[i..].starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len());
        if let Some((k, v)) = best {
            out.push_str(v);
            i += k.len();
        } else {
            let c = text[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

/// PHP `strip_tags($s, $allowed)`: tags (with quoted attribute values and
/// nested `<`), comments, a `<` before whitespace stays text; a tag whose
/// normalized name (`php_tag_find()`: `<name>`, lower case, `/` of a
/// closing or self-closing tag dropped) is in `allowed` is kept.
#[must_use]
pub fn strip_tags(s: &str, allowed: &str) -> String {
    let allowed = allowed.to_ascii_lowercase();
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c != b'<' {
            out.push(c);
            i += 1;
            continue;
        }
        match b.get(i + 1) {
            None => {
                i += 1;
                continue;
            }
            Some(n) if n.is_ascii_whitespace() => {
                out.push(c);
                i += 1;
                continue;
            }
            _ => {}
        }
        if b[i..].starts_with(b"<!--") {
            i = match find(b, i + 4, b"-->") {
                Some(end) => end + 3,
                None => b.len(),
            };
            continue;
        }
        let mut j = i + 1;
        let mut depth = 1usize;
        let mut quote: Option<u8> = None;
        while j < b.len() {
            let d = b[j];
            match quote {
                Some(q) if d == q => quote = None,
                Some(_) => {}
                None => match d {
                    b'"' | b'\'' => quote = Some(d),
                    b'<' => depth += 1,
                    b'>' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                },
            }
            j += 1;
        }
        let end = (j + 1).min(b.len());
        if !allowed.is_empty() && allowed.contains(&tag_find(&b[i..end])) {
            out.extend_from_slice(&b[i..end]);
        }
        i = j + 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `php_tag_find()`'s normalized tag: `<name>`.
fn tag_find(tag: &[u8]) -> String {
    let mut norm = String::from("<");
    let mut started = false;
    for (k, &c) in tag.iter().enumerate().skip(1) {
        let c = c.to_ascii_lowercase();
        if c == b'>' {
            break;
        }
        if c.is_ascii_whitespace() {
            if started {
                break;
            }
            continue;
        }
        started = true;
        let prev = tag[k - 1];
        let next = tag.get(k + 1).copied();
        if c != b'/' || (prev != b'<' && next != Some(b'>')) {
            norm.push(char::from(c));
        }
    }
    norm.push('>');
    norm
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// PHP `nl2br()`: `<br />` before each line break (`\r\n`, `\n\r`, `\n`,
/// `\r`).
#[must_use]
pub fn nl2br(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' || c == '\r' {
            out.push_str("<br />");
            out.push(c);
            if let Some(&n) = chars.peek()
                && (n == '\n' || n == '\r')
                && n != c
            {
                out.push(n);
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `FieldPluginBase::trimText()`: `max_length` characters, cut at the last
/// word boundary (`word_boundary`), scraps of tags and entities removed,
/// `…` (`ellipsis`), `Html::normalize()` (`html`).
#[must_use]
pub fn trim_text(alter: &PhpArray, value: &str) -> String {
    let max = usize::try_from(rupal_typed_data::php::to_int(
        alter.get("max_length").unwrap_or(&Value::Null),
    ))
    .unwrap_or(0);
    let mut value = value.to_owned();
    if value.chars().count() > max {
        let chars: Vec<char> = value.chars().take(max).collect();
        let chars: Vec<char> = if on(alter, "word_boundary") {
            // `(.*)(?=[PREG_CLASS_WORD_BOUNDARY]).+`: the text before the
            // last word boundary character ('' without one).
            match chars
                .iter()
                .rposition(|c| rupal_component::unicode::is_word_boundary(*c))
            {
                Some(i) => chars[..i].to_vec(),
                None => Vec::new(),
            }
        } else {
            chars
        };
        // preg_replace('/(?:<(?!.+>)|&(?!.+;)).*$/us', ''): from the first
        // `<` without a later `>`, or `&` without a later `;` (at least one
        // character between).
        let cut = (0..chars.len()).find(|&p| {
            let closer = match chars[p] {
                '<' => '>',
                '&' => ';',
                _ => return false,
            };
            !chars.iter().skip(p + 2).any(|&c| c == closer)
        });
        let kept: String = chars[..cut.unwrap_or(chars.len())].iter().collect();
        value = kept.trim_end_matches(PHP_WS).to_owned();
        if on(alter, "ellipsis") {
            value.push('…');
        }
    }
    if on(alter, "html") {
        value = rupal_component::html::normalize(&value);
    }
    value
}

/// `FieldPluginBase::caseTransform()`.
fn case_transform(s: &str, case: &str) -> String {
    match case {
        "upper" => s.to_uppercase(),
        "lower" => s.to_lowercase(),
        "ucfirst" => rupal_component::unicode::ucfirst(s),
        "ucwords" => rupal_component::unicode::ucwords(s),
        _ => s.to_owned(),
    }
}

/// `parse_url($path, PHP_URL_SCHEME)` is empty.
fn no_scheme(path: &str) -> bool {
    rupal_component::php::parse_url(path.as_bytes())
        .and_then(|p| p.scheme)
        .is_none_or(|s| s.is_empty() || s == b"0")
}

/// `Url::fromUserInput()` / `Url::fromUri()`.
fn url_from(uri: &str, options: PhpArray, env: &LinkEnv<'_>) -> Option<Url> {
    Url::from_uri(uri, options, env.validator, env.protocols).ok()
}

/// `Url::toUriString()`.
#[must_use]
pub fn to_uri_string(url: &Url) -> String {
    let mut uri = match &url.target {
        UrlTarget::Route { name, parameters } => {
            let mut u = format!("route:{name}");
            if !parameters.is_empty() {
                u.push(';');
                u.push_str(&rupal_component::url_helper::build_query(parameters));
            }
            u
        }
        UrlTarget::Unrouted { uri, .. } => uri.clone(),
    };
    if let Some(Value::Array(q)) = url.options.get("query")
        && !q.is_empty()
    {
        uri.push('?');
        uri.push_str(&rupal_component::url_helper::build_query(q));
    }
    if let Some(f) = url.options.get("fragment")
        && !matches!(f, Value::Null)
    {
        let f = rupal_form::php::to_str(f);
        if !f.is_empty() {
            uri.push('#');
            uri.push_str(&f);
        }
    }
    uri
}

/// `LinkGenerator::generate()` of a text that is markup when `safe`.
fn link_html(text: &str, safe: bool, url: &Url, env: &LinkEnv<'_>) -> String {
    let mut attributes = PhpArray::new();
    attributes.insert("href", Value::str(""));
    if let Some(Value::Array(a)) = url.options.get("attributes") {
        for (k, v) in a.iter() {
            attributes.insert(k.clone(), v.clone());
        }
    }
    if let Some(Value::String(lang)) = url.options.get("language")
        && !attributes.contains_key("hreflang")
    {
        attributes.insert("hreflang", Value::String(lang.clone()));
    }
    if let Some(t) = attributes.get("title").map(rupal_form::php::to_str)
        && t.contains('<')
    {
        attributes.insert("title", Value::str(&strip_tags(&t, "")));
    }
    let mut plain = url.clone();
    plain.options.remove("attributes");
    let href = (env.generate)(&plain).unwrap_or_default();
    attributes.insert("href", Value::str(&href));
    let text = if safe {
        text.to_owned()
    } else {
        rupal_component::html::escape(text)
    };
    format!(
        "<a{}>{text}</a>",
        rupal_render::element_info::render_attributes(&attributes)
    )
}

/// `FieldPluginBase::renderAsLink()`: the text as a link to `alter.path`
/// (its tokens replaced) or to `url` (an entity link's URL), with the link
/// options of `alter`.
fn render_as_link(
    alter: &PhpArray,
    text: &str,
    tokens: &[(String, String)],
    given: Option<&Url>,
    env: &LinkEnv<'_>,
) -> String {
    let raw_path = opt(alter, "path");
    let mut path = raw_path.clone();
    if path != "<front>" {
        path = rupal_component::html::decode_entities(&token_replace(&raw_path, tokens));
        if path != "<front>" {
            path = strip_tags(&path, "");
        }
        if let Some(rest) = path.strip_prefix(env.base_path) {
            path = format!("internal:/{rest}");
        }
        if empty(&path) && given.is_none() {
            return text.to_owned();
        }
        if on(alter, "external") && no_scheme(&path) && !path.starts_with('/') {
            path = format!("http://{path}");
        }
    }
    let url = match given {
        Some(u) => u.clone(),
        None => {
            let uri = if no_scheme(&path) {
                format!("internal:/{}", path.trim_start_matches('/'))
            } else {
                path.clone()
            };
            match url_from(&uri, PhpArray::new(), env) {
                Some(u) => u,
                None => return text.to_owned(),
            }
        }
    };
    // `$alter['url']->getOptions() + $options` (the NULL defaults are
    // unset for isset()).
    let mut options = url.options.clone();
    for (k, v) in [
        ("absolute", Value::Bool(on(alter, "absolute"))),
        ("alias", Value::Bool(false)),
        ("query", Value::Array(PhpArray::new())),
    ] {
        if !options.contains_key(k) {
            options.insert(k, v);
        }
    }
    let mut uri = to_uri_string(&Url {
        target: url.target.clone(),
        options: options.clone(),
    });
    let case = opt(alter, "path_case");
    if !case.is_empty() && case != "none" && !matches!(url.target, UrlTarget::Route { .. }) {
        uri = uri.replace(&raw_path, &case_transform(&raw_path, &case));
    }
    if on(alter, "replace_spaces") {
        uri = uri.replace(' ', "-");
    }
    let parsed = rupal_component::url_helper::parse(&uri);
    let path_empty = parsed.path.as_deref().is_none_or(empty);
    if path_empty && empty(&parsed.fragment) {
        return text.to_owned();
    }
    let mut path = parsed.path.clone().unwrap_or_default();
    let mut query = PhpArray::new();
    for (k, v) in parsed.query.iter() {
        let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        if let Value::String(_) | Value::Int(_) = v
            && rupal_form::php::to_str(v) == format!("%{key}")
        {
            continue;
        }
        if matches!(v, Value::String(s) if s.is_empty()) {
            query.insert(k.clone(), Value::Null);
        } else {
            query.insert(k.clone(), v.clone());
        }
    }
    options.insert("query", Value::Array(query));
    path = path.replace('#', "");
    if path.is_empty() {
        options.insert("external", Value::Bool(true));
    }
    options.insert("fragment", Value::str(&parsed.fragment));
    let mut attributes = match options.get("attributes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let alt = token_replace(&opt(alter, "alt"), tokens);
    if !empty(&alt) && alt != text {
        attributes.insert(
            "title",
            Value::str(&rupal_component::html::decode_entities(&alt)),
        );
    }
    let class = token_replace(&opt(alter, "link_class"), tokens);
    if !empty(&class) {
        attributes.insert("class", rupal_form::php::list(&[class.as_str()]));
    }
    if !empty(&opt(alter, "rel")) {
        let rel = token_replace(&opt(alter, "rel"), tokens);
        if !empty(&rel) {
            attributes.insert("rel", Value::str(&rel));
        }
    }
    let target = token_replace(&opt(alter, "target"), tokens);
    let target = target.trim_matches(PHP_WS);
    if !empty(target) {
        attributes.insert("target", Value::str(target));
    }
    if !attributes.is_empty() {
        options.insert("attributes", Value::Array(attributes));
    }
    let Some(final_url) = url_from(&path, options, env) else {
        return text.to_owned();
    };
    let filter =
        |s: &str| rupal_component::xss::filter_admin(s, &rupal_routing::default_filter_protocols());
    let prefix = if empty(&opt(alter, "prefix")) {
        String::new()
    } else {
        filter(&token_replace(&opt(alter, "prefix"), tokens))
    };
    let suffix = if empty(&opt(alter, "suffix")) {
        String::new()
    } else {
        filter(&token_replace(&opt(alter, "suffix"), tokens))
    };
    format!("{prefix}{}{suffix}", link_html(text, true, &final_url, env))
}

/// `FieldPluginBase::renderText()` after `alter_text` on `value` (the
/// field's rendered output, markup) with the tokens of this and the
/// previous fields; `url` is an entity link's URL (`$alter['url']`).
#[must_use]
pub fn render_text(
    alter: &PhpArray,
    value: &str,
    tokens: &[(String, String)],
    url: Option<&Url>,
    env: &LinkEnv<'_>,
) -> String {
    let mut value = value.to_owned();
    if on(alter, "trim_whitespace") {
        value = value.trim_matches(PHP_WS).to_owned();
    }
    if on(alter, "strip_tags") {
        value = strip_tags(&value, &opt(alter, "preserve_tags"));
    }
    let mut more_link = String::new();
    let max = rupal_typed_data::php::to_int(alter.get("max_length").unwrap_or(&Value::Null));
    if on(alter, "trim") && max != 0 {
        let length = value.len();
        value = trim_text(alter, &value);
        if on(alter, "more_link") && value.len() < length {
            let text = match opt(alter, "more_link_text") {
                t if empty(&t) => rupal_string_translation::translate("more", "").into_owned(),
                t => t,
            };
            let text = strtr_tokens(
                &rupal_component::xss::filter_admin(
                    &text,
                    &rupal_routing::default_filter_protocols(),
                ),
                tokens,
            );
            let mut path = strip_tags(
                &rupal_component::html::decode_entities(&token_replace(
                    &opt(alter, "more_link_path"),
                    tokens,
                )),
                "",
            );
            if let Some(rest) = path.strip_prefix(env.base_path) {
                path = rest.to_owned();
            }
            let options = assoc(&[(
                "attributes",
                Value::Array(assoc(&[(
                    "class",
                    rupal_form::php::list(&["views-more-link"]),
                )])),
            )]);
            let uri = if rupal_component::url_helper::is_external(&path, env.protocols) {
                path
            } else {
                format!("internal:/{path}")
            };
            if let Some(u) = url_from(&uri, options, env) {
                more_link = format!(" {}", link_html(&text, false, &u, env));
            }
        }
    }
    if on(alter, "nl2br") {
        value = nl2br(&value);
    }
    if on(alter, "make_link") && (!empty(&opt(alter, "path")) || url.is_some()) {
        value = render_as_link(alter, &value, tokens, url, env);
    }
    value + &more_link
}

/// The `alter` options with the defaults of `defineOptions()` that are not
/// empty (`word_boundary`, `ellipsis`): a view saved without them (config
/// keeps what was saved) trims like PHP, whose handler merges them.
#[must_use]
pub fn with_defaults(alter: &PhpArray) -> PhpArray {
    let mut a = alter.clone();
    for k in ["word_boundary", "ellipsis"] {
        if !a.contains_key(k) {
            a.insert(k, Value::Bool(true));
        }
    }
    a
}

/// The wrapper element of a rewritten field: `value` is its output (after
/// `alter_text`), `tokens` the outputs of the fields the token texts name
/// (this field's own output before the rewrite included).
#[must_use]
pub fn wrapper(alter: &PhpArray, value: PhpArray, tokens: Vec<(String, PhpArray)>) -> PhpArray {
    let mut children = PhpArray::new();
    for (id, output) in tokens {
        children.insert(id.as_str(), Value::Array(output));
    }
    assoc(&[
        (ALTER_PROP, Value::Array(with_defaults(alter))),
        ("#post_render", rupal_form::php::list(&[POST_RENDER])),
        ("value", Value::Array(value)),
        ("tokens", Value::Array(children)),
    ])
}

/// The element property that marks an item wrapper ([`item_wrapper`]).
const ITEM_PROP: &str = "#views_item";

/// One item of a multi-item field (`EntityField`) to rewrite: a
/// [`wrapper`] without tokens yet, marked for the row renderer.
#[must_use]
pub fn item_wrapper(alter: &PhpArray, item: PhpArray) -> PhpArray {
    let mut w = wrapper(alter, item, Vec::new());
    w.insert(ITEM_PROP, Value::Bool(true));
    w
}

/// Whether an element is an [`item_wrapper`].
#[must_use]
pub fn is_item_wrapper(element: &PhpArray) -> bool {
    rupal_form::php::truthy(element, ITEM_PROP)
}

/// The token names a field's `alter` texts use (`{{ name }}`), in order.
#[must_use]
pub fn token_names(alter: &PhpArray) -> Vec<String> {
    let mut names = Vec::new();
    for k in [
        "path",
        "alt",
        "link_class",
        "rel",
        "target",
        "prefix",
        "suffix",
        "more_link_text",
        "more_link_path",
    ] {
        let text = opt(alter, k);
        let mut rest = text.as_str();
        while let Some(start) = rest.find("{{") {
            let Some(len) = rest[start + 2..].find("}}") else {
                break;
            };
            let name = rest[start + 2..start + 2 + len].trim().to_owned();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
            rest = &rest[start + 2 + len + 2..];
        }
    }
    names
}

/// The element of `EntityLink::renderLink()` with `output_url_as_text`:
/// `$url->toString()` as `#markup`, generated at render time.
#[must_use]
pub fn url_text(url: &Url) -> PhpArray {
    assoc(&[
        (URL_PROP, rupal_theme::values::url_value(url)),
        ("#markup", Value::str("")),
        (
            "#post_render",
            rupal_form::php::list(&[URL_TEXT_POST_RENDER]),
        ),
    ])
}

fn child_markup(el: &rupal_render::Element, key: &str) -> String {
    el.child(key)
        .and_then(|c| c.markup.as_ref())
        .map(|m| m.as_str().to_owned())
        .unwrap_or_default()
}

/// The [`POST_RENDER`] callback: [`render_text`] on the rendered children
/// of a [`wrapper`].
#[must_use]
pub fn post_render(el: &rupal_render::Element, env: &LinkEnv<'_>) -> String {
    let alter = match el.get_prop(ALTER_PROP) {
        Some(Value::Array(a)) => a,
        _ => PhpArray::new(),
    };
    let value = child_markup(el, "value");
    let mut tokens = Vec::new();
    if let Some(t) = el.child("tokens") {
        for (k, c) in &t.children {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let markup = c
                .markup
                .as_ref()
                .map(|m| m.as_str().to_owned())
                .unwrap_or_default();
            tokens.push((name, markup));
        }
    }
    render_text(&alter, &value, &tokens, None, env)
}

/// The [`URL_TEXT_POST_RENDER`] callback: the generated URL, through
/// `Xss::filterAdmin()` like a `#markup` string.
#[must_use]
pub fn url_text_post_render(el: &rupal_render::Element, env: &LinkEnv<'_>) -> String {
    let Some(url) = el
        .get_prop(URL_PROP)
        .as_ref()
        .and_then(rupal_theme::values::url_from_value)
    else {
        return String::new();
    };
    let href = (env.generate)(&url).unwrap_or_default();
    rupal_component::xss::filter_admin(&href, &rupal_routing::default_filter_protocols())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_tags_keeps_the_allowed_tags() {
        assert_eq!(
            strip_tags("<p>A <strong>b</strong><br/>c</p>", "<strong><br>"),
            "A <strong>b</strong><br/>c"
        );
        assert_eq!(strip_tags("a < b <i>c</i>", ""), "a < b c");
        assert_eq!(tag_find(b"</P >"), "<p>");
        assert_eq!(tag_find(b"<br />"), "<br>");
    }

    #[test]
    fn nl2br_like_php() {
        assert_eq!(
            nl2br("a\nb\r\nc\n\rd\re"),
            "a<br />\nb<br />\r\nc<br />\n\rd<br />\re"
        );
        assert_eq!(nl2br("a\n\nb"), "a<br />\n<br />\nb");
    }

    #[test]
    fn trim_cuts_scraps_from_the_first_unclosed() {
        let alter = assoc(&[("max_length", Value::Int(9))]);
        assert_eq!(trim_text(&alter, "a < b & c d e f"), "a");
        assert_eq!(trim_text(&alter, "Tom &amp; Jerry"), "Tom &amp;");
    }

    #[test]
    fn defaults_of_a_view_saved_without_them() {
        let a = with_defaults(&assoc(&[("ellipsis", Value::Bool(false))]));
        assert!(on(&a, "word_boundary"));
        assert!(!on(&a, "ellipsis"));
    }

    #[test]
    fn tokens_print_plain_variables() {
        let t = vec![("nid".to_owned(), "4".to_owned())];
        assert_eq!(token_replace("node/{{ nid }}/{{x}}", &t), "node/4/");
        assert_eq!(strtr_tokens("Read {{ nid }}{{nid}}", &t), "Read 4{{nid}}");
        let alter = assoc(&[("path", Value::str("a/{{ nid }}/{{ b }}"))]);
        assert_eq!(token_names(&alter), ["nid", "b"]);
    }
}
