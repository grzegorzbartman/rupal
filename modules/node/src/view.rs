//! Loading a node for its page and `NodeViewBuilder` (`EntityViewBuilder::
//! view()` → `build()` → `buildComponents()`, done at once instead of in a
//! `#pre_render` callback: the output is the same, the render cache is not
//! used in the page pipeline).

use std::collections::HashMap;

use rupal_database::{Connection, Value as DbValue};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_field::entity_view::{
    ExtraField, FieldDisplayDefault, FieldViewInfo, RenderDisplay, collect_render_display,
    field_view,
};
use rupal_field::formatter::{
    FormatterContext, FormatterEnvironment, ReferencedEntity, ReferencedFile,
};
use rupal_page::{PageConfig, PageContext, PageError};
use rupal_php_compat::{ClassName, PhpArray, PhpObject, Value};

/// The PHP class of node objects in render arrays.
pub const NODE_CLASS: &str = "Drupal\\node\\Entity\\Node";
/// The PHP class of user objects in render arrays.
pub const USER_CLASS: &str = "Drupal\\user\\Entity\\User";
/// The node object's langcode (`$node->language()->getId()`) for
/// preprocess callbacks; Twig cannot call a method of this name.
pub const LANGCODE_METHOD: &str = "rupal:langcode";

/// The property of the routed node object with its translations
/// (`langcode => status`), set by the node page controller.
pub const TRANSLATIONS_PROP: &str = "rupal:translations";
/// `NodeViewBuilder::renderLinks()`.
pub const RENDER_LINKS: &str = "Drupal\\node\\NodeViewBuilder::renderLinks";

fn db_err(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

fn db_text(v: &DbValue) -> Option<String> {
    v.to_php_string()
}

/// A loaded user as far as node pages need it.
#[derive(Debug, Clone)]
pub struct UserInfo {
    /// `id()`.
    pub uid: i64,
    /// `getAccountName()`.
    pub name: String,
    /// `isActive()`.
    pub active: bool,
}

/// A loaded taxonomy term as far as label formatters need it.
#[derive(Debug, Clone)]
pub struct TermInfo {
    /// `label()`.
    pub name: String,
    /// `isPublished()`.
    pub published: bool,
    /// The langcode of the loaded translation.
    pub langcode: String,
}

/// Everything the node page needs, loaded before rendering.
/// A referenced media item (`entity_reference` fields that target `media`).
#[derive(Debug, Clone)]
pub struct MediaInfo {
    /// `label()`.
    pub name: String,
    /// `isPublished()`.
    pub published: bool,
    /// `getOwnerId()`.
    pub uid: i64,
    /// `bundle()`.
    pub bundle: String,
    /// The langcode of the loaded translation.
    pub langcode: String,
}

#[derive(Debug)]
pub struct NodePage {
    /// The node.
    pub node: ContentEntity,
    /// The field definitions of the node's bundle.
    pub fields: Vec<FieldDefinition>,
    /// Users by ID (the author).
    pub users: HashMap<String, UserInfo>,
    /// Taxonomy terms by ID (referenced terms).
    pub terms: HashMap<String, TermInfo>,
    /// Files by ID (image and file items).
    pub files: HashMap<String, ReferencedFile>,
    /// Referenced media items by ID.
    pub media: HashMap<String, MediaInfo>,
    /// Referenced nodes by ID (`name`: the title; `bundle`: the type).
    pub nodes: HashMap<String, MediaInfo>,
    /// The files that the formatted text fields reference by
    /// `data-entity-uuid` (`editor_file_reference`): uuid => (fid, URI), or
    /// `None` when no file has the UUID.
    pub editor_files: HashMap<String, Option<(i64, String)>>,
}

/// The field definitions of a node bundle from the page config.
///
/// # Errors
///
/// Config errors.
pub fn bundle_fields(config: &PageConfig, bundle: &str) -> Result<Vec<FieldDefinition>, PageError> {
    let set = FieldConfigSet::from_config(
        config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(db_err)?;
    field_definitions("node", bundle, &set).map_err(db_err)
}

/// Loads node `nid` with the entities its fields reference. `None` when it
/// does not exist.
///
/// # Errors
///
/// Database and config errors.
pub async fn load(
    conn: &Connection,
    config: &PageConfig,
    nid: i64,
) -> Result<Option<NodePage>, PageError> {
    load_entity(conn, config, "node", nid).await
}

/// Loads a content entity of `entity_type` with the entities its fields
/// reference (users, terms, files, media), for a view builder that renders
/// it with [`field_element`] (the node, the media view builder). `None` when it does not exist.
///
/// # Errors
///
/// Database and config errors.
pub async fn load_entity(
    conn: &Connection,
    config: &PageConfig,
    entity_type: &str,
    id: i64,
) -> Result<Option<NodePage>, PageError> {
    load_entity_in(conn, config, entity_type, id, None).await
}

/// [`load`] in a language: `EntityRepository::getTranslationFromContext()`
/// with the content language of the request (the translation in
/// `langcode` when it exists, else the default translation).
///
/// # Errors
///
/// Database and config errors.
pub async fn load_in(
    conn: &Connection,
    config: &PageConfig,
    nid: i64,
    langcode: &str,
) -> Result<Option<NodePage>, PageError> {
    load_entity_in(conn, config, "node", nid, Some(langcode)).await
}

/// [`load_entity`] in a language ([`load_in`]). The referenced terms and
/// media are labelled in the entity's language
/// (`EntityReferenceFormatterBase::getEntitiesToView()`).
///
/// # Errors
///
/// Database and config errors.
pub async fn load_entity_in(
    conn: &Connection,
    config: &PageConfig,
    entity_type: &str,
    id: i64,
    langcode: Option<&str>,
) -> Result<Option<NodePage>, PageError> {
    load_revision_in(conn, config, entity_type, id, langcode, Load::Default).await
}

/// [`load_in`] of one revision (`loadRevision($vid)`: the revision pages,
/// `NodeController::revisionShow()`).
///
/// # Errors
///
/// Database and config errors.
pub async fn load_revision(
    conn: &Connection,
    config: &PageConfig,
    entity_type: &str,
    revision_id: i64,
    langcode: &str,
) -> Result<Option<NodePage>, PageError> {
    load_revision_in(
        conn,
        config,
        entity_type,
        0,
        Some(langcode),
        Load::Revision(revision_id),
    )
    .await
}

/// Which revision [`load_revision_in`] loads.
#[derive(Debug, Clone, Copy)]
enum Load {
    Default,
    Latest,
    Revision(i64),
}

/// [`load_in`] of the latest translation-affecting revision
/// (`load_latest_revision`: content_moderation's latest version page).
///
/// # Errors
///
/// Database and config errors.
pub async fn load_latest_in(
    conn: &Connection,
    config: &PageConfig,
    nid: i64,
    langcode: &str,
) -> Result<Option<NodePage>, PageError> {
    load_revision_in(conn, config, "node", nid, Some(langcode), Load::Latest).await
}

async fn load_revision_in(
    conn: &Connection,
    config: &PageConfig,
    entity_type: &str,
    id: i64,
    langcode: Option<&str>,
    which: Load,
) -> Result<Option<NodePage>, PageError> {
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| PageError::Setup(format!("no {entity_type} entity type")))?;
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(db_err)?;
    let loaded = match which {
        Load::Latest => storage.load_active_entity(id, langcode).await,
        Load::Default => storage.load_entity(id).await,
        Load::Revision(vid) => storage.load_revision_entity(vid).await,
    };
    let Some(mut node) = loaded.map_err(db_err)? else {
        return Ok(None);
    };
    if let Some(lc) = langcode {
        node.switch_translation(lc);
    }
    let set = field_config_set(config)?;
    let mut pages = with_references(conn, entity_type, &set, vec![node]).await?;
    Ok(pages.pop())
}

/// [`load_entity_in`] of several entities (`EntityRow::preRender()` of a
/// view's rows: `loadMultiple()` of the result entities, then the entities
/// their fields reference): one page per entry of `ids` (ID, translation;
/// `None` where the entity does not exist), in the order of `ids`. The
/// entities load with one statement per table
/// (`SqlContentEntityStorage::load_entities`), the referenced users,
/// terms, files and media with one statement per kind
/// (`EntityReferenceFormatterBase::prepareView()` loads its targets with
/// `loadMultiple()`). Each page equals [`load_entity_in`]'s.
///
/// # Errors
///
/// Database and config errors.
pub async fn load_entities_in(
    conn: &Connection,
    config: &PageConfig,
    entity_type: &str,
    ids: &[(i64, Option<&str>)],
) -> Result<Vec<Option<NodePage>>, PageError> {
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| PageError::Setup(format!("no {entity_type} entity type")))?;
    let unique: Vec<i64> = ids.iter().map(|(id, _)| *id).collect();
    // The field definitions and the rows' entities with one persistent
    // entity cache read.
    rupal_entity::persistent_cache::prefetch(conn, entity_type, &unique).await;
    let storage = SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(db_err)?;
    let loaded = storage.load_entities(&unique).await.map_err(db_err)?;
    let mut slots = Vec::with_capacity(ids.len());
    let mut nodes = Vec::new();
    for (id, langcode) in ids {
        let Some(entity) = loaded.iter().find(|e| e.id() == Some(*id)) else {
            slots.push(false);
            continue;
        };
        let mut node = entity.clone();
        if let Some(lc) = langcode {
            node.switch_translation(lc);
        }
        nodes.push(node);
        slots.push(true);
    }
    let set = field_config_set(config)?;
    let mut pages = with_references(conn, entity_type, &set, nodes)
        .await?
        .into_iter();
    Ok(slots
        .into_iter()
        .map(|found| if found { pages.next() } else { None })
        .collect())
}

