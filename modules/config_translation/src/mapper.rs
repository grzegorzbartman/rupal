//! The mapper of a request: `ConfigMapperInterface` after
//! `populateFromRouteMatch()` for the simple config mappers
//! (`ConfigNamesMapper`, [`crate::MAPPERS`]) and the config entity and field
//! mappers (`ConfigEntityMapper`, `ConfigFieldMapper`,
//! [`rupal_menu::config_translation::CONFIG_ENTITY_MAPPERS`]).

use std::collections::BTreeMap;

use rupal_config::DatabaseStorage;
use rupal_config::schema::{NodeId, SchemaRegistry, TypedConfig};
use rupal_menu::config_translation::{ConfigEntityMapperDef, config_entity_mapper};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::{Mapper, mapper};

/// Which kind of mapper serves the route.
#[derive(Debug, Clone, Copy)]
pub enum MapperKind {
    /// A simple config mapper (`ConfigNamesMapper`).
    Names(&'static Mapper),
    /// A config entity or field mapper.
    Entity(&'static ConfigEntityMapperDef),
}

/// A mapper populated from the route (`populateFromRouteMatch()`).
#[derive(Debug, Clone)]
pub struct ActiveMapper {
    /// The plugin ID.
    pub plugin_id: String,
    /// The kind and definition.
    pub kind: MapperKind,
    /// `getTitle()`: the translated title of a simple mapper,
    /// `<entity label> <singular type label>` of an entity mapper.
    pub title: Value,
    /// `getBaseRouteName()`.
    pub base_route_name: String,
    /// `getBaseRouteParameters()` (the raw parameters of the route without
    /// `langcode`).
    pub base_params: PhpArray,
    /// `getConfigNames()`.
    pub names: Vec<String>,
    /// The active data of each name (`getConfigData()`; missing objects
    /// are empty).
    pub data: BTreeMap<String, PhpArray>,
}

impl ActiveMapper {
    /// `getOverviewRouteName()`.
    #[must_use]
    pub fn overview_route_name(&self) -> String {
        match self.kind {
            MapperKind::Names(m) => {
                format!("config_translation.item.overview.{}", m.base_route_name)
            }
            MapperKind::Entity(d) => d.overview_route_name(),
        }
    }

    /// `getAddRouteName()`, `getEditRouteName()`, `getDeleteRouteName()`.
    #[must_use]
    pub fn item_route_name(&self, kind: &str) -> String {
        format!("config_translation.item.{kind}.{}", self.base_route_name)
    }

    /// `getAddRouteParameters()`: the base parameters and `langcode`.
    #[must_use]
    pub fn langcode_params(&self, langcode: &str) -> PhpArray {
        let mut p = self.base_params.clone();
        p.insert("langcode", Value::str(langcode));
        p
    }

    /// `getLangcodeFromConfig()` of each name: `None` when they differ
    /// (`ConfigMapperLanguageException`).
    #[must_use]
    pub fn langcode(&self) -> Option<String> {
        let mut codes = self.names.iter().map(|n| self.langcode_of(n));
        let first = codes.next().unwrap_or_else(|| "en".to_owned());
        codes.all(|c| c == first).then_some(first)
    }

    /// `getLangcodeFromConfig()`: the `langcode` of the object, `en` without
    /// one.
    #[must_use]
    pub fn langcode_of(&self, name: &str) -> String {
        self.data
            .get(name)
            .and_then(|c| c.get("langcode"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("en")
            .to_owned()
    }

    /// `hasTranslatable()`: one of the names has a translatable element
    /// (`ConfigMapperManager::findTranslatable()`).
    #[must_use]
    pub fn has_translatable(&self, schema: &SchemaRegistry) -> bool {
        self.names.iter().any(|n| {
            let data = self.data.get(n).cloned().unwrap_or_default();
            TypedConfig::create_from_name_and_data(schema, n, &Value::Array(data))
                .is_ok_and(|tree| find_translatable(&tree, tree.root()))
        })
    }
}

fn find_translatable(tree: &TypedConfig, id: NodeId) -> bool {
    let node = tree.node(id);
    if node.class.is_array_element() {
        return node.children.iter().any(|c| find_translatable(tree, *c));
    }
    matches!(node.definition.get("translatable"), Some(Value::Bool(true)))
        || matches!(node.definition.get("translatable"), Some(Value::Int(1)))
}

/// The bundle parameter of the field routes of an entity type
/// (`getBundleEntityType() ?: 'bundle'`) and the bundle config prefix
/// with its label key.
pub fn bundle_info(entity_type: &str) -> (&'static str, Option<(&'static str, &'static str)>) {
    match entity_type {
        "node" => ("node_type", Some(("node.type.", "name"))),
        "taxonomy_term" => (
            "taxonomy_vocabulary",
            Some(("taxonomy.vocabulary.", "name")),
        ),
        "block_content" => ("block_content_type", Some(("block_content.type.", "label"))),
        "media" => ("media_type", Some(("media.type.", "label"))),
        "comment" => ("comment_type", Some(("comment.type.", "label"))),
        _ => ("bundle", None),
    }
}

/// `ConfigEntityType::getConfigPrefix()` of a mapper's entity type.
fn config_prefix(entity_type: &str) -> Result<String, PageError> {
    rupal_config::entity::core_config_entity_type(entity_type)
        .and_then(|t| t.config_prefix().ok())
        .ok_or_else(|| {
            PageError::NotImplemented(format!(
                "config_translation: the config prefix of entity type {entity_type}"
            ))
        })
}

/// `EntityInterface::label()` of a config entity's data.
#[must_use]
pub fn entity_label(entity_type: &str, data: &PhpArray) -> String {
    let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_owned();
    match entity_type {
        // Block::label(): the label setting, else the plugin's admin label.
        "block" => {
            let label = text(
                data.get("settings")
                    .and_then(Value::as_array)
                    .and_then(|s| s.get("label")),
            );
            if label.is_empty() {
                text(data.get("id"))
            } else {
                label
            }
        }
        _ => {
            let key = rupal_config::entity::core_config_entity_type(entity_type)
                .and_then(|t| t.key("label").map(str::to_owned))
                .unwrap_or_else(|| "label".to_owned());
            text(data.get(key.as_str()))
        }
    }
}

/// The config object name of a config entity (`<prefix>.<id>`).
///
/// # Errors
///
/// [`PageError::NotImplemented`] for an entity type without a known prefix.
pub fn entity_config_name(entity_type: &str, id: &str) -> Result<String, PageError> {
    Ok(format!("{}.{id}", config_prefix(entity_type)?))
}

async fn read(
    conn: &rupal_database::Connection,
    name: &str,
) -> Result<Option<PhpArray>, PageError> {
    Ok(
        match DatabaseStorage::new(conn)
            .read("", name)
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?
        {
            Some(Value::Array(a)) => Some(a),
            Some(_) => Some(PhpArray::new()),
            None => None,
        },
    )
}

/// The mapper of the current route (`plugin_id` default):
/// [`PageError::NotFound`] for an unknown mapper or a missing entity.
///
/// # Errors
///
/// A database error; not found.
pub async fn active_mapper(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
) -> Result<ActiveMapper, PageError> {
    let id = ctx.request.route_default("plugin_id").unwrap_or_default();
    let mut base_params = PhpArray::new();
    for (k, v) in &ctx.request.raw_parameters {
        if k != "langcode" {
            base_params.insert(k.as_str(), Value::str(v));
        }
    }
    let (kind, title, base_route_name, names) = if let Some(m) = mapper(id) {
        base_params = PhpArray::new();
        (
            MapperKind::Names(m),
            rupal_form::php::t(m.title, &[]),
            m.base_route_name.to_owned(),
            m.names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>(),
        )
    } else if let Some(def) = config_entity_mapper(id) {
        let entity_id = ctx
            .request
            .raw_parameter(def.entity_type)
            .ok_or(PageError::NotFound)?;
        let name = entity_config_name(def.entity_type, entity_id)?;
        let data = read(conn, &name).await?.ok_or(PageError::NotFound)?;
        let mut names = vec![name];
        // ConfigFieldMapper::setEntity(): the field storage too.
        if let Some(base) = def.base_entity_type {
            let text = |k: &str| data.get(k).and_then(Value::as_str).unwrap_or_default();
            // getBaseRouteParameters(): the bundle parameter (`bundle` of a
            // type without bundle entity type: a query parameter where the
            // route has no such variable).
            let (bundle_key, _) = bundle_info(base);
            if base_params.get(bundle_key).is_none() {
                base_params.insert(bundle_key, Value::str(text("bundle")));
            }
            names.push(format!(
                "field.storage.{}.{}",
                text("entity_type"),
                text("field_name")
            ));
        }
        let title = format!(
            "{} {}",
            entity_label(def.entity_type, &data),
            def.singular_label
        );
        (
            MapperKind::Entity(def),
            Value::str(&title),
            def.base_route_name(),
            names,
        )
    } else {
        return Err(PageError::NotFound);
    };
    let mut data = BTreeMap::new();
    for n in &names {
        data.insert(n.clone(), read(conn, n).await?.unwrap_or_default());
    }
    Ok(ActiveMapper {
        plugin_id: id.to_owned(),
        kind,
        title,
        base_route_name,
        base_params,
        names,
        data,
    })
}
