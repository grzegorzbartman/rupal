//! `ViewUI` in the shared tempstore `views`.
//!
//! The edit page keeps a view that is being edited in
//! `key_value_expire` (collection `tempstore.shared.views`, key = view ID)
//! as PHP writes it: a serialized `stdClass` `{owner, data, updated}` whose
//! `data` is a `Drupal\views_ui\ViewUI` object with the `Drupal\views\Entity
//! \View` in `storage`. Rupal writes the same bytes as PHP, except
//! `stringTranslation` (PHP stores its `TranslationManager` once a form
//! called `$this->t()`; Rupal stores `NULL`, which PHP fills again on the
//! next call). So PHP reads Rupal's rows and Rupal reads PHP's: an edit
//! survives a switch in both directions.
//!
//! Reading uses a class allowlist (`ALLOWED_CLASSES`); a row with another
//! class (a contrib translator) cannot be read and the edit page says so.

use std::sync::Arc;

use rupal_database::{Connection, Value as DbValue};
use rupal_kernel::TimeInterface;
use rupal_php_compat::{
    ArrayKey, ClassAllowlist, ClassName, PhpArray, PhpObject, UnserializeOptions, Value, serialize,
    unserialize_with,
};

/// The classes of a `ViewUI` row that Rupal reads (PHP with the core
/// translators: `CustomStrings`, and `LocaleTranslation` with locale).
pub const ALLOWED_CLASSES: &[&str] = &[
    "stdClass",
    "Drupal\\views_ui\\ViewUI",
    "Drupal\\views\\Entity\\View",
    "Drupal\\Core\\TempStore\\Lock",
    "Drupal\\Core\\StringTranslation\\TranslationManager",
    "Drupal\\Core\\StringTranslation\\Translator\\CustomStrings",
    "Drupal\\locale\\LocaleTranslation",
];

/// `$settings['tempstore_expire']` default (one week).
pub const DEFAULT_EXPIRE: i64 = 604_800;

const COLLECTION: &str = "tempstore.shared.views";
const VIEW_UI: &str = "Drupal\\views_ui\\ViewUI";
const VIEW: &str = "Drupal\\views\\Entity\\View";
const LOCK: &str = "Drupal\\Core\\TempStore\\Lock";

/// An error of the views tempstore.
#[derive(Debug)]
pub enum UiError {
    /// A database error.
    Database(String),
    /// A row that is not a `ViewUI` Rupal can read.
    Format(String),
    /// The semaphore could not be acquired (PHP `TempStoreException`).
    Lock(String),
}

impl std::error::Error for UiError {}

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(e) => write!(f, "views tempstore: {e}"),
            Self::Format(e) => write!(f, "views tempstore item: {e}"),
            Self::Lock(e) => f.write_str(e),
        }
    }
}

fn db(e: impl std::fmt::Display) -> UiError {
    UiError::Database(e.to_string())
}

/// `Drupal\Core\TempStore\Lock`: who edits the view since when.
#[derive(Debug, Clone, PartialEq)]
pub struct UiLock {
    /// `getOwnerId()` (PHP stores the user ID as a string).
    pub owner: Value,
    /// `getUpdated()` (request time of the last change).
    pub updated: i64,
}

impl UiLock {
    /// The owner as a user ID (`0` when it is a session's random owner).
    #[must_use]
    pub fn owner_uid(&self) -> u64 {
        match &self.owner {
            Value::Int(n) => u64::try_from(*n).unwrap_or(0),
            Value::String(s) => String::from_utf8_lossy(s).parse().unwrap_or(0),
            _ => 0,
        }
    }

    fn to_php(&self) -> Value {
        let mut props = PhpArray::new();
        props.insert(private(LOCK, "ownerId").as_str(), self.owner.clone());
        props.insert(private(LOCK, "updated").as_str(), Value::Int(self.updated));
        object(LOCK, props)
    }

    fn from_php(v: &Value) -> Option<Self> {
        let Value::Object(o) = v else {
            return None;
        };
        Some(Self {
            owner: o.prop("ownerId").cloned().unwrap_or(Value::Null),
            updated: o.prop("updated").map_or(0, int_of),
        })
    }
}