/// The field configs of the page config.
fn field_config_set(config: &PageConfig) -> Result<FieldConfigSet, PageError> {
    FieldConfigSet::from_config(
        config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(db_err)
}

/// The entities that the fields of one loaded entity reference.
#[derive(Default)]
struct References {
    uids: Vec<String>,
    tids: Vec<String>,
    fids: Vec<String>,
    mids: Vec<String>,
    nids: Vec<String>,
    /// `data-entity-uuid`s of formatted text and the default images of
    /// empty image fields.
    uuids: Vec<String>,
    /// The `default_image` UUIDs of the empty image fields
    /// (`ImageFormatterBase::getEntitiesToView()`).
    default_uuids: Vec<String>,
}

/// The pages of loaded entities with the entities their fields reference
/// (one statement per kind of referenced entity for all of them).
async fn with_references(
    conn: &Connection,
    entity_type: &str,
    set: &FieldConfigSet,
    nodes: Vec<ContentEntity>,
) -> Result<Vec<NodePage>, PageError> {
    let mut bundles: HashMap<String, Vec<FieldDefinition>> = HashMap::new();
    let mut prepared = Vec::with_capacity(nodes.len());
    for node in nodes {
        let bundle = node.bundle();
        if !bundles.contains_key(&bundle) {
            let fields = field_definitions(entity_type, &bundle, set).map_err(db_err)?;
            bundles.insert(bundle.clone(), fields);
        }
        let fields = bundles.get(&bundle).cloned().unwrap_or_default();
        let refs = references(&node, &fields);
        prepared.push((node, fields, refs));
    }
    let users = fetch_users(conn, &union(prepared.iter().map(|(_, _, r)| &r.uids))).await?;
    let editor_files =
        fetch_editor_files(conn, &union(prepared.iter().map(|(_, _, r)| &r.uuids))).await?;
    // The files of the default images (loaded by UUID).
    for (_, _, refs) in &mut prepared {
        for uuid in &refs.default_uuids {
            if let Some(Some((fid, _))) = editor_files.get(uuid) {
                refs.fids.push(fid.to_string());
            }
        }
    }
    let files = fetch_files(conn, &union(prepared.iter().map(|(_, _, r)| &r.fids))).await?;
    let mut terms: HashMap<String, HashMap<String, TermInfo>> = HashMap::new();
    let mut media: HashMap<String, HashMap<String, MediaInfo>> = HashMap::new();
    let mut ref_nodes: HashMap<String, HashMap<String, MediaInfo>> = HashMap::new();
    let mut langcodes: Vec<String> = Vec::new();
    for (node, _, _) in &prepared {
        let lc = node.langcode();
        if !langcodes.contains(&lc) {
            langcodes.push(lc);
        }
    }
    // The language of the referenced entities' labels: each entity's.
    for lc in &langcodes {
        let of_lc = || {
            prepared
                .iter()
                .filter(|(node, _, _)| node.langcode() == *lc)
                .map(|(_, _, r)| r)
        };
        let tids = union(of_lc().map(|r| &r.tids));
        let mids = union(of_lc().map(|r| &r.mids));
        terms.insert(lc.clone(), fetch_terms(conn, &tids, lc).await?);
        media.insert(lc.clone(), fetch_media(conn, &mids, lc).await?);
        let nids = union(of_lc().map(|r| &r.nids));
        ref_nodes.insert(lc.clone(), fetch_nodes(conn, &nids, lc).await?);
    }
    let empty_terms = HashMap::new();
    let empty_media = HashMap::new();
    Ok(prepared
        .into_iter()
        .map(|(node, fields, refs)| {
            let lc = node.langcode();
            let node_terms: HashMap<String, TermInfo> =
                pick(&refs.tids, terms.get(&lc).unwrap_or(&empty_terms));
            let node_media: HashMap<String, MediaInfo> =
                pick(&refs.mids, media.get(&lc).unwrap_or(&empty_media));
            let nodes: HashMap<String, MediaInfo> =
                pick(&refs.nids, ref_nodes.get(&lc).unwrap_or(&empty_media));
            NodePage {
                users: pick(&refs.uids, &users),
                terms: node_terms,
                files: pick(&refs.fids, &files),
                media: node_media,
                nodes,
                editor_files: refs
                    .uuids
                    .iter()
                    .map(|u| (u.clone(), editor_files.get(u).cloned().flatten()))
                    .collect(),
                node,
                fields,
            }
        })
        .collect())
}

/// `EntityReferenceEntityFormatter::RECURSIVE_RENDER_LIMIT`.
pub const RECURSIVE_RENDER_LIMIT: u32 = 20;

/// The count of the entity view lazy builder's renders per target entity
/// in one request (`EntityReferenceEntityFormatter::viewElements()`'s
/// static counter): an entity rendered more than
/// [`RECURSIVE_RENDER_LIMIT`] times (a reference loop) is left out.
#[derive(Debug, Default)]
pub struct RecursiveRenderGuard(std::sync::Mutex<HashMap<String, u32>>);

impl RecursiveRenderGuard {
    /// Counts a render of the lazy builder's target (arguments: entity
    /// type, ID, ...); true when it is over the limit.
    pub fn over_limit(&self, args: &[Value]) -> bool {
        let arg = |i: usize| args.get(i).map(text_of).unwrap_or_default();
        let key = format!("{}:{}", arg(0), arg(1));
        self.0.lock().is_ok_and(|mut m| {
            let n = m.entry(key).or_insert(0);
            *n += 1;
            *n > RECURSIVE_RENDER_LIMIT
        })
    }
}

fn text_of(v: &Value) -> String {
    rupal_typed_data::php::to_string(v).unwrap_or_default()
}

/// The entity view lazy builder of `entity_reference_entity_view` for a
/// node target (arguments: `node`, ID, view mode, langcode):
/// `NodeViewBuilder::view($node, $view_mode)` of the translation in the
/// host item's language; an empty array when the node does not exist.
///
/// # Errors
///
/// Other entity types (not ported), database errors, unported formatters.
pub async fn reference_view(
    ctx: &PageContext,
    request: &rupal_page::ControllerRequest,
    args: &[Value],
) -> Result<PhpArray, PageError> {
    let arg = |i: usize| args.get(i).map(text_of).unwrap_or_default();
    let entity_type = arg(0);
    if entity_type != "node" {
        return Err(PageError::NotImplemented(format!(
            "entity_reference_entity_view of {entity_type} entities"
        )));
    }
    let id = arg(1).parse::<i64>().unwrap_or(0);
    let langcode = arg(3);
    let lc = (!langcode.is_empty()).then_some(langcode.as_str());
    let Some(page) = load_entity_in(&request.services.conn, &ctx.config, "node", id, lc).await?
    else {
        return Ok(PhpArray::new());
    };
    view(ctx, &page, &arg(2))
}

/// The runtime item of the default image of an empty image field
/// (`ImageFormatterBase::getEntitiesToView()`): `None` without a default
/// image or when no file has its UUID.
fn default_image_item(page: &NodePage, def: &FieldDefinition) -> Option<PhpArray> {
    let d = rupal_field::formatter::default_image(&def.settings, &def.storage.settings)?;
    let uuid = rupal_field::formatter::default_image_uuid(d);
    let (fid, _) = page.editor_files.get(&uuid)?.as_ref()?;
    Some(rupal_field::formatter::default_image_item(d, *fid))
}

/// The IDs of several lists, each once, in order.
fn union<'a>(lists: impl Iterator<Item = &'a Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for list in lists {
        for id in list {
            if !out.contains(id) {
                out.push(id.clone());
            }
        }
    }
    out
}

