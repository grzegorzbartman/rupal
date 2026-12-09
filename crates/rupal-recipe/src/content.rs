//! Default content (`Drupal\Core\DefaultContent`): the `Finder` (the files of
//! a `content/` folder in dependency order) and `Importer::importContent()`
//! with `Existing::Skip`, as recipes run it.
//!
//! Ported: entity creation from `_meta` (uuid, bundle, default langcode),
//! field values item by item over the defaults, `entity: <uuid>` references
//! resolved through `_meta.depends` only, link `target_uuid`, serialized
//! (array) properties, the owner of the administrator account (uid 1),
//! validation (`InvalidEntityException`), the syncing save and the `path`
//! alias; translations into installed languages (`addTranslation()` with the
//! translation's values and its own `path` alias)
//! and the copy of a `file` entity's file from the content folder
//! (`copyFileAssociatedWithEntity()`, `public://` only); a [`Finder`] made
//! from embedded files ([`Finder::from_memory`], the demo profile). Not ported
//! (an error names them): plain text user passwords, inline entities
//! (`entity:` with an array), files of other stream wrappers.

use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use rupal_database::{Args, Connection, Value as DbValue};
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::{RecipeError, Result};

/// One decoded content file.
#[derive(Debug, Clone)]
pub struct ContentFile {
    /// The file path.
    pub path: PathBuf,
    /// The decoded data (`_meta`, `default`, `translations`).
    pub data: PhpArray,
}

impl ContentFile {
    fn meta(&self) -> PhpArray {
        match self.data.get("_meta") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    fn meta_str(&self, key: &str) -> String {
        self.meta()
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    }
}

/// `Finder`: the content files keyed by UUID, in import order.
#[derive(Debug, Clone, Default)]
pub struct Finder {
    /// UUID → file.
    pub data: IndexMap<String, ContentFile>,
    /// The other files of an embedded content folder (path → bytes): the
    /// files of `file` entities. Empty for a folder on disk (read there).
    pub assets: IndexMap<PathBuf, Vec<u8>>,
}

fn files_below(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            files_below(&p, out);
        } else if p.extension().is_some_and(|x| x == "yml" || x == "json") {
            out.push(p);
        }
    }
}

impl Finder {
    /// `new Finder($path)`.
    ///
    /// # Errors
    ///
    /// A file without `_meta.uuid` (PHP's `ImportException` message), a file
    /// that does not parse.
    pub fn new(path: &Path) -> Result<Self> {
        let mut paths = Vec::new();
        files_below(path, &mut paths);
        paths.sort();
        let mut documents = Vec::new();
        for p in paths {
            let raw = std::fs::read(&p)
                .map_err(|e| RecipeError::Data(format!("{}: {e}", p.display())))?;
            documents.push((p, raw));
        }
        Self::from_documents(documents, IndexMap::new())
    }

