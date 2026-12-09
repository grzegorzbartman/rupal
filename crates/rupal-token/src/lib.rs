//! The Token service (`Drupal\Core\Utility\Token`).
//!
//! - [`Token::scan`], [`Token::replace`], [`Token::replace_plain`],
//!   [`Token::generate`], [`Token::find_with_prefix`], [`Token::info`].
//! - `hook_tokens()` ([`TokensHook`]), `hook_tokens_alter()`
//!   ([`TokensAlter`]) and `hook_token_info()` ([`TokenInfoHook`]) are typed
//!   hooks: the core implementations are in the module crates (`system`:
//!   `site` and `date`; `node`: `node`; `user`: `user` and `current-user`).
//! - Hooks are synchronous: everything a token implementation reads comes
//!   from a [`TokenEnvironment`] that the caller loads first (config, URL
//!   generation, the current user) and from [`TokenData`] (typed entities).
//! - The bubbled cacheability is a [`CacheableMetadata`] (PHP
//!   `BubbleableMetadata`; token values carry no attachments in core).
//!
//! [`date`] holds the parts of `DateFormatter` that the core tokens use.

pub mod date;
mod env;
mod text;

pub use env::{SiteTokenEnvironment, TokenEnvironment, UrlBuilder};
pub use rupal_cache::{CacheableMetadata, MaxAge};
pub use text::{render_from_html, strip_tags};

use rupal_hook::HookRegistry;
use std::fmt;
use std::sync::Arc;

/// Errors of token replacement.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    /// A URL could not be generated.
    #[error("token URL {route}: {message}")]
    Url {
        /// The route name.
        route: String,
        /// The generator error.
        message: String,
    },
    /// PHP throws here (for example a `TypeError`): the message names it.
    #[error("{0}")]
    Php(String),
}

/// A token value: plain text or markup (`MarkupInterface`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenValue {
    /// Plain text: escaped by `replace()`, kept by `replacePlain()`.
    Plain(String),
    /// Markup: kept by `replace()`, made plain by `replacePlain()`.
    Markup(String),
}

impl TokenValue {
    /// Plain text.
    pub fn plain(s: impl Into<String>) -> Self {
        Self::Plain(s.into())
    }

    /// Markup (`Markup::create()`, `t()`).
    pub fn markup(s: impl Into<String>) -> Self {
        Self::Markup(s.into())
    }

    /// The string.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Plain(s) | Self::Markup(s) => s,
        }
    }
}

/// The replacements of a token type: `[original token => value]` in PHP
/// array order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replacements(Vec<(String, TokenValue)>);

impl Replacements {
    /// No replacements.
    pub fn new() -> Self {
        Self::default()
    }

    /// `$replacements[$original] = $value` (keeps the position of an
    /// existing key).
    pub fn set(&mut self, original: &str, value: TokenValue) {
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| k == original) {
            slot.1 = value;
        } else {
            self.0.push((original.to_owned(), value));
        }
    }

    /// `$replacements += $other`: adds only keys that are not set.
    pub fn add_missing(&mut self, other: Self) {
        for (k, v) in other.0 {
            if !self.contains(&k) {
                self.0.push((k, v));
            }
        }
    }

    /// `NestedArray::mergeDeep($a, $b)` of string keys: later values win.
    pub fn merge_over(&mut self, other: Self) {
        for (k, v) in other.0 {
            self.set(&k, v);
        }
    }

    /// `isset($replacements[$original])`.
    pub fn contains(&self, original: &str) -> bool {
        self.0.iter().any(|(k, _)| k == original)
    }

    /// The value of a token.
    pub fn get(&self, original: &str) -> Option<&TokenValue> {
        self.0.iter().find(|(k, _)| k == original).map(|(_, v)| v)
    }

    /// The pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = &(String, TokenValue)> {
        self.0.iter()
    }

    /// The pairs, mutable.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut (String, TokenValue)> {
        self.0.iter_mut()
    }

    /// True if empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The number of replacements.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// The tokens of one type found in a text: `name => original` in the order
/// of first appearance (PHP `$results[$type][$name] = $original`).
pub type TokenList = Vec<(String, String)>;