/// The entries of `from` for `ids`.
fn pick<V: Clone>(ids: &[String], from: &HashMap<String, V>) -> HashMap<String, V> {
    ids.iter()
        .filter_map(|id| from.get(id).map(|v| (id.clone(), v.clone())))
        .collect()
}

/// The IDs that the fields of `node` reference, in field and delta order.
fn references(node: &ContentEntity, fields: &[FieldDefinition]) -> References {
    let mut refs = References::default();
    for f in fields {
        let target = f
            .settings
            .get("target_type")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        for item in node.get(&f.name) {
            let Some(id) = item
                .iter()
                .find(|(k, _)| k == "target_id")
                .and_then(|(_, v)| db_text(v))
            else {
                continue;
            };
            match (f.field_type.as_str(), target.as_str()) {
                ("image" | "file", _) => refs.fids.push(id),
                ("entity_reference", "user") => refs.uids.push(id),
                ("entity_reference", "taxonomy_term") => refs.tids.push(id),
                ("entity_reference", "media") => refs.mids.push(id),
                ("entity_reference", "node") => refs.nids.push(id),
                _ => {}
            }
        }
    }
    // The files that formatted text references (EditorFileReference::process()
    // loads them by UUID while the text renders).
    refs.uuids = editor_file_uuids(node, fields);
    // The default image of an empty image field.
    for f in fields.iter().filter(|f| f.field_type == "image") {
        if !items(node, &f.name).is_empty() {
            continue;
        }
        if let Some(d) = rupal_field::formatter::default_image(&f.settings, &f.storage.settings) {
            let uuid = rupal_field::formatter::default_image_uuid(d);
            if !refs.uuids.contains(&uuid) {
                refs.uuids.push(uuid.clone());
            }
            refs.default_uuids.push(uuid);
        }
    }
    refs
}

/// The `data-entity-uuid`s of the formatted text fields (`text`,
/// `text_long`, `text_with_summary`: `value` and `summary`) of a loaded
/// entity, each once, in field and delta order: the files that
/// `EditorFileReference::process()` loads while the text renders.
#[must_use]
pub fn editor_file_uuids(entity: &ContentEntity, fields: &[FieldDefinition]) -> Vec<String> {
    let mut uuids: Vec<String> = Vec::new();
    for f in fields.iter().filter(|f| {
        matches!(
            f.field_type.as_str(),
            "text" | "text_long" | "text_with_summary"
        )
    }) {
        for item in entity.get(&f.name) {
            for property in ["value", "summary"] {
                let Some(text) = item
                    .iter()
                    .find(|(k, _)| k == property)
                    .and_then(|(_, v)| db_text(v))
                else {
                    continue;
                };
                for uuid in rupal_entity::save::editor_file_uuids(&text) {
                    if !uuids.contains(&uuid) {
                        uuids.push(uuid);
                    }
                }
            }
        }
    }
    uuids
}

/// `IN (:ids__0, ...)` of integer IDs given as text (an ID that is not a
/// number is -1, as before), and the IDs by number.
fn int_list(
    ids: &[String],
    args: &mut rupal_database::Args,
) -> (String, HashMap<i64, Vec<String>>) {
    let mut list = String::new();
    let mut by_number: HashMap<i64, Vec<String>> = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            list.push_str(", ");
        }
        let n = id.parse::<i64>().unwrap_or(-1);
        let p = format!(":ids__{i}");
        list.push_str(&p);
        args.add(p, n);
        by_number.entry(n).or_default().push(id.clone());
    }
    (list, by_number)
}

/// A column of a row.
fn column(r: &rupal_database::Row, c: &str) -> Option<DbValue> {
    r.get(c).cloned()
}