    /// A finder of embedded files (path below the content folder => bytes):
    /// the `.yml`/`.json` documents are the content, the other files are
    /// [`Self::assets`] (the files of `file` entities, beside their
    /// document). `root` names the folder in messages.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn from_memory(root: &Path, files: &[(&str, &[u8])]) -> Result<Self> {
        let mut sorted: Vec<&(&str, &[u8])> = files.iter().collect();
        sorted.sort_by_key(|(p, _)| *p);
        let mut documents = Vec::new();
        let mut assets = IndexMap::new();
        for (p, bytes) in sorted {
            let path = root.join(p);
            if path.extension().is_some_and(|x| x == "yml" || x == "json") {
                documents.push((path, bytes.to_vec()));
            } else {
                assets.insert(path, bytes.to_vec());
            }
        }
        Self::from_documents(documents, assets)
    }

    fn from_documents(
        documents: Vec<(PathBuf, Vec<u8>)>,
        assets: IndexMap<PathBuf, Vec<u8>>,
    ) -> Result<Self> {
        let mut files: IndexMap<String, ContentFile> = IndexMap::new();
        let mut graph: IndexMap<String, IndexMap<String, bool>> = IndexMap::new();
        for (p, raw) in documents {
            let decoded = if p.extension().is_some_and(|x| x == "json") {
                serde_json::from_slice::<serde_json::Value>(&raw)
                    .map(|j| json_to_php(&j))
                    .map_err(|e| RecipeError::Data(format!("{}: {e}", p.display())))?
            } else {
                rupal_yaml::decode(&raw)
                    .map_err(|e| RecipeError::Data(format!("{}: {e}", p.display())))?
            };
            let data = match decoded {
                Value::Array(a) => a,
                _ => PhpArray::new(),
            };
            let file = ContentFile {
                path: p.clone(),
                data,
            };
            let uuid = file.meta_str("uuid");
            if uuid.is_empty() {
                return Err(RecipeError::Content(format!(
                    "{} does not have a UUID.",
                    p.display()
                )));
            }
            graph.entry(uuid.clone()).or_default();
            if let Some(Value::Array(depends)) = file.meta().get("depends") {
                for (dep, _) in depends.iter() {
                    let dep = rupal_installer::config::key_text(dep);
                    graph.entry(dep).or_default().insert(uuid.clone(), true);
                }
            }
            files.insert(uuid, file);
        }
        // ksort($graph), Graph::searchAndSort(), uasort() by weight.
        graph.sort_keys();
        let sorted = rupal_component::graph::search_and_sort(graph);
        let mut order: Vec<(String, i64)> =
            sorted.iter().map(|(k, v)| (k.clone(), v.weight)).collect();
        order.sort_by_key(|(_, w)| *w);
        let mut data = IndexMap::new();
        for (uuid, _) in order {
            if let Some(f) = files.shift_remove(&uuid) {
                data.insert(uuid, f);
            }
        }
        Ok(Self { data, assets })
    }

    /// The bytes of the file `path` (an embedded asset, else from disk).
    fn asset(&self, path: &Path) -> Option<Vec<u8>> {
        if let Some(b) = self.assets.get(path) {
            return Some(b.clone());
        }
        if self.assets.is_empty() {
            return std::fs::read(path).ok();
        }
        None
    }
}

/// A JSON value as a PHP value (`Json::decode()`, associative arrays).
fn json_to_php(j: &serde_json::Value) -> Value {
    match j {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        serde_json::Value::String(s) => Value::str(s),
        serde_json::Value::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(json_to_php(v));
            }
            Value::Array(out)
        }
        serde_json::Value::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(ArrayKey::php(k.as_bytes()), json_to_php(v));
            }
            Value::Array(out)
        }
    }
}

fn db_to_php(v: &DbValue) -> Value {
    match v {
        DbValue::Null => Value::Null,
        DbValue::Int(i) => Value::Int(*i),
        DbValue::Float(f) => Value::Float(*f),
        DbValue::Str(s) => Value::str(s),
        DbValue::Bytes(b) => Value::String(b.clone()),
    }
}

/// `EntityRepository::loadEntityByUuid()`: the entity ID.
async fn id_by_uuid(
    conn: &Connection,
    t: &EntityTypeDefinition,
    uuid: &str,
) -> Result<Option<i64>> {
    let (Some(id_key), Some(uuid_key)) = (t.key("id"), t.key("uuid")) else {
        return Ok(None);
    };
    let mut args = Args::new();
    args.add(":u", uuid);
    let v = conn
        .fetch_field(
            &format!(
                "SELECT {id_key} FROM {{{}}} WHERE {uuid_key} = :u",
                t.base_table
            ),
            &args,
        )
        .await?;
    Ok(match v {
        Some(DbValue::Int(i)) => Some(i),
        Some(DbValue::Str(s)) => s.parse().ok(),
        _ => None,
    })
}

/// The internal path of an entity (`toUrl()->getInternalPath()`) for its
/// path alias.
fn internal_path(entity_type: &str, id: i64) -> Option<String> {
    Some(match entity_type {
        "node" => format!("/node/{id}"),
        "taxonomy_term" => format!("/taxonomy/term/{id}"),
        "user" => format!("/user/{id}"),
        "media" => format!("/media/{id}"),
        "block_content" => format!("/admin/content/block/{id}"),
        _ => return None,
    })
}