/// `Drupal\views_ui\ViewUI`: the view being edited and the UI state.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewUi {
    /// The view's values (the config array: `id`, `label`, `display`, ...).
    pub storage: PhpArray,
    /// `$changed`: the view has unsaved changes.
    pub changed: bool,
    /// `$changed_display`: display ID → TRUE for the displays with changes.
    pub changed_display: PhpArray,
    /// `$lock`: the tempstore metadata when the view came from the store.
    pub lock: Option<UiLock>,
    /// `$stack`: the forms still to show (add handler + configure).
    pub stack: Value,
    /// `$temporary_options` (handler config forms of a stack).
    pub temporary_options: Value,
    /// `$form_cache`: a dynamic property (`#[AllowDynamicProperties]`) that
    /// `RearrangeFilter` sets while groups are added or removed (`key`,
    /// `groups`, `handlers`); serialized after the declared properties.
    pub form_cache: Option<Value>,
    /// The `View` object's runtime properties (`originalId`, `_core`, ...)
    /// that are not config keys, kept as read.
    entity_extra: Option<PhpArray>,
}

/// The `View` properties in PHP's order (`get_object_vars()` order of the
/// class hierarchy) with their defaults; `None` = a config key.
type PropDefault = Option<fn() -> Value>;

const VIEW_PROPS: &[(&str, PropDefault)] = &[
    ("enforceIsNew", Some(|| Value::Null)),
    ("typedData", Some(|| Value::Null)),
    ("originalEntity", Some(|| Value::Null)),
    ("entityTypeId", Some(|| Value::str("view"))),
    ("cacheContexts", Some(empty)),
    ("cacheTags", Some(empty)),
    ("cacheMaxAge", Some(|| Value::Int(-1))),
    ("_serviceIds", Some(empty)),
    ("_entityStorages", Some(empty)),
    ("originalId", None),
    ("status", None),
    ("uuid", None),
    ("langcode", None),
    ("third_party_settings", None),
    ("_core", None),
    ("trustedData", Some(|| Value::Bool(false))),
    ("dependencies", None),
    ("isSyncing", Some(|| Value::Bool(false))),
    ("base_table", None),
    ("id", None),
    ("label", None),
    ("description", None),
    ("tag", None),
    ("display", None),
    ("base_field", None),
    ("module", None),
    ("stringTranslation", Some(|| Value::Null)),
];

fn empty() -> Value {
    Value::Array(PhpArray::new())
}

fn protected(name: &str) -> String {
    format!("\0*\0{name}")
}

fn private(class: &str, name: &str) -> String {
    format!("\0{class}\0{name}")
}

fn object(class: &str, props: PhpArray) -> Value {
    Value::Object(PhpObject {
        class: ClassName::new(class),
        props,
    })
}