/// The referenced users (`uid`, `name`, `status` of the default
/// translation).
async fn fetch_users(
    conn: &Connection,
    uids: &[String],
) -> Result<HashMap<String, UserInfo>, PageError> {
    let mut users = HashMap::new();
    if uids.is_empty() {
        return Ok(users);
    }
    let mut args = rupal_database::Args::new();
    let (list, by_number) = int_list(uids, &mut args);
    let rows = conn
        .fetch_all(
            &format!("SELECT [uid], [name], [status] FROM {{users_field_data}} WHERE [uid] IN ({list}) AND [default_langcode] = 1"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let uid = column(r, "uid").and_then(|v| v.as_i64()).unwrap_or(0);
        let info = UserInfo {
            uid,
            name: column(r, "name")
                .and_then(|v| db_text(&v))
                .unwrap_or_default(),
            active: column(r, "status").and_then(|v| v.as_i64()) == Some(1),
        };
        for id in by_number.get(&uid).into_iter().flatten() {
            users.entry(id.clone()).or_insert_with(|| info.clone());
        }
    }
    Ok(users)
}

/// The referenced terms in `langcode` (that translation, else the default
/// translation).
async fn fetch_terms(
    conn: &Connection,
    tids: &[String],
    langcode: &str,
) -> Result<HashMap<String, TermInfo>, PageError> {
    let mut terms = HashMap::new();
    if tids.is_empty() {
        return Ok(terms);
    }
    let mut args = rupal_database::Args::new();
    let (list, by_number) = int_list(tids, &mut args);
    args.add(":lc", langcode.to_owned());
    let rows = conn
        .fetch_all(
            &format!("SELECT [tid], [name], [status], [langcode] FROM {{taxonomy_term_field_data}} WHERE [tid] IN ({list}) AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let Some(tid) = column(r, "tid").and_then(|v| v.as_i64()) else {
            continue;
        };
        let info = TermInfo {
            name: column(r, "name")
                .and_then(|v| db_text(&v))
                .unwrap_or_default(),
            published: column(r, "status").and_then(|v| v.as_i64()) == Some(1),
            langcode: column(r, "langcode")
                .and_then(|v| db_text(&v))
                .unwrap_or_default(),
        };
        // The first row of a term: its translation in `langcode` first.
        for id in by_number.get(&tid).into_iter().flatten() {
            terms.entry(id.clone()).or_insert_with(|| info.clone());
        }
    }
    Ok(terms)
}

/// The referenced files.
async fn fetch_files(
    conn: &Connection,
    fids: &[String],
) -> Result<HashMap<String, ReferencedFile>, PageError> {
    let mut files = HashMap::new();
    if fids.is_empty() {
        return Ok(files);
    }
    let mut args = rupal_database::Args::new();
    let (list, by_number) = int_list(fids, &mut args);
    let rows = conn
        .fetch_all(
            &format!("SELECT [fid], [uri], [filename], [filemime], [filesize] FROM {{file_managed}} WHERE [fid] IN ({list})"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let get = |c: &str| column(r, c).and_then(|v| db_text(&v));
        let Some(fid) = column(r, "fid").and_then(|v| v.as_i64()) else {
            continue;
        };
        let Some(uri) = get("uri") else { continue };
        for id in by_number.get(&fid).into_iter().flatten() {
            files.entry(id.clone()).or_insert_with(|| ReferencedFile {
                uri: uri.clone(),
                cache_tags: vec![format!("file:{id}")],
                filename: get("filename").unwrap_or_default(),
                filemime: get("filemime").unwrap_or_default(),
                filesize: get("filesize").and_then(|s| s.parse().ok()),
            });
        }
    }
    Ok(files)
}

/// The referenced media items in `langcode` (that translation, else the
/// default translation).
async fn fetch_media(
    conn: &Connection,
    mids: &[String],
    langcode: &str,
) -> Result<HashMap<String, MediaInfo>, PageError> {
    let mut media = HashMap::new();
    if mids.is_empty() {
        return Ok(media);
    }
    let mut args = rupal_database::Args::new();
    let (list, by_number) = int_list(mids, &mut args);
    args.add(":lc", langcode.to_owned());
    let rows = conn
        .fetch_all(
            &format!("SELECT [mid], [name], [status], [uid], [bundle], [langcode] FROM {{media_field_data}} WHERE [mid] IN ({list}) AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let get = |c: &str| column(r, c).and_then(|v| db_text(&v)).unwrap_or_default();
        let Some(mid) = column(r, "mid").and_then(|v| v.as_i64()) else {
            continue;
        };
        for id in by_number.get(&mid).into_iter().flatten() {
            media.entry(id.clone()).or_insert_with(|| MediaInfo {
                name: get("name"),
                published: get("status") == "1",
                uid: get("uid").parse().unwrap_or(0),
                bundle: get("bundle"),
                langcode: get("langcode"),
            });
        }
    }
    Ok(media)
}

/// The referenced nodes in `langcode` (that translation, else the default
/// translation).
async fn fetch_nodes(
    conn: &Connection,
    nids: &[String],
    langcode: &str,
) -> Result<HashMap<String, MediaInfo>, PageError> {
    let mut nodes = HashMap::new();
    if nids.is_empty() {
        return Ok(nodes);
    }
    let mut args = rupal_database::Args::new();
    let (list, by_number) = int_list(nids, &mut args);
    args.add(":lc", langcode.to_owned());
    let rows = conn
        .fetch_all(
            &format!("SELECT [nid], [title], [status], [uid], [type], [langcode] FROM {{node_field_data}} WHERE [nid] IN ({list}) AND ([default_langcode] = 1 OR [langcode] = :lc) ORDER BY CASE WHEN [langcode] = :lc THEN 0 ELSE 1 END"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let get = |c: &str| column(r, c).and_then(|v| db_text(&v)).unwrap_or_default();
        let Some(nid) = column(r, "nid").and_then(|v| v.as_i64()) else {
            continue;
        };
        for id in by_number.get(&nid).into_iter().flatten() {
            nodes.entry(id.clone()).or_insert_with(|| MediaInfo {
                name: get("title"),
                published: get("status") == "1",
                uid: get("uid").parse().unwrap_or(0),
                bundle: get("type"),
                langcode: get("langcode"),
            });
        }
    }
    Ok(nodes)
}

/// The files of `data-entity-uuid`s: uuid => (fid, URI), `None` when no
/// file has the UUID.
///
/// # Errors
///
/// A database error.
pub async fn fetch_editor_files(
    conn: &Connection,
    uuids: &[String],
) -> Result<HashMap<String, Option<(i64, String)>>, PageError> {
    let mut out: HashMap<String, Option<(i64, String)>> =
        uuids.iter().map(|u| (u.clone(), None)).collect();
    if uuids.is_empty() {
        return Ok(out);
    }
    let mut args = rupal_database::Args::new();
    let mut list = String::new();
    for (i, uuid) in uuids.iter().enumerate() {
        if i > 0 {
            list.push_str(", ");
        }
        let p = format!(":uuids__{i}");
        list.push_str(&p);
        args.add(p, uuid.clone());
    }
    let rows = conn
        .fetch_all(
            &format!("SELECT [fid], [uri], [uuid] FROM {{file_managed}} WHERE [uuid] IN ({list})"),
            &args,
        )
        .await
        .map_err(db_err)?;
    for r in &rows {
        let get = |c: &str| column(r, c).and_then(|v| db_text(&v));
        let (Some(uuid), Some(fid), Some(uri)) = (
            get("uuid"),
            get("fid").and_then(|f| f.parse::<i64>().ok()),
            get("uri"),
        ) else {
            continue;
        };
        if let Some(slot) = out.get_mut(&uuid)
            && slot.is_none()
        {
            *slot = Some((fid, uri));
        }
    }
    Ok(out)
}

/// The node's string value of a field property.
fn value(node: &ContentEntity, field: &str, property: &str) -> String {
    node.get_value(field, property)
        .and_then(db_text)
        .unwrap_or_default()
}

fn flag(node: &ContentEntity, field: &str) -> bool {
    value(node, field, "value") == "1"
}

/// `$node->toUrl()->toString()` (no path alias lookup yet).
pub fn node_url(nid: i64) -> String {
    format!("/node/{nid}")
}

/// The account object of a user (`#account` of `username`): the values the
/// user module's preprocess and templates read.
pub fn account_object(user: &UserInfo, profile_access: bool) -> Value {
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&user.uid.to_string()));
    methods.insert("label", Value::str(&user.name));
    methods.insert("getDisplayName", Value::str(&user.name));
    methods.insert("getAccountName", Value::str(&user.name));
    methods.insert("isAnonymous", Value::Bool(user.uid == 0));
    methods.insert("isAuthenticated", Value::Bool(user.uid > 0));
    methods.insert("getEntityTypeId", Value::str("user"));
    let mut props = PhpArray::new();
    props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
    props.insert("uid", Value::Int(user.uid));
    props.insert("name", Value::str(&user.name));
    props.insert("profile_access", Value::Bool(profile_access));
    Value::Object(PhpObject {
        class: ClassName::new(USER_CLASS),
        props,
    })
}

/// The site facts that formatters need on a node page.
#[derive(Debug)]
pub struct PageEnvironment<'a> {
    page: &'a NodePage,
    ctx: &'a PageContext,
    validator: Option<&'a rupal_page::path_validator::PagePathValidator>,
}

impl<'a> PageEnvironment<'a> {
    /// The environment of a loaded page (its entity and referenced entities).
    pub fn new(page: &'a NodePage, ctx: &'a PageContext) -> Self {
        Self {
            page,
            ctx,
            validator: None,
        }
    }

    /// The page's path validator: `link` items resolve their `internal:`
    /// URIs with it.
    #[must_use]
    pub fn with_path_validator(
        mut self,
        validator: &'a rupal_page::path_validator::PagePathValidator,
    ) -> Self {
        self.validator = Some(validator);
        self
    }

    fn can(&self, permission: &str) -> bool {
        self.ctx.account.has_permission(permission)
    }
}

/// `DateFormatter::format()` with the date format config of the page
/// (moved to rupal-page: the `format_date` Twig filter uses it too).
pub use rupal_page::context::format_date;

/// `EditorFileReference::process()`'s facts of a file loaded by UUID
/// (`fetch_editor_files()`): `createFileUrl()` of a public file and its
/// image dimensions (`ImageFactory::get()`, `getimagesize()` of the file
/// below the site root); `Some(None)` when no file has the UUID, `None` for
/// a file of another scheme (not loaded here).
#[must_use]
pub fn editor_file_facts(
    ctx: &PageContext,
    file: Option<&(i64, String)>,
) -> Option<Option<rupal_field::formatter::EditorFileFacts>> {
    let Some((fid, uri)) = file.cloned() else {
        return Some(None);
    };
    if !uri.starts_with("public://") {
        return None;
    }
    let settings = rupal_kernel::RequestContext::with(|c| c.settings.clone())?;
    let wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
        &settings,
        ctx.site_root.clone(),
    );
    let url_ctx = rupal_file::stream_wrapper::UrlContext::new("http://localhost");
    let url = rupal_file::url::FileUrlGenerator::new(&wrappers, &url_ctx)
        .generate_string(&uri)
        .ok()?;
    let dimensions = wrappers
        .realpath(&uri)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| rupal_file::image_info::image_info(&b))
        .map(|i| (i.width, i.height));
    Some(Some(rupal_field::formatter::EditorFileFacts {
        fid,
        url,
        dimensions,
    }))
}