/// The importer of one recipe run.
#[derive(Debug)]
pub struct Importer<'c> {
    conn: &'c Connection,
    default_langcode: String,
    public_files: Option<PathBuf>,
}

impl<'c> Importer<'c> {
    /// An importer on `conn`.
    #[must_use]
    pub fn new(conn: &'c Connection, default_langcode: &str) -> Self {
        Self {
            conn,
            default_langcode: default_langcode.to_owned(),
            public_files: None,
        }
    }

    /// The local folder of `public://`, where the files of `file` entities
    /// are copied (`file_public_path`).
    #[must_use]
    pub fn with_public_files(mut self, dir: Option<PathBuf>) -> Self {
        self.public_files = dir;
        self
    }

    /// `importContent($content, Existing::Skip)` as the administrator
    /// (uid 1).
    ///
    /// # Errors
    ///
    /// PHP's `ImportException` and `InvalidEntityException` messages, a
    /// database error, a part that is not ported.
    pub async fn import(&self, content: &Finder) -> Result<()> {
        let time = rupal_kernel::SystemTime;
        let ctx = SaveContext {
            time: &time,
            current_user: 1,
            default_langcode: &self.default_langcode,
        };
        for (uuid, file) in &content.data {
            let entity_type_id = file.meta_str("entity_type");
            let Some(t) = rupal_entity::entity_type::entity_type(&entity_type_id) else {
                return Err(RecipeError::Content(format!(
                    "The \"{entity_type_id}\" entity type does not exist."
                )));
            };
            if id_by_uuid(self.conn, t, uuid).await?.is_some() {
                continue;
            }
            let storage = SqlContentEntityStorage::new(self.conn, t).await?;
            let (mut entity, aliases) = self.to_entity(&storage, file, &ctx).await?;
            if entity_type_id == "file" {
                self.copy_file(content, file, &storage, &mut entity)?;
            }
            if entity_type_id == "media" {
                self.media_thumbnail(&storage, &mut entity).await?;
            }
            entity.set_syncing(true);
            let env = rupal_entity::validation::EntityValidationEnvironment::prepare(
                &storage,
                &entity,
                1,
                &self.default_langcode,
            )
            .await?;
            match rupal_entity::validation::validate_entity(&storage, &entity, &env).await? {
                Ok(report) if !report.violations.is_empty() => {
                    let messages: Vec<String> = report
                        .violations
                        .iter()
                        .map(|v| format!("{}={}", v.property_path, strip_tags(&v.message)))
                        .collect();
                    return Err(RecipeError::Content(format!(
                        "{}: {}",
                        file.path.display(),
                        messages.join("||")
                    )));
                }
                Ok(_) => {}
                Err(e) => {
                    return Err(RecipeError::Content(format!(
                        "{}: {}",
                        file.path.display(),
                        e.0
                    )));
                }
            }
            let id = storage.save(&mut entity, &ctx).await?;
            if let Some(source) = internal_path(&entity_type_id, id) {
                for (alias, langcode) in aliases {
                    self.save_alias(&source, &alias, &langcode, &ctx).await?;
                }
            }
        }
        Ok(())
    }

