//! Cache tag checksums (`CacheTagsChecksumInterface`, `CacheTagsChecksumTrait`,
//! `DatabaseCacheTagsChecksum` on the `cachetags` table).
//!
//! Each tag has an invalidation counter. The checksum of a tag list is the sum
//! of the counters. An item is valid while the sum is the same as when it was
//! saved.

use super::{Result, TagInvalidator};
use crate::merge_tags;
use rupal_database::schema::{ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec};
use rupal_database::{Args, CondValue, Connection, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

/// `CacheTagsChecksumInterface::INVALID_CHECKSUM_WHILE_IN_TRANSACTION`.
pub const INVALID_CHECKSUM_WHILE_IN_TRANSACTION: &str = "-1";

/// `CacheTagsChecksumInterface` (+ `CacheTagsChecksumPreloadInterface`).
#[async_trait::async_trait]
pub trait CacheTagsChecksum: Send + Sync + std::fmt::Debug {
    /// `getCurrentChecksum($tags)`.
    async fn get_current_checksum(&self, tags: &[String]) -> Result<String>;
    /// `isValid($checksum, $tags)`.
    async fn is_valid(&self, checksum: &str, tags: &[String]) -> Result<bool>;
    /// `registerCacheTagsForPreload($tags)`.
    fn register_for_preload(&self, _tags: &[String]) {}
    /// `reset()`.
    fn reset_checksums(&self);
}

#[derive(Debug, Default)]
struct State {
    invalidated_tags: HashSet<String>,
    delayed_tags: Vec<String>,
    tag_cache: HashMap<String, i64>,
    preload_tags: Vec<String>,
}

type SharedState = Arc<Mutex<State>>;

fn lock(state: &SharedState) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

tokio::task_local! {
    static REQUEST_STATE: SharedState;
}

/// The state of PHP's one `cache_tags.invalidator.checksum` service in one
/// request (`CacheTagsChecksumTrait`: `$invalidatedTags`, `$delayedTags`,
/// `$tagCache`, `$preloadTags`).
///
/// `rupal-http` runs each request in [`CacheTagsScope::scope`]. Inside it,
/// every [`DatabaseCacheTagsChecksum`] made during the request and
/// [`invalidate_tags_now`] share one state, so a tag is invalidated (its
/// `cachetags` counter incremented) at most once per request, until a cache
/// write with the tag computes a checksum (`getCurrentChecksum()` forgets
/// that the tag was invalidated, so a later invalidation counts again), like
/// PHP's `invalidateTags()`. Outside a scope (CLI commands, tests) each
/// checksum service has its own state and [`invalidate_tags_now`] increments
/// on every call.
#[derive(Debug, Clone, Default)]
pub struct CacheTagsScope {
    state: SharedState,
}

impl CacheTagsScope {
    /// Runs `fut` (a request) with a new, empty checksum state.
    pub async fn scope<F: std::future::Future>(fut: F) -> F::Output {
        REQUEST_STATE.scope(SharedState::default(), fut).await
    }

    /// The scope of the current task, to carry into a spawned task (the
    /// streamed BigPipe body).
    pub fn current() -> Option<Self> {
        REQUEST_STATE
            .try_with(|s| Self {
                state: Arc::clone(s),
            })
            .ok()
    }

    /// Runs `fut` in this scope (the same state as the request).
    pub async fn enter<F: std::future::Future>(self, fut: F) -> F::Output {
        REQUEST_STATE.scope(self.state, fut).await
    }
}

fn request_state() -> Option<SharedState> {
    REQUEST_STATE.try_with(Arc::clone).ok()
}

/// `DatabaseCacheTagsChecksum` (service `cache_tags.invalidator.checksum`).
///
/// Invalidations inside a transaction are delayed like in PHP. Rupal has no
/// post-transaction callbacks yet: the code that commits the root
/// transaction calls [`DatabaseCacheTagsChecksum::root_transaction_end`].
///
/// Made inside a [`CacheTagsScope`], it uses the request's state (one
/// service per request, like PHP's container); else a state of its own.
#[derive(Debug)]
pub struct DatabaseCacheTagsChecksum {
    conn: Arc<Connection>,
    state: SharedState,
}

impl DatabaseCacheTagsChecksum {
    /// A checksum provider on `conn`: the request's state inside a
    /// [`CacheTagsScope`], else a new one.
    pub fn new(conn: Arc<Connection>) -> Self {
        Self {
            conn,
            state: request_state().unwrap_or_default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// `schemaDefinition()` of the `cachetags` table.
    pub fn schema_definition() -> TableSpec {
        TableSpec {
            description: Some("Cache table for tracking cache tag invalidations.".into()),
            fields: vec![
                (
                    "tag".into(),
                    FieldSpec {
                        description: Some("Namespace-prefixed tag string.".into()),
                        ..FieldSpec::of(ColumnType::VarcharAscii)
                            .length(255)
                            .not_null(true)
                            .default_value(DefaultValue::Str(String::new()))
                    },
                ),
                (
                    "invalidations".into(),
                    FieldSpec {
                        description: Some("Number incremented when the tag is invalidated.".into()),
                        ..FieldSpec::of(ColumnType::Int)
                            .not_null(true)
                            .default_value(DefaultValue::Int(0))
                    },
                ),
            ],
            primary_key: vec![KeyColumn::new("tag")],
            ..TableSpec::default()
        }
    }

    /// `ensureTableExists()`: `false` only for a non-database error.
    async fn ensure_table_exists(&self) -> bool {
        ensure_cachetags_table(&self.conn).await
    }

    /// `rootTransactionEndCallback($success)`: runs the delayed
    /// invalidations after a commit, drops them after a rollback.
    pub async fn root_transaction_end(&self, success: bool) -> Result<()> {
        let delayed = std::mem::take(&mut self.state().delayed_tags);
        if success && !delayed.is_empty() {
            self.do_invalidate_tags(&delayed).await?;
        }
        Ok(())
    }

    async fn do_invalidate_tags(&self, tags: &[String]) -> Result<()> {
        increment_tags(&self.conn, tags).await
    }

    async fn get_tag_invalidation_counts(&self, tags: &[String]) -> Result<HashMap<String, i64>> {
        let mut q = self.conn.select("cachetags", None);
        q.fields("cachetags", &["tag", "invalidations"]).condition(
            "tag",
            CondValue::list(tags.iter().map(String::as_str)),
            "IN",
        );
        match self.conn.execute_select(&q).await {
            Ok(rows) => Ok(rows
                .iter()
                .filter_map(|r| Some((r.get_str("tag")?.to_owned(), r.get_i64("invalidations")?)))
                .collect()),
            Err(e) => {
                if !self.ensure_table_exists().await {
                    return Err(e.into());
                }
                Ok(HashMap::new())
            }
        }
    }

    async fn calculate_checksum(&self, tags: &[String]) -> Result<i64> {
        if tags.is_empty() {
            return Ok(0);
        }
        let query_tags: Vec<String> = {
            let mut st = self.state();
            let mut q: Vec<String> = Vec::new();
            let preload = std::mem::take(&mut st.preload_tags);
            for t in tags.iter().chain(&preload) {
                if !st.tag_cache.contains_key(t) && !q.contains(t) {
                    q.push(t.clone());
                }
            }
            q
        };
        if !query_tags.is_empty() {
            let counts = self.get_tag_invalidation_counts(&query_tags).await?;
            let mut st = self.state();
            for t in query_tags {
                let n = counts.get(&t).copied().unwrap_or(0);
                st.tag_cache.insert(t, n);
            }
        }
        let st = self.state();
        Ok(tags
            .iter()
            .map(|t| st.tag_cache.get(t).copied().unwrap_or(0))
            .sum())
    }

    fn intersects_delayed(&self, tags: &[String]) -> bool {
        let st = self.state();
        !st.delayed_tags.is_empty() && tags.iter().any(|t| st.delayed_tags.contains(t))
    }
}

#[async_trait::async_trait]
impl CacheTagsChecksum for DatabaseCacheTagsChecksum {
    async fn get_current_checksum(&self, tags: &[String]) -> Result<String> {
        if self.intersects_delayed(tags) {
            return Ok(INVALID_CHECKSUM_WHILE_IN_TRANSACTION.to_owned());
        }
        {
            let mut st = self.state();
            for t in tags {
                st.invalidated_tags.remove(t);
            }
        }
        Ok(self.calculate_checksum(tags).await?.to_string())
    }

    async fn is_valid(&self, checksum: &str, tags: &[String]) -> Result<bool> {
        if tags.is_empty() {
            return Ok(true);
        }
        if self.intersects_delayed(tags) {
            return Ok(false);
        }
        Ok(checksum == self.calculate_checksum(tags).await?.to_string())
    }

    fn register_for_preload(&self, tags: &[String]) {
        let mut st = self.state();
        let add: Vec<String> = tags
            .iter()
            .filter(|t| !st.delayed_tags.contains(t))
            .cloned()
            .collect();
        st.preload_tags.extend(add);
    }

    fn reset_checksums(&self) {
        let mut st = self.state();
        st.tag_cache.clear();
        st.invalidated_tags.clear();
    }
}

#[async_trait::async_trait]
impl TagInvalidator for DatabaseCacheTagsChecksum {
    async fn invalidate_tags(&self, tags: &[String]) -> Result<()> {
        let tags: Vec<String> = {
            let mut st = self.state();
            let mut out = Vec::new();
            for t in tags {
                if st.invalidated_tags.insert(t.clone()) {
                    st.tag_cache.remove(t);
                    out.push(t.clone());
                }
            }
            out
        };
        if tags.is_empty() {
            return Ok(());
        }
        if self.conn.in_transaction().await {
            let mut st = self.state();
            let merged = merge_tags([st.delayed_tags.as_slice(), tags.as_slice()]);
            st.delayed_tags = merged;
            return Ok(());
        }
        self.do_invalidate_tags(&tags).await
    }

    fn reset(&self) {
        self.reset_checksums();
    }

    async fn purge(&self) -> Result<()> {
        let q = self.conn.truncate("cachetags");
        if let Err(e) = self.conn.execute_truncate(&q).await
            && !self.ensure_table_exists().await
        {
            return Err(e.into());
        }
        self.reset_checksums();
        Ok(())
    }
}

async fn ensure_cachetags_table(conn: &Connection) -> bool {
    match conn
        .create_table("cachetags", &DatabaseCacheTagsChecksum::schema_definition())
        .await
    {
        Ok(()) => true,
        // Drupal catches DatabaseException (the table exists) too.
        Err(_) => conn.table_exists("cachetags").await.unwrap_or(false),
    }
}

/// `DatabaseCacheTagsChecksum::doInvalidateTags()`: one upsert per tag.
async fn increment_tags(conn: &Connection, tags: &[String]) -> Result<()> {
    for tag in tags {
        let mut q = conn.upsert("cachetags");
        q.key("tag")
            .fields(&["tag", "invalidations"])
            .values(vec![Value::from(tag.as_str()), Value::Int(1)])
            .update_expression(
                "invalidations",
                "{cachetags}.[invalidations] + 1",
                Args::new(),
            );
        if let Err(e) = conn.execute_upsert(&q).await {
            // PHP does not retry: a new table has no checksums to change.
            if !ensure_cachetags_table(conn).await {
                return Err(e.into());
            }
            return Ok(());
        }
    }
    Ok(())
}

/// `Cache::invalidateTags($tags)`: increments the counter of each tag
/// (duplicates once) in `cachetags` at once. Use it after a commit (config
/// saves, entity saves, CLI commands): items of every bin (`cache_page`,
/// `cache_dynamic_page_cache`, `cache_render`, ...) with one of the tags
/// become invalid, in Rupal and in PHP Drupal.
///
/// Inside a [`CacheTagsScope`] (a request) the rule of PHP's
/// `CacheTagsChecksumTrait::invalidateTags()` holds: a tag that this request
/// already invalidated is skipped until a cache write with the tag computed
/// a checksum (`getCurrentChecksum()`), and the request's counter cache
/// forgets the tag. Inside a transaction the increment is a statement of the
/// transaction: it is committed or rolled back with it, the same counters as
/// PHP's `rootTransactionEndCallback()` after the commit (PHP's
/// `INVALID_CHECKSUM_WHILE_IN_TRANSACTION` reads are not emulated here; the
/// callers invalidate after their commit). Outside a scope every call
/// increments.
///
/// # Errors
///
/// A database error.
pub async fn invalidate_tags_now(conn: &Connection, tags: &[String]) -> Result<()> {
    let mut tags = merge_tags([tags]);
    if let Some(state) = request_state() {
        let mut st = lock(&state);
        tags.retain(|t| {
            if st.invalidated_tags.insert(t.clone()) {
                st.tag_cache.remove(t);
                true
            } else {
                false
            }
        });
    }
    if tags.is_empty() {
        return Ok(());
    }
    increment_tags(conn, &tags).await
}