impl FormatterEnvironment for PageEnvironment<'_> {
    /// `Url::fromUri()` with the page's path validator.
    fn link_url(&self, uri: &str, options: &PhpArray) -> Option<(Value, PhpArray)> {
        let validator = self.validator?;
        let url =
            rupal_routing::Url::from_uri(uri, options.clone(), validator, validator.protocols())
                .ok()?;
        let url_options = url.options.clone();
        Some((rupal_theme::values::url_value(&url), url_options))
    }

    /// `$node->toUrl()` (the canonical route; other entity types of the
    /// page environment, content blocks, have none here).
    fn host_entity_uri(&self) -> Option<(String, String)> {
        let entity = &self.page.node;
        if entity.entity_type().id != "node" {
            return None;
        }
        Some((
            format!("route:entity.node.canonical;node={}", entity.id()?),
            "node".to_owned(),
        ))
    }

    fn file_link_uri(&self, uri: &str) -> Option<String> {
        rupal_file::url::public_base_uri(uri)
    }

    fn referenced_entity(&self, entity_type: &str, id: &str) -> Option<ReferencedEntity> {
        match entity_type {
            "taxonomy_term" => {
                let term = self.page.terms.get(id)?;
                let access = term.published && self.can("access content");
                Some(ReferencedEntity {
                    label: term.name.clone(),
                    cache_tags: vec![format!("taxonomy_term:{id}")],
                    access,
                    access_contexts: vec!["user.permissions".into()],
                    link_contexts: Vec::new(),
                    uri: format!("route:entity.taxonomy_term.canonical;taxonomy_term={id}"),
                    langcode: term.langcode.clone(),
                })
            }
            // MediaAccessControlHandler `view` (rupal-entity) on the
            // loaded values.
            "media" => {
                let media = self.page.media.get(id)?;
                let account = &self.ctx.account;
                let mut access_contexts = vec!["user.permissions".to_owned()];
                let access = if self.can("administer media") {
                    true
                } else if media.published {
                    self.can("view media")
                } else if self.can("view own unpublished media") {
                    access_contexts.push("user".into());
                    account.uid != 0 && account.uid == media.uid as u64
                } else {
                    false
                };
                Some(ReferencedEntity {
                    label: media.name.clone(),
                    cache_tags: vec![format!("media:{id}")],
                    access,
                    access_contexts,
                    link_contexts: Vec::new(),
                    uri: format!("route:entity.media.canonical;media={id}"),
                    langcode: media.langcode.clone(),
                })
            }
            // NodeAccessControlHandler `view` without node grants: `bypass
            // node access`, else `access content` for a published node or
            // `view own unpublished content` for the owner's (the `user`
            // context).
            "node" => {
                let node = self.page.nodes.get(id)?;
                let account = &self.ctx.account;
                let mut access_contexts = vec!["user.permissions".to_owned()];
                let access = if self.can("bypass node access") {
                    true
                } else if !self.can("access content") {
                    false
                } else if node.published {
                    true
                } else if self.can("view own unpublished content") {
                    access_contexts.push("user".into());
                    account.uid != 0 && account.uid == node.uid as u64
                } else {
                    false
                };
                Some(ReferencedEntity {
                    label: node.name.clone(),
                    cache_tags: vec![format!("node:{id}")],
                    access,
                    access_contexts,
                    link_contexts: Vec::new(),
                    uri: format!("route:entity.node.canonical;node={id}"),
                    langcode: node.langcode.clone(),
                })
            }
            "user" => {
                let user = self.page.users.get(id)?;
                Some(ReferencedEntity {
                    label: user.name.clone(),
                    cache_tags: vec![format!("user:{id}")],
                    // `view label` of users is always allowed.
                    access: true,
                    access_contexts: Vec::new(),
                    link_contexts: Vec::new(),
                    uri: format!("route:entity.user.canonical;user={id}"),
                    // Users are not translated here: the site default.
                    langcode: "en".to_owned(),
                })
            }
            _ => None,
        }
    }

    fn referenced_file(&self, fid: &str) -> Option<ReferencedFile> {
        self.page.files.get(fid).cloned()
    }

    /// `createFileUrl()` of a public file and its image dimensions
    /// (`ImageFactory::get()`, `getimagesize()` of the file below the site
    /// root); a file of another scheme is not loaded here.
    fn editor_file(&self, uuid: &str) -> Option<Option<rupal_field::formatter::EditorFileFacts>> {
        editor_file_facts(self.ctx, self.page.editor_files.get(uuid)?.as_ref())
    }

    fn account(&self, uid: &str) -> Option<Value> {
        let user = self.page.users.get(uid)?;
        // UserAccessControlHandler `view`: own account, or `access user
        // profiles` for active accounts.
        let profile_access = (user.uid > 0 && self.ctx.account.uid == user.uid as u64)
            || (user.active && self.can("access user profiles"));
        Some(account_object(user, profile_access))
    }

    fn format_date(&self, timestamp: i64, kind: &str, format: &str, tz: &str) -> String {
        format_date(&self.ctx.config, timestamp, kind, format, tz)
    }

    fn responsive_image_style_cache_tags(&self, id: &str) -> Option<Vec<String>> {
        let data = self
            .ctx
            .config
            .get(&format!("responsive_image.styles.{id}"))?;
        let mut tags = vec![format!("config:responsive_image.styles.{id}")];
        for style in rupal_field::formatter::responsive_image_style_ids(data) {
            for t in self.image_style_cache_tags(&style) {
                if !tags.contains(&t) {
                    tags.push(t);
                }
            }
        }
        Some(tags)
    }

    fn image_style_cache_tags(&self, style: &str) -> Vec<String> {
        if self
            .ctx
            .config
            .get(&format!("image.style.{style}"))
            .is_some()
        {
            vec![format!("config:image.style.{style}")]
        } else {
            Vec::new()
        }
    }
}