/// A user (`UserInterface`) as token data.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TokenUser {
    /// `id()` (0 for anonymous).
    pub uid: u64,
    /// `uuid()`.
    pub uuid: String,
    /// `getAccountName()` (`''` when empty).
    pub name: String,
    /// `getEmail()` (`None`: NULL).
    pub mail: Option<String>,
    /// `getCreatedTime()`.
    pub created: i64,
    /// `getLastLoginTime()`.
    pub login: i64,
    /// `getPassword()` (hash; `None`: no password). One-time login hashes.
    pub pass: Option<String>,
    /// `getPreferredLangcode()`.
    pub preferred_langcode: String,
    /// `getCacheTags()`: `user:<uid>`, empty for an unsaved entity.
    pub cache_tags: Vec<String>,
}

impl TokenUser {
    /// `isAnonymous()`.
    pub fn is_anonymous(&self) -> bool {
        self.uid == 0
    }

    /// `getDisplayName()`: the account name, else the anonymous name of
    /// `user.settings` (no `hook_user_format_name_alter()` in core).
    pub fn display_name(&self, env: &dyn TokenEnvironment) -> String {
        if self.name.is_empty() {
            env.config_string("user.settings", &["anonymous"])
                .unwrap_or_default()
        } else {
            self.name.clone()
        }
    }
}

/// A formatted text field item (`text_long`, `text_with_summary`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TokenTextItem {
    /// `value`.
    pub value: String,
    /// `format`.
    pub format: Option<String>,
    /// `processed`: the text after the format's filters (the filter module
    /// computes it when the entity is loaded).
    pub processed: String,
    /// `summary_processed` (`None`: no summary property or empty).
    pub summary_processed: Option<String>,
}

/// A node (`NodeInterface`) as token data.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TokenNode {
    /// `id()`.
    pub nid: u64,
    /// `uuid()`.
    pub uuid: String,
    /// `getRevisionId()`.
    pub vid: u64,
    /// `getType()`.
    pub bundle: String,
    /// `getBundleEntity()->label()`.
    pub bundle_label: String,
    /// `getTitle()`.
    pub title: String,
    /// `language()->getId()`.
    pub langcode: String,
    /// `isPublished()`.
    pub status: bool,
    /// `getCreatedTime()`.
    pub created: i64,
    /// `getChangedTime()`.
    pub changed: i64,
    /// `getOwner() ?: User::load(0)`: loaded by the caller.
    pub owner: Option<Arc<TokenUser>>,
    /// The first `body` item (`None`: no field or empty).
    pub body: Option<TokenTextItem>,
    /// `getCacheTags()`: `node:<nid>`, empty for an unsaved entity.
    pub cache_tags: Vec<String>,
}

/// One value of `$data`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenDataItem {
    /// A node entity.
    Node(Arc<TokenNode>),
    /// A user entity.
    User(Arc<TokenUser>),
    /// A timestamp (`$data['date']`).
    Date(i64),
}

/// `$data`: keyed objects in PHP array order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenData(Vec<(String, TokenDataItem)>);

impl TokenData {
    /// No data.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds (or replaces) a value.
    #[must_use]
    pub fn with(mut self, key: &str, item: TokenDataItem) -> Self {
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| k == key) {
            slot.1 = item;
        } else {
            self.0.push((key.to_owned(), item));
        }
        self
    }

    /// `$data['node']`.
    pub fn node(&self) -> Option<&Arc<TokenNode>> {
        self.0.iter().find_map(|(k, v)| match v {
            TokenDataItem::Node(n) if k == "node" => Some(n),
            _ => None,
        })
    }

    /// `$data['user']`.
    pub fn user(&self) -> Option<&Arc<TokenUser>> {
        self.0.iter().find_map(|(k, v)| match v {
            TokenDataItem::User(u) if k == "user" => Some(u),
            _ => None,
        })
    }

    /// `$data['date']` (`None`: unset).
    pub fn date(&self) -> Option<i64> {
        self.0.iter().find_map(|(k, v)| match v {
            TokenDataItem::Date(d) if k == "date" => Some(*d),
            _ => None,
        })
    }

    /// The values in order.
    pub fn iter(&self) -> impl Iterator<Item = &(String, TokenDataItem)> {
        self.0.iter()
    }
}