    /// `copyFileAssociatedWithEntity()`: the file named like the entity's
    /// URI beside its document goes to the URI (a `_0`, `_1`, ... name when
    /// another file is there; the same bytes are not copied again). A
    /// missing source is skipped, as PHP only logs a warning.
    fn copy_file(
        &self,
        content: &Finder,
        file: &ContentFile,
        storage: &SqlContentEntityStorage<'_>,
        entity: &mut ContentEntity,
    ) -> Result<()> {
        let uri = match entity.get_value("uri", "value") {
            Some(DbValue::Str(s)) => s.clone(),
            Some(DbValue::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => return Ok(()),
        };
        let Some(name) = uri.rsplit('/').next().filter(|n| !n.is_empty()) else {
            return Ok(());
        };
        let Some(source) = file.path.parent().map(|d| d.join(name)) else {
            return Ok(());
        };
        let Some(bytes) = content.asset(&source) else {
            return Ok(());
        };
        let Some(target) = uri.strip_prefix("public://") else {
            return Err(RecipeError::NotPorted(format!(
                "Default content files outside public:// ({uri})"
            )));
        };
        let Some(root) = &self.public_files else {
            return Err(RecipeError::NotPorted(
                "Default content files without a public files folder".into(),
            ));
        };
        if target.split('/').any(|p| p == ".." || p.is_empty()) {
            return Err(RecipeError::Content(format!("Invalid file URI {uri}")));
        }
        let mut dest_rel = target.to_owned();
        let dest = root.join(&dest_rel);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| RecipeError::Data(format!("{}: {e}", dir.display())))?;
        }
        if dest.exists() {
            if std::fs::read(&dest).is_ok_and(|b| b == bytes) {
                return Ok(());
            }
            // FileSystem::createFilename(): name_0.ext, name_1.ext, ...
            let (dir, base) = match dest_rel.rsplit_once('/') {
                Some((d, b)) => (format!("{d}/"), b.to_owned()),
                None => (String::new(), dest_rel.clone()),
            };
            let (stem, ext) = match base.rfind('.') {
                Some(pos) => base.split_at(pos),
                None => (base.as_str(), ""),
            };
            let mut counter = 0u64;
            loop {
                let candidate = format!("{dir}{stem}_{counter}{ext}");
                if !root.join(&candidate).exists() {
                    dest_rel = candidate;
                    break;
                }
                counter += 1;
            }
            storage.set_php(entity, "uri", &Value::str(&format!("public://{dest_rel}")));
        }
        let dest = root.join(&dest_rel);
        std::fs::write(&dest, &bytes)
            .map_err(|e| RecipeError::Data(format!("{}: {e}", dest.display())))?;
        Ok(())
    }

    /// `PathItem::postSave()` of a new entity.
    async fn save_alias(
        &self,
        source: &str,
        alias: &str,
        langcode: &str,
        ctx: &SaveContext<'_>,
    ) -> Result<()> {
        let alias = alias.trim().trim_end_matches('/');
        if alias.is_empty() {
            return Ok(());
        }
        let Some(t) = rupal_entity::entity_type::entity_type("path_alias") else {
            return Ok(());
        };
        let storage = SqlContentEntityStorage::new(self.conn, t).await?;
        let mut e = storage
            .create(
                &[
                    ("path".into(), Value::str(source)),
                    ("alias".into(), Value::str(alias)),
                    ("langcode".into(), Value::str(langcode)),
                ],
                ctx,
            )
            .await?;
        storage.save(&mut e, ctx).await?;
        Ok(())
    }

    /// `toEntity()`: the entity and the `path` alias to save after it.
    async fn to_entity(
        &self,
        storage: &SqlContentEntityStorage<'_>,
        file: &ContentFile,
        ctx: &SaveContext<'_>,
    ) -> Result<(ContentEntity, Vec<(String, String)>)> {
        let t = storage.entity_type();
        let meta = file.meta();
        let mut depends: IndexMap<String, String> = IndexMap::new();
        if let Some(Value::Array(d)) = meta.get("depends") {
            for (k, v) in d.iter() {
                depends.insert(
                    rupal_installer::config::key_text(k),
                    v.as_str().unwrap_or_default().to_owned(),
                );
            }
        }
        let mut values: Vec<(String, Value)> =
            vec![("uuid".into(), Value::str(&file.meta_str("uuid")))];
        let bundle = file.meta_str("bundle");
        if !bundle.is_empty()
            && let Some(k) = t.key("bundle")
        {
            values.push((k.into(), Value::str(&bundle)));
        }
        let mut langcode = file.meta_str("default_langcode");
        let translations = match file.data.get("translations") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        if !langcode.is_empty() {
            if !self.language_exists(&langcode).await? {
                if !translations.is_empty() {
                    return Err(RecipeError::NotPorted(
                        "Default content whose default language is not installed".into(),
                    ));
                }
                langcode.clone_from(&self.default_langcode);
            }
            if let Some(k) = t.key("langcode") {
                values.push((k.into(), Value::str(&langcode)));
            }
        }
        let mut entity = storage.create(&values, ctx).await?;
        let mut aliases = Vec::new();
        let default = match file.data.get("default") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        if let Some(a) = self
            .set_field_values(storage, &mut entity, &default, &depends, &langcode)
            .await?
        {
            aliases.push(a);
        }
        // `$entity->addTranslation($langcode, $entity->toArray())` for each
        // installed language, then its own values.
        for (lc, values) in translations.iter() {
            let lc = rupal_installer::config::key_text(lc);
            let Value::Array(values) = values else {
                continue;
            };
            if !self.language_exists(&lc).await? || !entity.add_translation(&lc) {
                continue;
            }
            if let Some(a) = self
                .set_field_values(storage, &mut entity, values, &depends, &lc)
                .await?
            {
                aliases.push(a);
            }
            entity.switch_to_default();
        }
        // An owner entity without an owner gets the account's (uid 1).
        if let Some(owner) = t.key("owner")
            && entity.get(owner).is_empty()
        {
            storage.set_php(&mut entity, owner, &Value::Int(1));
        }
        Ok((entity, aliases))
    }

    /// `setFieldValues()` for each field of `fields` on the active
    /// translation; the `path` alias to save after the entity.
    async fn set_field_values(
        &self,
        storage: &SqlContentEntityStorage<'_>,
        entity: &mut ContentEntity,
        fields: &PhpArray,
        depends: &IndexMap<String, String>,
        langcode: &str,
    ) -> Result<Option<(String, String)>> {
        let t = storage.entity_type();
        let mut alias = None;
        for (field, items) in fields.iter() {
            let field = rupal_installer::config::key_text(field);
            let Value::Array(items) = items else { continue };
            if field == "moderation_state" {
                // content_moderation's computed field.
                let state = items
                    .iter()
                    .next()
                    .and_then(|(_, i)| i.as_array())
                    .and_then(|i| i.get("value"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                entity.set_moderation_state(state);
                continue;
            }
            if field == "path" {
                if let Some(Value::Array(item)) = items.iter().next().map(|(_, v)| v) {
                    let a = item
                        .get("alias")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let lc = item
                        .get("langcode")
                        .and_then(Value::as_str)
                        .map_or_else(|| langcode.to_owned(), str::to_owned);
                    alias = Some((a, lc));
                }
                continue;
            }
            if field == "pass" && t.id == "user" {
                let pre_hashed = items.iter().all(|(_, i)| {
                    i.as_array()
                        .and_then(|i| i.get("pre_hashed"))
                        .is_some_and(|v| !crate::recipe::php_empty(Some(v)))
                });
                if !pre_hashed {
                    return Err(RecipeError::NotPorted(
                        "Default content users with a plain text password".into(),
                    ));
                }
            }
            let mut current: Vec<PhpArray> = entity
                .get(&field)
                .iter()
                .map(|item| {
                    item.iter()
                        .map(|(p, v)| (ArrayKey::php(p.as_bytes()), db_to_php(v)))
                        .collect()
                })
                .collect();
            for (delta, (_, item_value)) in items.iter().enumerate() {
                let Value::Array(item_value) = item_value else {
                    continue;
                };
                if current.len() <= delta {
                    current.push(PhpArray::new());
                }
                let mut iv = item_value.clone();
                if let Some(Value::String(target)) = iv.get("target_uuid").cloned() {
                    let target = String::from_utf8_lossy(&target).into_owned();
                    if let Some((et, id)) = self.dependency(depends, &target).await? {
                        iv.insert("uri", Value::str(&format!("entity:{et}/{id}")));
                    }
                    iv.remove("target_uuid");
                }
                for (p, v) in iv.iter() {
                    let p = rupal_installer::config::key_text(p);
                    if field == "pass" && p == "pre_hashed" {
                        continue;
                    }
                    if p == "entity" {
                        let target = match v {
                            Value::String(s) => String::from_utf8_lossy(s).into_owned(),
                            Value::Array(_) => {
                                return Err(RecipeError::NotPorted(
                                    "Inline default content entities".into(),
                                ));
                            }
                            _ => String::new(),
                        };
                        let id = self.dependency(depends, &target).await?.map(|(_, id)| id);
                        current[delta].insert("target_id", id.map_or(Value::Null, Value::Int));
                        continue;
                    }
                    let v = match v {
                        Value::Array(_) => Value::String(rupal_php_compat::serialize(v)),
                        other => other.clone(),
                    };
                    current[delta].insert(ArrayKey::php(p.as_bytes()), v);
                }
            }
            // Empty items (a reference to nothing) are filtered on save.
            let mut list = PhpArray::new();
            for item in current {
                if item.iter().all(|(_, v)| matches!(v, Value::Null)) {
                    continue;
                }
                list.push(Value::Array(item));
            }
            storage.set_php(entity, &field, &Value::Array(list));
        }
        Ok(alias)
    }

    /// `loadEntityDependency()`: only UUIDs listed in `_meta.depends`.
    async fn dependency(
        &self,
        depends: &IndexMap<String, String>,
        uuid: &str,
    ) -> Result<Option<(String, i64)>> {
        let Some(et) = depends.get(uuid) else {
            return Ok(None);
        };
        let Some(t) = rupal_entity::entity_type::entity_type(et) else {
            return Ok(None);
        };
        Ok(id_by_uuid(self.conn, t, uuid)
            .await?
            .map(|id| (et.clone(), id)))
    }

    /// `Media::preSave()` → `updateThumbnail()` of a new media item whose
    /// type has the `image` source and no thumbnail, in each translation:
    /// the thumbnail is the source image itself (`loadThumbnail()` finds its
    /// file), its `alt` the source item's (`thumbnail_alt_metadata_attribute`
    /// of the Image source), its `title` the label, its size the image's.
    /// Other sources keep an empty thumbnail (not ported here).
    async fn media_thumbnail(
        &self,
        storage: &SqlContentEntityStorage<'_>,
        entity: &mut ContentEntity,
    ) -> Result<()> {
        let bundle = entity
            .get("bundle")
            .first()
            .and_then(|i| i.first())
            .and_then(|(_, v)| db_to_php(v).as_str().map(str::to_owned))
            .unwrap_or_default();
        let config = rupal_config::DatabaseStorage::without_caches(self.conn)
            .read("", &format!("media.type.{bundle}"))
            .await?;
        let Some(Value::Array(config)) = config else {
            return Ok(());
        };
        if config.get("source").and_then(Value::as_str) != Some("image") {
            return Ok(());
        }
        let Some(source_field) = config
            .get("source_configuration")
            .and_then(|c| c.get("source_field"))
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return Ok(());
        };
        for lc in entity.translation_langcodes() {
            entity.switch_translation(&lc);
            if !entity.get("thumbnail").is_empty() {
                continue;
            }
            let Some(source) = entity.get(&source_field).first().cloned() else {
                continue;
            };
            let prop = |name: &str| {
                source
                    .iter()
                    .find(|(p, _)| p == name)
                    .map_or(Value::Null, |(_, v)| db_to_php(v))
            };
            let label = entity
                .get("name")
                .first()
                .and_then(|i| i.iter().find(|(p, _)| p == "value"))
                .map_or(Value::Null, |(_, v)| db_to_php(v));
            let mut item = PhpArray::new();
            item.insert("target_id", prop("target_id"));
            item.insert("alt", prop("alt"));
            item.insert("title", label);
            item.insert("width", prop("width"));
            item.insert("height", prop("height"));
            let mut list = PhpArray::new();
            list.push(Value::Array(item));
            storage.set_php(entity, "thumbnail", &Value::Array(list));
        }
        entity.switch_to_default();
        Ok(())
    }

    async fn language_exists(&self, langcode: &str) -> Result<bool> {
        if langcode == self.default_langcode || langcode == "und" || langcode == "zxx" {
            return Ok(true);
        }
        let storage = rupal_config::DatabaseStorage::without_caches(self.conn);
        Ok(storage
            .read("", &format!("language.entity.{langcode}"))
            .await?
            .is_some())
    }
}

/// The text of a violation message.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}