/// The base field display options of nodes (`Node::baseFieldDefinitions()`
/// `setDisplayOptions('view', ...)`; all three are display-configurable).
fn base_display_options(name: &str) -> Option<PhpArray> {
    let (formatter, weight) = match name {
        "title" => ("string", -5),
        "uid" => ("author", 0),
        "created" => ("timestamp", 0),
        _ => return None,
    };
    Some(arr(&[
        ("label", Value::str("hidden")),
        ("type", Value::str(formatter)),
        ("weight", Value::Int(weight)),
    ]))
}

/// The display of a node bundle in a view mode.
pub fn render_display(ctx: &PageContext, page: &NodePage, view_mode: &str) -> RenderDisplay {
    let defaults: Vec<FieldDisplayDefault> = page
        .fields
        .iter()
        .map(|f| FieldDisplayDefault {
            name: f.name.clone(),
            configurable: true,
            options: base_display_options(&f.name).unwrap_or_default(),
        })
        .collect();
    // node_entity_extra_field_info(): `links` (weight 100, visible).
    let mut extra = vec![ExtraField {
        name: "links".into(),
        weight: 100,
        visible: true,
    }];
    // EntityTypeInfo::entityExtraFieldInfo() of content_moderation:
    // `content_moderation_control` (weight -20, visible) on moderated
    // bundles.
    if moderated_bundle(ctx, "node", &page.node.bundle()) {
        extra.push(ExtraField {
            name: "content_moderation_control".into(),
            weight: -20,
            visible: true,
        });
    }
    collect_render_display(
        |name| ctx.config.get(name),
        "node",
        &page.node.bundle(),
        view_mode,
        &defaults,
        &extra,
    )
}

/// `ModerationInformation::shouldModerateEntitiesOfBundle()` from the page
/// config: a `content_moderation` workflow lists the bundle.
pub fn moderated_bundle(ctx: &PageContext, entity_type: &str, bundle: &str) -> bool {
    ctx.config
        .objects
        .range("workflows.workflow.".to_owned()..)
        .take_while(|(n, _)| n.starts_with("workflows.workflow."))
        .any(|(_, w)| {
            w.get("type").and_then(Value::as_str) == Some("content_moderation")
                && matches!(
                    w.get("type_settings")
                        .and_then(|s| s.get("entity_types"))
                        .and_then(|e| e.get(entity_type)),
                    Some(Value::Array(b)) if b.iter().any(|(_, v)| v.as_str() == Some(bundle))
                )
        })
}

/// The node object in render arrays (`#node`, `#object`, route parameter).
pub fn node_object(ctx: &PageContext, page: &NodePage) -> Value {
    let node = &page.node;
    let nid = node.id().unwrap_or(0);
    let bundle = node.bundle();
    let mut methods = PhpArray::new();
    methods.insert("id", Value::str(&nid.to_string()));
    methods.insert("uuid", Value::str(&value(node, "uuid", "value")));
    methods.insert("label", Value::str(&value(node, "title", "value")));
    methods.insert("getTitle", Value::str(&value(node, "title", "value")));
    methods.insert("bundle", Value::str(&bundle));
    methods.insert("getType", Value::str(&bundle));
    methods.insert("getEntityTypeId", Value::str("node"));
    methods.insert(LANGCODE_METHOD, Value::str(&node.langcode()));
    methods.insert(
        "isDefaultTranslation",
        Value::Bool(node.langcode() == node.default_translation_langcode()),
    );
    methods.insert("isNew", Value::Bool(false));
    methods.insert("isPromoted", Value::Bool(flag(node, "promote")));
    methods.insert("isSticky", Value::Bool(flag(node, "sticky")));
    methods.insert("isPublished", Value::Bool(flag(node, "status")));
    methods.insert("getOwnerId", Value::str(&value(node, "uid", "target_id")));
    methods.insert(
        "getCreatedTime",
        Value::str(&value(node, "created", "value")),
    );
    methods.insert(
        "getChangedTime",
        Value::str(&value(node, "changed", "value")),
    );
    let mut props = PhpArray::new();
    props.insert(rupal_theme::values::TWIG_METHODS, Value::Array(methods));
    props.insert(
        rupal_theme::values::TWIG_PROPERTIES,
        node_twig_properties(ctx, &bundle),
    );
    // `getTranslationLanguages()` with each translation's status: the
    // hreflang links of content_translation on every route with the node
    // as parameter (the canonical page sets the same).
    let mut translations = PhpArray::new();
    for lc in node.translation_langcodes() {
        let mut t = node.clone();
        t.switch_translation(&lc);
        translations.insert(lc.as_str(), Value::Int(i64::from(flag(&t, "status"))));
    }
    props.insert(TRANSLATIONS_PROP, Value::Array(translations));
    props.insert("nid", Value::Int(nid));
    props.insert("type", Value::str(&bundle));
    props.insert("url", Value::str(&node_url(nid)));
    let display_submitted = ctx
        .config
        .value(&format!("node.type.{bundle}"), &["display_submitted"])
        .is_some_and(rupal_typed_data::php::to_bool);
    props.insert("display_submitted", Value::Bool(display_submitted));
    // The author picture: the user view builder in the `compact` view mode.
    let owner = value(node, "uid", "target_id");
    if let Some(user) = page.users.get(&owner) {
        props.insert(
            "author_picture",
            Value::Array(user_view(ctx, user, "compact")),
        );
    }
    Value::Object(PhpObject {
        class: ClassName::new(NODE_CLASS),
        props,
    })
}

/// The magic properties of the node that templates read: `node.type`
/// (the `type` field item list) with `target_id` and `entity` (the node
/// type: `node.type.entity.label()` in umami's card templates).
fn node_twig_properties(ctx: &PageContext, bundle: &str) -> Value {
    let label = ctx
        .config
        .string(&format!("node.type.{bundle}"), &["name"])
        .unwrap_or_default();
    let mut type_methods = PhpArray::new();
    type_methods.insert("id", Value::str(bundle));
    type_methods.insert("label", Value::str(&label));
    type_methods.insert("getEntityTypeId", Value::str("node_type"));
    let mut type_props = PhpArray::new();
    type_props.insert(
        rupal_theme::values::TWIG_METHODS,
        Value::Array(type_methods),
    );
    let node_type = Value::Object(PhpObject {
        class: ClassName::new("Drupal\\node\\Entity\\NodeType"),
        props: type_props,
    });
    let mut item_props = PhpArray::new();
    item_props.insert("target_id", Value::str(bundle));
    item_props.insert("entity", node_type);
    let mut list_props = PhpArray::new();
    list_props.insert(
        rupal_theme::values::TWIG_METHODS,
        Value::Array(PhpArray::new()),
    );
    list_props.insert(
        rupal_theme::values::TWIG_PROPERTIES,
        Value::Array(item_props),
    );
    let mut properties = PhpArray::new();
    properties.insert(
        "type",
        Value::Object(PhpObject {
            class: ClassName::new("Drupal\\Core\\Field\\EntityReferenceFieldItemList"),
            props: list_props,
        }),
    );
    Value::Array(properties)
}