/// A callback that alters the final replacements (`$options['callback']`).
pub type TokenCallback<'a> =
    &'a (dyn Fn(&mut Replacements, &TokenData, &TokenOptions<'_>, &mut CacheableMetadata) + Sync);

/// `$options`.
#[derive(Clone, Copy, Default)]
pub struct TokenOptions<'a> {
    /// `langcode`.
    pub langcode: Option<&'a str>,
    /// `clear`: remove tokens without a value.
    pub clear: bool,
    /// `callback`.
    pub callback: Option<TokenCallback<'a>>,
}

impl fmt::Debug for TokenOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenOptions")
            .field("langcode", &self.langcode)
            .field("clear", &self.clear)
            .field("callback", &self.callback.is_some())
            .finish()
    }
}

/// The context of `hook_tokens()`.
pub struct TokensArgs<'a> {
    /// `$type`.
    pub token_type: &'a str,
    /// `$tokens`: `name => original`.
    pub tokens: &'a TokenList,
    /// `$data`.
    pub data: &'a TokenData,
    /// `$options`.
    pub options: &'a TokenOptions<'a>,
    /// `$bubbleable_metadata` (shared by all implementations).
    pub metadata: &'a mut CacheableMetadata,
    /// The token service (`\Drupal::token()`), for chained tokens.
    pub service: &'a Token<'a>,
}

impl fmt::Debug for TokensArgs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokensArgs")
            .field("token_type", &self.token_type)
            .field("tokens", &self.tokens)
            .finish_non_exhaustive()
    }
}

impl TokensArgs<'_> {
    /// The environment of the service.
    pub fn env(&self) -> &dyn TokenEnvironment {
        self.service.env()
    }
}

rupal_hook::declare_hook! {
    /// `hook_tokens()`: the replacements of the implementing module.
    pub struct TokensHook: "tokens" {
        context<'a> = TokensArgs<'a>;
        output = Result<Replacements, TokenError>;
    }
}

/// The context of `hook_tokens_alter()`.
pub struct TokensAlterArgs<'a> {
    /// `$replacements`.
    pub replacements: &'a mut Replacements,
    /// `$context['type']`.
    pub token_type: &'a str,
    /// `$context['tokens']`.
    pub tokens: &'a TokenList,
    /// `$context['data']`.
    pub data: &'a TokenData,
    /// `$context['options']`.
    pub options: &'a TokenOptions<'a>,
    /// `$bubbleable_metadata`.
    pub metadata: &'a mut CacheableMetadata,
}

impl fmt::Debug for TokensAlterArgs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokensAlterArgs")
            .field("token_type", &self.token_type)
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// `hook_tokens_alter()`.
    pub struct TokensAlter: "tokens_alter" {
        context<'a> = TokensAlterArgs<'a>;
        output = ();
    }
}

/// One token type of `hook_token_info()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenTypeInfo {
    /// The type (`node`).
    pub token_type: &'static str,
    /// `name`.
    pub name: &'static str,
    /// `description`.
    pub description: &'static str,
    /// `needs-data`.
    pub needs_data: Option<&'static str>,
}

/// One token of `hook_token_info()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfoItem {
    /// The type (`node`).
    pub token_type: &'static str,
    /// The token name (`title`).
    pub token: &'static str,
    /// `name`.
    pub name: &'static str,
    /// `description`.
    pub description: &'static str,
    /// `type`: the type of a chained token (`user`, `date`).
    pub chained_type: Option<&'static str>,
}

/// What one module's `hook_token_info()` returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenInfo {
    /// `types`.
    pub types: Vec<TokenTypeInfo>,
    /// `tokens`.
    pub tokens: Vec<TokenInfoItem>,
}

/// The context of `hook_token_info()` (none).
#[derive(Debug, Default)]
pub struct TokenInfoArgs;

rupal_hook::declare_hook! {
    /// `hook_token_info()`.
    pub struct TokenInfoHook: "token_info" {
        context<'a> = TokenInfoArgs;
        output = TokenInfo;
    }
}

/// The token service of one request: the hooks of the snapshot and the
/// environment.
#[derive(Clone, Copy)]
pub struct Token<'a> {
    hooks: &'a HookRegistry,
    env: &'a dyn TokenEnvironment,
}

impl fmt::Debug for Token<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Token").finish_non_exhaustive()
    }
}

