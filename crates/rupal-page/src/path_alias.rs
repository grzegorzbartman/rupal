//! Path aliases of the `path_alias` module:
//! `AliasRepository::lookupBySystemPath()`/`lookupByAlias()`,
//! `AliasManager::getAliasByPath()`/`getPathByAlias()` and the outbound
//! `AliasPathProcessor` (priority 300, before the language processor).
//!
//! The published aliases of the site are read once per request
//! ([`AliasMap::load`]); lookups are then synchronous, so the outbound
//! processor can run inside URL generation. PHP queries one path at a time
//! (with the `path_alias_prefix_list` cache); the results are the same.
//! A request that saves or deletes an alias reloads its [`AliasCell`]
//! (PHP: `AliasManager::cacheClear()` in `PathAlias::postSave()`), so the
//! redirect after saving a new node is its new alias.

use std::collections::HashMap;
use std::sync::Arc;

use rupal_php_compat::PhpArray;
use rupal_routing::{GeneratedUrl, OutboundPathProcessor};

/// `LanguageInterface::LANGCODE_NOT_SPECIFIED`.
const UND: &str = "und";

/// One `path_alias` row (`status = 1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathAlias {
    /// `id`.
    pub id: i64,
    /// `path` (`/node/1`).
    pub path: String,
    /// `alias` (`/recipes/deep-mediterranean-quiche`).
    pub alias: String,
    /// `langcode`.
    pub langcode: String,
}

/// The published path aliases of a site, by path and by alias.
#[derive(Debug, Clone, Default)]
pub struct AliasMap {
    rows: Vec<PathAlias>,
    by_path: HashMap<String, Vec<usize>>,
    by_alias: HashMap<String, Vec<usize>>,
}

/// The `LIKE` key of a path or alias: case-insensitive (MySQL's
/// `utf8mb4_general_ci`, PostgreSQL's `ILIKE`, SQLite's `LIKE`).
fn key(s: &str) -> String {
    s.to_lowercase()
}

impl AliasMap {
    /// The map of the given rows.
    pub fn new(rows: Vec<PathAlias>) -> Self {
        let mut map = Self {
            rows,
            ..Self::default()
        };
        for (i, r) in map.rows.iter().enumerate() {
            map.by_path.entry(key(&r.path)).or_default().push(i);
            map.by_alias.entry(key(&r.alias)).or_default().push(i);
        }
        map
    }

    /// Reads the published aliases (`path_alias` rows with `status = 1`):
    /// `AliasRepository::getBaseQuery()`, in a workspace
    /// `WorkspacesAliasRepository::getBaseQuery()` (the workspace's
    /// revisions of the aliases).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(conn: &rupal_database::Connection) -> Result<Self, rupal_database::Error> {
        let mut query = rupal_entity::workspaces::active_path_alias_base_query(conn.driver());
        query.fields("base_table", &["id", "path", "alias", "langcode"]);
        let rows = conn.execute_select(&query).await?;
        let text = |r: &rupal_database::Row, k: &str| {
            r.get(k)
                .and_then(rupal_database::Value::to_php_string)
                .unwrap_or_default()
        };
        Ok(Self::new(
            rows.iter()
                .map(|r| PathAlias {
                    id: r
                        .get("id")
                        .and_then(rupal_database::Value::as_i64)
                        .unwrap_or(0),
                    path: text(r, "path"),
                    alias: text(r, "alias"),
                    langcode: text(r, "langcode"),
                })
                .collect(),
        ))
    }

    /// Whether the site has no published alias.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// `addLanguageFallback()` + `orderBy('id', 'DESC')`: the row in
    /// `langcode` before the language-neutral one, the newest first.
    fn pick(&self, candidates: Option<&Vec<usize>>, langcode: &str) -> Option<&PathAlias> {
        candidates?
            .iter()
            .map(|i| &self.rows[*i])
            .filter(|r| r.langcode == langcode || (r.langcode == UND && langcode != UND))
            .max_by_key(|r| (r.langcode == langcode, r.id))
    }

    /// `AliasManager::getAliasByPath($path, $langcode)`: the alias of a
    /// system path, or the path.
    pub fn alias_by_path<'a>(&'a self, path: &'a str, langcode: &str) -> &'a str {
        if path == "/" {
            return path;
        }
        self.pick(self.by_path.get(&key(path)), langcode)
            .map_or(path, |r| r.alias.as_str())
    }

    /// `AliasManager::getPathByAlias($alias, $langcode)`: the system path
    /// of an alias, or the alias.
    pub fn path_by_alias<'a>(&'a self, alias: &'a str, langcode: &str) -> &'a str {
        self.pick(self.by_alias.get(&key(alias)), langcode)
            .map_or(alias, |r| r.path.as_str())
    }
}

/// The aliases of one request as its outbound processor sees them: the map
/// read at the start of the request, replaced by [`AliasCell::reload`] when
/// the request saved or deleted a `path_alias` (PHP's
/// `AliasManager::cacheClear()`: the redirect URL generated after the save
/// is the new alias).
#[derive(Debug, Clone, Default)]
pub struct AliasCell(Arc<std::sync::RwLock<Arc<AliasMap>>>);

impl AliasCell {
    /// A cell with the given map.
    #[must_use]
    pub fn new(map: Arc<AliasMap>) -> Self {
        Self(Arc::new(std::sync::RwLock::new(map)))
    }

    /// The current map.
    #[must_use]
    pub fn get(&self) -> Arc<AliasMap> {
        match self.0.read() {
            Ok(m) => Arc::clone(&m),
            Err(e) => Arc::clone(&e.into_inner()),
        }
    }