/// The `#cache` contexts of `EntityViewBuilder::getBuildDefaults()` after
/// `hook_entity_build_defaults_alter()`: layout_builder adds
/// `route.name.is_layout_builder_ui` (part of the render cache ID).
fn build_default_contexts(ctx: &PageContext) -> Value {
    let mut contexts = PhpArray::new();
    if ctx.module_exists("layout_builder") {
        contexts.push(Value::str("route.name.is_layout_builder_ui"));
    }
    Value::Array(contexts)
}

/// `UserViewBuilder::view($account, $view_mode)` for a user without a
/// picture: the `user` theme hook with no visible component (the
/// `user_picture` field of the reference site is empty; `member_for` is
/// hidden in `compact`).
pub fn user_view(ctx: &PageContext, user: &UserInfo, view_mode: &str) -> PhpArray {
    let uid = user.uid.to_string();
    let mut cache = PhpArray::new();
    cache.insert("tags", list(&["user_view", &format!("user:{uid}")]));
    cache.insert("contexts", build_default_contexts(ctx));
    cache.insert("max-age", Value::Int(-1));
    cache.insert("keys", list(&["entity_view", "user", &uid, view_mode]));
    cache.insert("bin", Value::str("render"));
    // EntityViewBuilder::alterBuild() of users: the contextual links
    // (the `user` template does not print the placeholder; only the
    // `contextual-region` class shows).
    let mut params = PhpArray::new();
    params.insert("user", Value::Int(user.uid));
    let mut link = PhpArray::new();
    link.insert("route_parameters", Value::Array(params));
    let mut contextual = PhpArray::new();
    contextual.insert("user", Value::Array(link));
    arr(&[
        ("#user", account_object(user, false)),
        ("#view_mode", Value::str(view_mode)),
        ("#cache", Value::Array(cache)),
        ("#theme", Value::str("user")),
        ("#contextual_links", Value::Array(contextual)),
    ])
}

/// The items of a field as PHP arrays (values as strings, like PDO).
pub fn items(node: &ContentEntity, field: &str) -> Vec<PhpArray> {
    node.get(field)
        .iter()
        .map(|item| {
            let mut a = PhpArray::new();
            for (k, v) in item {
                a.insert(
                    k.as_str(),
                    db_text(v).map_or(Value::Null, |s| Value::str(&s)),
                );
            }
            a
        })
        .filter(|a| a.iter().any(|(_, v)| !matches!(v, Value::Null)))
        .collect()
}

/// `Url` objects for the `__url` arrays that formatters return
/// (`route:<name>;<param>=<value>` URIs and external URIs).
fn resolve_urls(a: &mut PhpArray) {
    for (k, v) in a.iter_mut() {
        let Value::Array(inner) = v else { continue };
        let is_url_key = matches!(k, rupal_php_compat::ArrayKey::Str(s) if s.as_slice() == b"#url");
        if is_url_key
            && let Some(uri) = inner
                .get("__url")
                .and_then(rupal_typed_data::php::to_string)
        {
            let mut options = match inner.get("options") {
                Some(Value::Array(o)) => o.clone(),
                _ => PhpArray::new(),
            };
            let url = if let Some(route) = uri.strip_prefix("route:") {
                let mut parts = route.split(';');
                let name = parts.next().unwrap_or_default().to_owned();
                let mut params = PhpArray::new();
                for p in parts {
                    if let Some((pk, pv)) = p.split_once('=') {
                        params.insert(pk, Value::str(pv));
                    }
                }
                // Entity URLs carry the entity language (`hreflang`).
                if options.get("entity_type").is_some() {
                    options.remove("entity_type");
                    let langcode = match options.remove("language") {
                        Some(Value::Object(o)) => {
                            o.prop("id").and_then(rupal_typed_data::php::to_string)
                        }
                        _ => None,
                    }
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| "en".to_owned());
                    let mut attrs = match options.get("attributes") {
                        Some(Value::Array(x)) => x.clone(),
                        _ => PhpArray::new(),
                    };
                    attrs.insert("hreflang", Value::str(&langcode));
                    options.insert("attributes", Value::Array(attrs));
                }
                rupal_routing::Url::from_route(&name, params, options)
            } else if uri.starts_with("base:") {
                // The file links of the image formatters
                // (`FileUrlGenerator::generate()`).
                rupal_routing::Url {
                    target: rupal_routing::UrlTarget::Unrouted {
                        uri,
                        external: false,
                    },
                    options,
                }
            } else {
                // External URIs stay as they are (the link formatters of
                // the link module make their own `Url` objects).
                continue;
            };
            *v = rupal_theme::values::url_value(&url);
            continue;
        }
        resolve_urls(inner);
    }
}

/// `$node->get($field)->status` of a comment field (`CommentItem`): the
/// stored item, else the field's default value (`CommentFieldItemList::get()`).
pub fn comment_status(ctx: &PageContext, node: &ContentEntity, field: &str) -> i64 {
    let int = |v: &Value| match v {
        Value::Int(i) => *i,
        other => rupal_typed_data::php::to_int(other),
    };
    if node.get(field).is_empty() {
        return ctx
            .config
            .value(
                &format!("field.field.node.{}.{field}", node.bundle()),
                &["default_value"],
            )
            .and_then(Value::as_array)
            .and_then(|a| a.get(0i64))
            .and_then(|first| first.get("status"))
            .map_or(0, int);
    }
    node.get_value(field, "status")
        .and_then(DbValue::as_i64)
        .unwrap_or(0)
}

/// `NodeViewBuilder::view($node, $view_mode)`: the node render array with
/// its built components, as `EntityViewController::view()` returns it.
///
/// # Errors
///
/// Unported formatters.
pub fn view(ctx: &PageContext, page: &NodePage, view_mode: &str) -> Result<PhpArray, PageError> {
    let node = &page.node;
    let nid = node.id().unwrap_or(0);
    let object = node_object(ctx, page);
    let mut display = render_display(ctx, page, view_mode);
    if ctx.module_exists("layout_builder") && layout_builder_enabled(ctx, &display) {
        layout_builder_components(ctx, &mut display);
    }
    let env = PageEnvironment::new(page, ctx);
    let langcode = node.langcode();

    // getBuildDefaults().
    let mut cache = PhpArray::new();
    cache.insert("tags", list(&["node_view", &format!("node:{nid}")]));
    cache.insert("contexts", build_default_contexts(ctx));
    cache.insert("max-age", Value::Int(-1));
    // Only the default revision is render cached.
    if node.is_default_revision() {
        cache.insert(
            "keys",
            list(&["entity_view", "node", &nid.to_string(), view_mode]),
        );
        cache.insert("bin", Value::str("render"));
    }
    let mut build = PhpArray::new();
    build.insert("#node", object.clone());
    build.insert("#view_mode", Value::str(view_mode));
    build.insert("#cache", Value::Array(cache));
    build.insert("#theme", Value::str("node"));
    // NodeViewBuilder::alterBuild(): the contextual links of a saved node
    // (`node`; `node_revision` for another revision).
    {
        let mut params = PhpArray::new();
        params.insert("node", Value::Int(nid));
        let group = if node.is_default_revision() {
            "node"
        } else {
            params.insert("node_revision", Value::Int(node.revision_id().unwrap_or(0)));
            "node_revision"
        };
        let mut metadata = PhpArray::new();
        metadata.insert("changed", Value::str(&value(node, "changed", "value")));
        let mut link = PhpArray::new();
        link.insert("route_parameters", Value::Array(params));
        link.insert("metadata", Value::Array(metadata));
        let mut contextual = PhpArray::new();
        contextual.insert(group, Value::Array(link));
        build.insert("#contextual_links", Value::Array(contextual));
    }

    // buildComponents(): EntityViewDisplay::buildMultiple().
    for c in &display.components {
        let Some(mut element) = field_element(&env, &object, c, view_mode)? else {
            continue;
        };
        if !element.is_empty() {
            element.insert("#weight", c.weight.clone());
        }
        build.insert(c.name.as_str(), Value::Array(element));
    }
    // NodeViewBuilder::buildComponents(): the links lazy builder.
    if let Some(links) = display.component("links") {
        let mut element = links_element(nid, view_mode, &langcode);
        element.insert("#weight", links.weight.clone());
        build.insert("links", Value::Array(element));
    }
    // LayoutBuilderEntityViewDisplay::buildMultiple():
    // the sections are built by the layout_builder crate in a lazy builder
    // (it loads the blocks of the sections); layout_builder's
    // hook_entity_view_alter() moves the extra fields into their blocks.
    if ctx.module_exists("layout_builder") && layout_builder_enabled(ctx, &display) {
        build.remove("links");
        let mut args = PhpArray::new();
        args.push(Value::str("node"));
        args.push(Value::str(&nid.to_string()));
        args.push(Value::str(&display.id));
        args.push(Value::str(view_mode));
        let mut lazy = PhpArray::new();
        lazy.push(Value::str(LAYOUT_BUILDER_SECTIONS));
        lazy.push(Value::Array(args));
        build.insert(
            "_layout_builder",
            Value::Array(arr(&[("#lazy_builder", Value::Array(lazy))])),
        );
    }
    Ok(build)
}