/// `Token::scan()` without the service: `type => [name => original]`.
///
/// Pattern `\[([^\s\[\]:]+):([^\[\]]+)\]`: PCRE `\s` is ASCII whitespace
/// (space, `\t`, `\n`, `\v`, `\f`, `\r`) without the `u` modifier.
pub fn scan(text: &str) -> Vec<(String, TokenList)> {
    let b = text.as_bytes();
    let is_ws = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let mut out: Vec<(String, TokenList)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'[' {
            i += 1;
            continue;
        }
        // [type: one or more bytes, not whitespace, '[', ']' or ':'.
        let start = i;
        let mut j = i + 1;
        while j < b.len() && !is_ws(b[j]) && !matches!(b[j], b'[' | b']' | b':') {
            j += 1;
        }
        if j == i + 1 || j >= b.len() || b[j] != b':' {
            i += 1;
            continue;
        }
        let colon = j;
        // name: one or more bytes, not '[' or ']', then ']'.
        let mut k = colon + 1;
        while k < b.len() && !matches!(b[k], b'[' | b']') {
            k += 1;
        }
        if k == colon + 1 || k >= b.len() || b[k] != b']' {
            i += 1;
            continue;
        }
        // The delimiters are ASCII, so these are char boundaries.
        let ty = &text[start + 1..colon];
        let name = &text[colon + 1..k];
        let original = &text[start..=k];
        let pos = match out.iter().position(|(t, _)| t == ty) {
            Some(p) => p,
            None => {
                out.push((ty.to_owned(), Vec::new()));
                out.len() - 1
            }
        };
        let list = &mut out[pos].1;
        if let Some(slot) = list.iter_mut().find(|(n, _)| n == name) {
            slot.1 = original.to_owned();
        } else {
            list.push((name.to_owned(), original.to_owned()));
        }
        i = k + 1;
    }
    out
}

/// `Token::findWithPrefix($tokens, $prefix)` with the `:` delimiter.
pub fn find_with_prefix(tokens: &TokenList, prefix: &str) -> TokenList {
    let mut out: TokenList = Vec::new();
    for (name, raw) in tokens {
        if let Some((head, rest)) = name.split_once(':')
            && head == prefix
        {
            if let Some(slot) = out.iter_mut().find(|(n, _)| n == rest) {
                slot.1 = raw.clone();
            } else {
                out.push((rest.to_owned(), raw.clone()));
            }
        }
    }
    out
}

/// PHP `str_replace(array_keys($r), array_values($r), $text)`: each pair in
/// order on the result of the previous one.
fn str_replace_all(text: &str, pairs: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (search, replace) in pairs {
        if !search.is_empty() && out.contains(search.as_str()) {
            out = out.replace(search.as_str(), replace);
        }
    }
    out
}

impl<'a> Token<'a> {
    /// The service for a hook registry (the snapshot's) and an environment.
    pub fn new(hooks: &'a HookRegistry, env: &'a dyn TokenEnvironment) -> Self {
        Self { hooks, env }
    }