    /// Replaces the map.
    pub fn set(&self, map: AliasMap) {
        match self.0.write() {
            Ok(mut m) => *m = Arc::new(map),
            Err(e) => *e.into_inner() = Arc::new(map),
        }
    }

    /// Reads the published aliases again (after an alias save or delete).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn reload(
        &self,
        conn: &rupal_database::Connection,
    ) -> Result<(), rupal_database::Error> {
        self.set(AliasMap::load(conn).await?);
        Ok(())
    }
}

/// `AliasPathProcessor::processOutbound()`: the alias of the path in the
/// URL's language (`$options['language']`, else the URL language of the
/// request), unless `$options['alias']` is set.
#[derive(Debug, Clone)]
pub struct AliasPathProcessor {
    /// The aliases of the request.
    pub aliases: AliasCell,
    /// `getCurrentLanguage(TYPE_URL)->getId()`.
    pub url_language: String,
}

impl OutboundPathProcessor for AliasPathProcessor {
    fn process_outbound(
        &self,
        path: &str,
        options: &mut PhpArray,
        _metadata: &mut GeneratedUrl,
    ) -> String {
        if options
            .get("alias")
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
        {
            return path.to_owned();
        }
        let langcode = crate::context::language_option_id(options.get("language"))
            .unwrap_or_else(|| self.url_language.clone());
        let langcode = if langcode.is_empty() {
            self.url_language.clone()
        } else {
            langcode
        };
        let aliases = self.aliases.get();
        let path = aliases.alias_by_path(path, &langcode);
        if path.starts_with("//") {
            format!("/{}", path.trim_start_matches('/'))
        } else {
            path.to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::Value;

    fn row(id: i64, path: &str, alias: &str, langcode: &str) -> PathAlias {
        PathAlias {
            id,
            path: path.into(),
            alias: alias.into(),
            langcode: langcode.into(),
        }
    }

    /// demo_umami's rows of node 1, plus a neutral alias and a newer one.
    fn umami() -> AliasMap {
        AliasMap::new(vec![
            row(5, "/node/1", "/recipes/deep-mediterranean-quiche", "en"),
            row(6, "/node/1", "/recipes/quiche-mediterráneo-profundo", "es"),
            row(7, "/node/2", "/neutral", "und"),
            row(8, "/node/3", "/old", "en"),
            row(9, "/node/3", "/new", "en"),
        ])
    }

    #[test]
    fn lookups_in_the_language_with_the_neutral_fallback() {
        let m = umami();
        assert_eq!(
            m.alias_by_path("/node/1", "en"),
            "/recipes/deep-mediterranean-quiche"
        );
        assert_eq!(
            m.alias_by_path("/node/1", "es"),
            "/recipes/quiche-mediterráneo-profundo"
        );
        assert_eq!(m.alias_by_path("/node/1", "de"), "/node/1");
        assert_eq!(m.alias_by_path("/node/2", "es"), "/neutral");
        assert_eq!(m.alias_by_path("/node/3", "en"), "/new");
        assert_eq!(m.alias_by_path("/", "en"), "/");
        assert_eq!(
            m.path_by_alias("/recipes/Deep-Mediterranean-Quiche", "en"),
            "/node/1"
        );
        assert_eq!(
            m.path_by_alias("/recipes/deep-mediterranean-quiche", "es"),
            "/recipes/deep-mediterranean-quiche"
        );
        assert_eq!(m.path_by_alias("/neutral", "und"), "/node/2");
        assert_eq!(m.path_by_alias("/old", "en"), "/node/3");
    }

    #[test]
    fn outbound_uses_the_language_option_then_the_url_language() {
        let p = AliasPathProcessor {
            aliases: AliasCell::new(Arc::new(umami())),
            url_language: "es".into(),
        };
        let mut md = GeneratedUrl::default();
        let mut o = PhpArray::new();
        assert_eq!(
            p.process_outbound("/node/1", &mut o, &mut md),
            "/recipes/quiche-mediterráneo-profundo"
        );
        o.insert("language", Value::str("en"));
        assert_eq!(
            p.process_outbound("/node/1", &mut o, &mut md),
            "/recipes/deep-mediterranean-quiche"
        );
        o.insert("alias", Value::Bool(true));
        assert_eq!(p.process_outbound("/node/1", &mut o, &mut md), "/node/1");
    }

    /// A request that saved an alias generates its redirect with it (the
    /// node add form: PHP redirects to `/nform-journey-ml`, not `/node/2`).
    #[test]
    fn outbound_sees_an_alias_saved_during_the_request() {
        let cell = AliasCell::new(Arc::new(AliasMap::default()));
        let p = AliasPathProcessor {
            aliases: cell.clone(),
            url_language: "en".into(),
        };
        let mut md = GeneratedUrl::default();
        let mut o = PhpArray::new();
        assert_eq!(p.process_outbound("/node/2", &mut o, &mut md), "/node/2");
        cell.set(AliasMap::new(vec![
            row(1, "/node/2", "/nform-journey-ml", "en"),
            row(2, "/node/1", "/hallo-welt", "de"),
        ]));
        assert_eq!(
            p.process_outbound("/node/2", &mut o, &mut md),
            "/nform-journey-ml"
        );
        o.insert("language", Value::str("de"));
        assert_eq!(
            p.process_outbound("/node/1", &mut o, &mut md),
            "/hallo-welt"
        );
    }
}