/// The lazy builder that the comment crate registers for a `comment` field
/// with open or closed comments (`CommentDefaultFormatter::view()`;
/// arguments: host entity type, ID, field name, view mode).
pub const COMMENT_FIELD_VIEW: &str =
    "Drupal\\comment\\Plugin\\Field\\FieldFormatter\\CommentDefaultFormatter::view";

/// The lazy builder that the layout_builder crate registers for the
/// sections of an entity (`LayoutBuilderEntityViewDisplay::buildSections()`;
/// arguments: entity type, ID, display ID, view mode).
pub const LAYOUT_BUILDER_SECTIONS: &str =
    "Drupal\\layout_builder\\Entity\\LayoutBuilderEntityViewDisplay::buildSections";

/// `third_party_settings.layout_builder.enabled` of a stored display.
pub fn layout_builder_enabled(ctx: &PageContext, display: &RenderDisplay) -> bool {
    display.stored
        && ctx
            .config
            .value(
                &format!("core.entity_view_display.{}", display.id),
                &["third_party_settings", "layout_builder", "enabled"],
            )
            .is_some_and(rupal_typed_data::php::to_bool)
}

/// `LayoutBuilderEntityViewDisplay::getComponent()`: a field's display
/// options are the `formatter` of the first `field_block` (or
/// `extra_field_block`, which has none) of that field in the display's
/// default sections. The components keep their weight and region.
pub fn layout_builder_components(ctx: &PageContext, display: &mut RenderDisplay) {
    let Some(Value::Array(sections)) = ctx.config.value(
        &format!("core.entity_view_display.{}", display.id),
        &["third_party_settings", "layout_builder", "sections"],
    ) else {
        return;
    };
    let text = |v: Option<&Value>| {
        v.and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default()
    };
    for c in &mut display.components {
        let found = sections
            .iter()
            .filter_map(|(_, s)| s.get("components").and_then(Value::as_array))
            .flat_map(|components| components.iter())
            .filter_map(|(_, component)| component.get("configuration").and_then(Value::as_array))
            .find(|configuration| {
                let id = text(configuration.get("id"));
                let mut parts = id.split(':');
                matches!(parts.next(), Some("field_block" | "extra_field_block"))
                    && parts.nth(2) == Some(c.name.as_str())
            });
        let Some(Value::Array(formatter)) = found.and_then(|f| f.get("formatter")) else {
            continue;
        };
        let formatter_id = text(formatter.get("type"));
        let stored = match formatter.get("settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        c.settings = rupal_field::formatter::settings(&formatter_id, &stored).unwrap_or(stored);
        c.formatter = Some(formatter_id);
        c.label = formatter
            .get("label")
            .map_or_else(|| "above".to_owned(), |l| text(Some(l)));
        c.third_party_settings = match formatter.get("third_party_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
    }
}

/// The `links` lazy builder element of `NodeViewBuilder::buildComponents()`
/// (without `#weight`).
pub fn links_element(nid: i64, view_mode: &str, langcode: &str) -> PhpArray {
    let mut args = PhpArray::new();
    args.push(Value::str(&nid.to_string()));
    args.push(Value::str(view_mode));
    args.push(Value::str(langcode));
    args.push(Value::Bool(false));
    args.push(Value::Null);
    let mut lazy = PhpArray::new();
    lazy.push(Value::str(RENDER_LINKS));
    lazy.push(Value::Array(args));
    arr(&[("#lazy_builder", Value::Array(lazy))])
}

/// `$entity->get($name)->view($display_options)` for a field of the page's
/// entity (`FormatterBase::view()` with the field's items): `None` when
/// the entity has no such field or the component has no formatter.
///
/// # Errors
///
/// Unported formatters.
pub fn field_element(
    env: &PageEnvironment<'_>,
    object: &Value,
    c: &rupal_field::entity_view::DisplayComponent,
    view_mode: &str,
) -> Result<Option<PhpArray>, PageError> {
    let page = env.page;
    let Some(def) = page.fields.iter().find(|f| f.name == c.name) else {
        return Ok(None);
    };
    if c.formatter.is_none() {
        return Ok(None);
    }
    // CommentDefaultFormatter::viewElements(): nothing for hidden comments
    // (status 0; a node saved before the field existed has the field's
    // default status, `CommentFieldItemList::get()`). Open and closed
    // comments need the database (thread, statistics, form): the comment
    // module builds the field in the lazy builder [`COMMENT_FIELD_VIEW`]
    // (no cache keys: rendered in place).
    if def.field_type == "comment" {
        if comment_status(env.ctx, &page.node, &c.name) == 0 {
            return Ok(None);
        }
        let mut args = PhpArray::new();
        args.push(Value::str("node"));
        args.push(Value::str(&page.node.id().unwrap_or(0).to_string()));
        args.push(Value::str(&c.name));
        args.push(Value::str(view_mode));
        let mut lazy = PhpArray::new();
        lazy.push(Value::str(COMMENT_FIELD_VIEW));
        lazy.push(Value::Array(args));
        return Ok(Some(arr(&[("#lazy_builder", Value::Array(lazy))])));
    }
    let entity = &page.node;
    let bundle = entity.bundle();
    let langcode = entity.langcode();
    let mut field_items = items(entity, &c.name);
    if field_items.is_empty()
        && def.field_type == "image"
        && let Some(item) = default_image_item(page, def)
    {
        field_items.push(item);
    }
    let info = FieldViewInfo {
        label: def.label.as_deref().unwrap_or_default(),
        field_type: &def.field_type,
        translatable: def.translatable,
        multiple: def.storage.cardinality != 1,
        entity_type: entity.entity_type().id,
        bundle: &bundle,
        object,
        langcode: &langcode,
        view_mode,
    };
    let fctx = FormatterContext {
        field_type: &def.field_type,
        field_settings: &def.settings,
        item_langcode: &langcode,
        entity_is_new: false,
        env,
    };
    let mut element = field_view(c, &info, fctx, &field_items)
        .map_err(|e| PageError::NotImplemented(e.to_string()))?;
    resolve_urls(&mut element);
    Ok(Some(element))
}