    /// The environment.
    pub fn env(&self) -> &'a dyn TokenEnvironment {
        self.env
    }

    /// `Token::scan()`.
    pub fn scan(&self, text: &str) -> Vec<(String, TokenList)> {
        scan(text)
    }

    /// `Token::findWithPrefix()`.
    pub fn find_with_prefix(&self, tokens: &TokenList, prefix: &str) -> TokenList {
        find_with_prefix(tokens, prefix)
    }

    /// `Token::replace()`: plain text values are HTML-escaped; the result is
    /// markup.
    ///
    /// # Errors
    ///
    /// [`TokenError`] from an implementation.
    pub fn replace(
        &self,
        text: &str,
        data: &TokenData,
        options: &TokenOptions<'_>,
        metadata: &mut CacheableMetadata,
    ) -> Result<String, TokenError> {
        self.do_replace(true, text, data, options, metadata)
    }

    /// `Token::replacePlain()`: markup values are made plain text.
    ///
    /// # Errors
    ///
    /// [`TokenError`] from an implementation.
    pub fn replace_plain(
        &self,
        text: &str,
        data: &TokenData,
        options: &TokenOptions<'_>,
        metadata: &mut CacheableMetadata,
    ) -> Result<String, TokenError> {
        self.do_replace(false, text, data, options, metadata)
    }

    fn do_replace(
        &self,
        markup: bool,
        text: &str,
        data: &TokenData,
        options: &TokenOptions<'_>,
        metadata: &mut CacheableMetadata,
    ) -> Result<String, TokenError> {
        let text_tokens = scan(text);
        if text_tokens.is_empty() {
            return Ok(text.to_owned());
        }
        let mut replacements = Replacements::new();
        for (ty, tokens) in &text_tokens {
            replacements.add_missing(self.generate(ty, tokens, data, options, metadata)?);
            if options.clear {
                let mut clear = Replacements::new();
                for (_, original) in tokens {
                    clear.set(original, TokenValue::plain(""));
                }
                replacements.add_missing(clear);
            }
        }
        for (_, value) in replacements.iter_mut() {
            *value = match (markup, &*value) {
                (true, TokenValue::Plain(s)) => {
                    TokenValue::Markup(rupal_component::html::escape(s))
                }
                (false, TokenValue::Markup(s)) => TokenValue::Plain(render_from_html(s)),
                (_, v) => v.clone(),
            };
        }
        if let Some(callback) = options.callback {
            callback(&mut replacements, data, options, metadata);
        }
        let pairs: Vec<(String, String)> = replacements
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().to_owned()))
            .collect();
        Ok(str_replace_all(text, &pairs))
    }

    /// `Token::generate()`: the replacements of one type (data
    /// cacheability, `hook_tokens()`, `hook_tokens_alter()`).
    ///
    /// # Errors
    ///
    /// [`TokenError`] from an implementation.
    pub fn generate(
        &self,
        token_type: &str,
        tokens: &TokenList,
        data: &TokenData,
        options: &TokenOptions<'_>,
        metadata: &mut CacheableMetadata,
    ) -> Result<Replacements, TokenError> {
        for (_, item) in data.iter() {
            let tags = match item {
                TokenDataItem::Node(n) => &n.cache_tags,
                TokenDataItem::User(u) => &u.cache_tags,
                TokenDataItem::Date(_) => continue,
            };
            metadata.add_tags(tags);
        }
        let mut replacements = Replacements::new();
        let outputs = {
            let mut args = TokensArgs {
                token_type,
                tokens,
                data,
                options,
                metadata: &mut *metadata,
                service: self,
            };
            self.hooks.invoke_all::<TokensHook>(&mut args)
        };
        for out in outputs {
            replacements.merge_over(out?);
        }
        let mut alter = TokensAlterArgs {
            replacements: &mut replacements,
            token_type,
            tokens,
            data,
            options,
            metadata,
        };
        self.hooks.invoke_all::<TokensAlter>(&mut alter);
        Ok(replacements)
    }

    /// `Token::getInfo()`: `hook_token_info()` of all modules (no cache:
    /// the hooks are compiled in).
    pub fn info(&self) -> TokenInfo {
        let mut info = TokenInfo::default();
        for part in self.hooks.invoke_all::<TokenInfoHook>(&mut TokenInfoArgs) {
            info.types.extend(part.types);
            info.tokens.extend(part.tokens);
        }
        info
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_like_php() {
        let s = scan("[node:title] [[node:nid]] [ x:y] [a:b c] [node:title] [site:] [:x] [d:e:f]");
        let flat: Vec<(String, String, String)> = s
            .iter()
            .flat_map(|(t, l)| {
                l.iter()
                    .map(move |(n, o)| (t.clone(), n.clone(), o.clone()))
            })
            .collect();
        assert_eq!(
            flat,
            vec![
                ("node".into(), "title".into(), "[node:title]".into()),
                ("node".into(), "nid".into(), "[node:nid]".into()),
                ("a".into(), "b c".into(), "[a:b c]".into()),
                ("d".into(), "e:f".into(), "[d:e:f]".into()),
            ]
        );
    }

    #[test]
    fn str_replace_is_sequential() {
        let pairs = vec![
            ("[a:b]".to_owned(), "[c:d]".to_owned()),
            ("[c:d]".to_owned(), "x".to_owned()),
        ];
        assert_eq!(str_replace_all("[a:b] [c:d]", &pairs), "x x");
    }
}