fn int_of(v: &Value) -> i64 {
    match v {
        Value::Int(n) => *n,
        Value::String(s) => String::from_utf8_lossy(s).parse().unwrap_or(0),
        Value::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

impl ViewUi {
    /// `new ViewUI($entity)`: a stored view, not changed.
    #[must_use]
    pub fn new(storage: PhpArray) -> Self {
        Self {
            storage,
            changed: false,
            changed_display: PhpArray::new(),
            lock: None,
            stack: Value::Null,
            temporary_options: Value::Null,
            form_cache: None,
            entity_extra: None,
        }
    }

    /// `id()`.
    #[must_use]
    pub fn id(&self) -> String {
        rupal_form::php::str_of(&self.storage, "id")
    }

    /// The `display` array (display ID → display).
    #[must_use]
    pub fn displays(&self) -> PhpArray {
        match self.storage.get("display") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `isLocked()`: the view is in the store for another user.
    #[must_use]
    pub fn is_locked(&self, uid: u64) -> bool {
        // PHP `$lock->getOwnerId() != $currentUser->id()`.
        self.lock.as_ref().is_some_and(|l| {
            let owner = match &l.owner {
                Value::String(s) => String::from_utf8_lossy(s).into_owned(),
                Value::Int(n) => n.to_string(),
                _ => String::new(),
            };
            owner != uid.to_string()
        })
    }

    /// The View entity object as PHP serializes it.
    fn entity_to_php(&self) -> Value {
        let mut props = PhpArray::new();
        for (name, default) in VIEW_PROPS {
            let key = protected(name);
            let kept = self
                .entity_extra
                .as_ref()
                .and_then(|e| e.get(key.as_str()))
                .cloned();
            let value = match (name, default) {
                // Runtime properties: the ones read from PHP's row, else
                // the class defaults.
                (_, Some(d)) => kept.unwrap_or_else(d),
                (&"originalId", None) => {
                    kept.unwrap_or_else(|| self.storage.get("id").cloned().unwrap_or(Value::Null))
                }
                (&"status", None) => Value::Bool(truthy(self.storage.get("status"))),
                (&"third_party_settings" | &"_core" | &"dependencies", None) => {
                    self.storage.get(*name).cloned().unwrap_or_else(empty)
                }
                (&"description" | &"tag", None) => self
                    .storage
                    .get(*name)
                    .cloned()
                    .unwrap_or_else(|| Value::str("")),
                (&"base_table", None) => self
                    .storage
                    .get(*name)
                    .cloned()
                    .unwrap_or_else(|| Value::str("node")),
                (&"base_field", None) => self
                    .storage
                    .get(*name)
                    .cloned()
                    .unwrap_or_else(|| Value::str("nid")),
                (&"module", None) => self
                    .storage
                    .get(*name)
                    .cloned()
                    .unwrap_or_else(|| Value::str("views")),
                (&"display", None) => self.storage.get(*name).cloned().unwrap_or_else(empty),
                (_, None) => self.storage.get(*name).cloned().unwrap_or(Value::Null),
            };
            props.insert(key.as_str(), value);
        }
        object(VIEW, props)
    }

    /// The `ViewUI` object as PHP serializes it (`ViewUI::cacheSet()`).
    #[must_use]
    pub fn to_php(&self) -> Value {
        let mut props = PhpArray::new();
        props.insert("editing", Value::Bool(false));
        // `public $changed_display;` is NULL until a form with an executable
        // display stores the first entry (`EditDetails` stores none).
        props.insert(
            "changed_display",
            if self.changed_display.is_empty() {
                Value::Null
            } else {
                Value::Array(self.changed_display.clone())
            },
        );
        props.insert("render_time", Value::Null);
        props.insert(
            private(VIEW_UI, "lock").as_str(),
            self.lock.as_ref().map_or(Value::Null, UiLock::to_php),
        );
        props.insert("changed", Value::Bool(self.changed));
        props.insert("temporary_options", self.temporary_options.clone());
        props.insert("stack", self.stack.clone());
        props.insert("live_preview", Value::Null);
        props.insert(protected("additionalQueries").as_str(), Value::Null);
        props.insert(private(VIEW_UI, "isSyncing").as_str(), Value::Bool(false));
        props.insert(
            private(VIEW_UI, "isUninstalling").as_str(),
            Value::Bool(false),
        );
        props.insert(protected("entityType").as_str(), Value::str("view"));
        props.insert(protected("storage").as_str(), self.entity_to_php());
        props.insert(protected("stringTranslation").as_str(), Value::Null);
        if let Some(cache) = &self.form_cache {
            props.insert("form_cache", cache.clone());
        }
        object(VIEW_UI, props)
    }

    /// Reads a `ViewUI` object (the `data` of a tempstore item).
    ///
    /// # Errors
    ///
    /// Not a `ViewUI` with a `View` in `storage`.
    pub fn from_php(v: &Value) -> Result<Self, UiError> {
        let Value::Object(ui) = v else {
            return Err(UiError::Format("not an object".into()));
        };
        if ui.class.as_str() != VIEW_UI {
            return Err(UiError::Format(format!("class {}", ui.class.as_str())));
        }
        let Some(Value::Object(entity)) = ui.prop("storage") else {
            return Err(UiError::Format("no View in storage".into()));
        };
        let mut storage = PhpArray::new();
        let mut extra = PhpArray::new();
        // The config keys in the order of `View::toArray()` is not needed
        // here: the save casts with the schema. Keep the props as read.
        for (k, v) in entity.props.iter() {
            let ArrayKey::Str(raw) = k else { continue };
            let name = unmangled(raw);
            let is_config = VIEW_PROPS
                .iter()
                .any(|(n, d)| d.is_none() && *n == name && name != "originalId");
            if is_config {
                storage.insert(name.as_str(), v.clone());
            } else {
                extra.insert(String::from_utf8_lossy(raw).as_ref(), v.clone());
            }
        }
        // The stored string translation is not kept (Rupal writes NULL).
        extra.remove(protected("stringTranslation").as_str());
        Ok(Self {
            storage,
            changed: truthy(ui.prop("changed")),
            changed_display: match ui.prop("changed_display") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            },
            lock: ui.prop("lock").and_then(UiLock::from_php),
            stack: ui.prop("stack").cloned().unwrap_or(Value::Null),
            temporary_options: ui.prop("temporary_options").cloned().unwrap_or(Value::Null),
            form_cache: ui.prop("form_cache").cloned(),
            entity_extra: Some(extra),
        })
    }

    /// The view's values for `View::save()` (config keys only).
    #[must_use]
    pub fn config_values(&self) -> PhpArray {
        let mut out = PhpArray::new();
        for key in [
            "uuid",
            "langcode",
            "status",
            "dependencies",
            "third_party_settings",
            "_core",
            "id",
            "label",
            "module",
            "description",
            "tag",
            "base_table",
            "base_field",
            "display",
        ] {
            if let Some(v) = self.storage.get(key) {
                if matches!(key, "third_party_settings" | "_core")
                    && matches!(v, Value::Array(a) if a.is_empty())
                {
                    continue;
                }
                out.insert(key, v.clone());
            }
        }
        out
    }
}

fn unmangled(raw: &[u8]) -> String {
    if raw.first() == Some(&0)
        && let Some(pos) = raw[1..].iter().position(|b| *b == 0)
    {
        return String::from_utf8_lossy(&raw[pos + 2..]).into_owned();
    }
    String::from_utf8_lossy(raw).into_owned()
}

/// A tempstore item: the owner, the `ViewUI` and the time of the change.
#[derive(Debug, Clone)]
pub struct StoredView {
    /// The view.
    pub view: ViewUi,
    /// `getMetadata()`: owner and updated.
    pub lock: UiLock,
}

/// Encodes a tempstore item (`(object) ['owner', 'data', 'updated']`).
#[must_use]
pub fn encode_item(owner: &Value, view: &ViewUi, updated: i64) -> Vec<u8> {
    let mut props = PhpArray::new();
    props.insert("owner", owner.clone());
    props.insert("data", view.to_php());
    props.insert("updated", Value::Int(updated));
    serialize(&object("stdClass", props))
}

/// Decodes a tempstore item.
///
/// # Errors
///
/// Not PHP serialized data of the allowed classes, or not a `ViewUI`.
pub fn decode_item(bytes: &[u8]) -> Result<StoredView, UiError> {
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(ALLOWED_CLASSES.iter().copied()),
        ..UnserializeOptions::default()
    };
    let v = unserialize_with(bytes, &opts).map_err(|e| UiError::Format(e.to_string()))?;
    let Value::Object(item) = &v else {
        return Err(UiError::Format("not an object".into()));
    };
    let view = ViewUi::from_php(item.prop("data").unwrap_or(&Value::Null))?;
    Ok(StoredView {
        view,
        lock: UiLock {
            owner: item.prop("owner").cloned().unwrap_or(Value::Null),
            updated: item.prop("updated").map_or(0, int_of),
        },
    })
}

/// `SharedTempStoreFactory::get('views')` of a user: reads and writes
/// `key_value_expire` rows in PHP's format.
#[derive(Clone)]
pub struct ViewsTempStore {
    conn: Arc<Connection>,
    time: Arc<dyn TimeInterface>,
    lock: Arc<rupal_keyvalue::DatabaseLockBackend>,
    owner: Value,
    expire: i64,
}

impl std::fmt::Debug for ViewsTempStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewsTempStore")
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

impl ViewsTempStore {
    /// The store of the user `uid` (PHP's owner is `(string) $uid`).
    #[must_use]
    pub fn new(
        conn: Arc<Connection>,
        time: Arc<dyn TimeInterface>,
        uid: u64,
        expire: Option<i64>,
    ) -> Self {
        Self {
            lock: Arc::new(rupal_keyvalue::DatabaseLockBackend::new(
                conn.clone(),
                time.clone(),
            )),
            conn,
            time,
            owner: Value::str(&uid.to_string()),
            expire: expire.unwrap_or(DEFAULT_EXPIRE),
        }
    }

    /// The store of a page request's user.
    #[must_use]
    pub fn for_request(services: &rupal_page::RequestServices, uid: u64) -> Self {
        Self::new(
            services.conn.clone(),
            services.time.clone(),
            uid,
            services.settings.tempstore_expire,
        )
    }

    /// `get($key)` with `getMetadata($key)`: `None` when there is no row or
    /// it expired.
    ///
    /// # Errors
    ///
    /// A database error or a row Rupal cannot read.
    pub async fn get(&self, id: &str) -> Result<Option<StoredView>, UiError> {
        let row = match self
            .conn
            .fetch_field(
                "SELECT [value] FROM {key_value_expire} WHERE [collection] = :c AND [name] = :n AND [expire] > :now",
                &rupal_database::args![":c" => COLLECTION, ":n" => id, ":now" => self.time.request_time()],
            )
            .await
        {
            Ok(row) => row,
            // DatabaseStorageExpirable::catchException(): PHP creates the
            // table on the first write; a read before it finds nothing.
            // The error decides first: another request may make the table
            // between the read and the check.
            Err(e) => {
                if !self
                    .conn
                    .missing_table("key_value_expire", &e)
                    .await
                    .map_err(db)?
                {
                    return Err(db(e));
                }
                None
            }
        };
        let Some(value) = row else {
            return Ok(None);
        };
        let bytes: Vec<u8> = match value {
            DbValue::Bytes(b) => b,
            DbValue::Str(s) => s.into_bytes(),
            DbValue::Null => return Ok(None),
            other => return Err(UiError::Format(format!("value {other:?}"))),
        };
        decode_item(&bytes).map(Some)
    }

    async fn acquire(&self, id: &str, what: &str) -> Result<(), UiError> {
        if self.lock.acquire(id, 30.0).await.map_err(db)? {
            return Ok(());
        }
        self.lock.wait(id, 30).await.map_err(db)?;
        if self.lock.acquire(id, 30.0).await.map_err(db)? {
            return Ok(());
        }
        Err(UiError::Lock(what.to_owned()))
    }

    /// `set($key, $view)` (`ViewUI::cacheSet()` writes the view after
    /// marking it changed).
    ///
    /// # Errors
    ///
    /// The lock could not be acquired, or a database error.
    pub async fn set(&self, id: &str, view: &ViewUi) -> Result<(), UiError> {
        self.acquire(
            id,
            &format!(
                "Couldn't acquire lock to update item '{id}' in '{COLLECTION}' temporary storage."
            ),
        )
        .await?;
        let now = self.time.request_time();
        let bytes = encode_item(&self.owner, view, now);
        let mut q = self.conn.upsert("key_value_expire");
        q.keys(&["collection", "name"]);
        q.fields(&["collection", "name", "value", "expire"]);
        q.values(vec![
            DbValue::from(COLLECTION),
            DbValue::from(id),
            DbValue::Bytes(bytes),
            DbValue::Int(now + self.expire),
        ]);
        let mut result = self.conn.execute_upsert(&q).await.map_err(db);
        // ensureTableExists(): the first write makes the table.
        if result.is_err()
            && !self
                .conn
                .table_exists("key_value_expire")
                .await
                .map_err(db)?
            && self
                .conn
                .create_table(
                    "key_value_expire",
                    &rupal_keyvalue::schema::key_value_expire(),
                )
                .await
                .is_ok()
        {
            result = self.conn.execute_upsert(&q).await.map_err(db);
        }
        self.lock.release(id).await.map_err(db)?;
        result.map(|_| ())
    }

    /// `delete($key)`.
    ///
    /// # Errors
    ///
    /// The lock could not be acquired, or a database error.
    pub async fn delete(&self, id: &str) -> Result<(), UiError> {
        self.acquire(
            id,
            &format!(
                "Couldn't acquire lock to delete item '{id}' from {COLLECTION} temporary storage."
            ),
        )
        .await?;
        let mut q = self.conn.delete("key_value_expire");
        q.condition("collection", COLLECTION, "=")
            .condition("name", id, "=");
        let result = self.conn.execute_delete(&q).await.map_err(db);
        self.lock.release(id).await.map_err(db)?;
        result.map(|_| ())
    }

    /// `ViewUIConverter::convert()`: the view from the store (with its
    /// status from config and the lock metadata), else the stored config.
    ///
    /// # Errors
    ///
    /// A database error or a row Rupal cannot read.
    pub async fn load(&self, config: PhpArray) -> Result<ViewUi, UiError> {
        match self.get(&rupal_form::php::str_of(&config, "id")).await? {
            Some(stored) => {
                let mut view = stored.view;
                // enable()/disable(): the status of the stored view wins.
                view.storage
                    .insert("status", Value::Bool(truthy(config.get("status"))));
                view.lock = Some(stored.lock);
                Ok(view)
            }
            None => Ok(ViewUi::new(config)),
        }
    }
}

// The PHP site importer asks this reader whether Rupal reads an imported
// `ViewUI` item (it keeps the collection in PHP format): `decode_item()`, not the generic key/value decoder,
// which refuses objects.
inventory::submit! {
    rupal_keyvalue::PhpFormatReader {
        table: "key_value_expire",
        collection: "tempstore.shared.views",
        reads: |bytes| decode_item(bytes).is_ok(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// PHP's row after a title change of `content` (scratch site, standard
    /// profile), with the `stringTranslation` object replaced by `N;`.
    fn php_row() -> Vec<u8> {
        let raw = include_bytes!("../tests/fixtures/tempstore.content.ser");
        let raw = raw.strip_suffix(b"\n").unwrap_or(raw);
        let needle = b"s:20:\"\0*\0stringTranslation\";O:";
        let start = raw
            .windows(needle.len())
            .rposition(|w| w == needle)
            .unwrap();
        // The object ends right before `}s:7:"updated"`.
        let tail = b"}s:7:\"updated\";";
        let end = raw.windows(tail.len()).rposition(|w| w == tail).unwrap();
        let mut out = raw[..start].to_vec();
        out.extend_from_slice(b"s:20:\"\0*\0stringTranslation\";N;");
        out.extend_from_slice(&raw[end..]);
        out
    }

    #[test]
    fn php_row_round_trips_byte_for_byte() {
        let raw = include_bytes!("../tests/fixtures/tempstore.content.ser");
        let stored = decode_item(raw.strip_suffix(b"\n").unwrap_or(raw)).unwrap();
        assert!(stored.view.changed);
        assert_eq!(stored.lock.owner, Value::str("1"));
        assert_eq!(stored.view.id(), "content");
        let bytes = encode_item(&stored.lock.owner, &stored.view, stored.lock.updated);
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            String::from_utf8_lossy(&php_row())
        );
    }

    #[test]
    fn a_new_view_ui_serializes_like_php() {
        // The same row built from the config (what Rupal writes after its
        // first change): the runtime props are the class defaults.
        let raw = include_bytes!("../tests/fixtures/tempstore.content.ser");
        let stored = decode_item(raw.strip_suffix(b"\n").unwrap_or(raw)).unwrap();
        let mut fresh = ViewUi::new(stored.view.config_values());
        fresh.changed = true;
        fresh.changed_display = stored.view.changed_display.clone();
        let bytes = encode_item(&stored.lock.owner, &fresh, stored.lock.updated);
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            String::from_utf8_lossy(&php_row())
        );
    }

    #[test]
    fn lock_serializes_with_private_props() {
        let mut v = ViewUi::new(PhpArray::new());
        v.lock = Some(UiLock {
            owner: Value::str("1"),
            updated: 5,
        });
        let s = String::from_utf8_lossy(&serialize(&v.to_php())).into_owned();
        assert!(s.contains(
            "s:28:\"\0Drupal\\views_ui\\ViewUI\0lock\";O:26:\"Drupal\\Core\\TempStore\\Lock\":2:{s:35:\"\0Drupal\\Core\\TempStore\\Lock\0ownerId\";s:1:\"1\";s:35:\"\0Drupal\\Core\\TempStore\\Lock\0updated\";i:5;}"
        ));
        assert!(v.is_locked(2));
        assert!(!v.is_locked(1));
    }
}
