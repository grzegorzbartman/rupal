//! Section storage: `SectionStorageManager::findByContext()` with the two
//! core plugins, `overrides` (weight -20: the `layout_builder__layout`
//! field of the entity, PHP-serialized `Section` objects) and `defaults`
//! (`third_party_settings.layout_builder.sections` of the entity view
//! display).

use rupal_database::Value as DbValue;
use rupal_entity::save::ContentEntity;
use rupal_php_compat::{PhpArray, Value};

use crate::section::{Section, SectionError, sections_from_config};

/// The override field (`OverridesSectionStorage::FIELD_NAME`).
pub const FIELD_NAME: &str = "layout_builder__layout";

/// Which storage holds the sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    /// `overrides`: the entity's own layout.
    Overrides,
    /// `defaults`: the layout of the entity view display.
    Defaults,
}

/// The sections found for an entity, with the cache tags of the decision.
#[derive(Debug, Clone)]
pub struct SectionList {
    /// The storage plugin.
    pub kind: StorageKind,
    /// The sections.
    pub sections: Vec<Section>,
    /// The cache tags (`$cacheability` of `findByContext()`).
    pub cache_tags: Vec<String>,
}

fn layout_builder_setting<'a>(display: &'a PhpArray, key: &str) -> Option<&'a Value> {
    match display.get("third_party_settings")? {
        Value::Array(t) => match t.get("layout_builder")? {
            Value::Array(lb) => lb.get(key),
            _ => None,
        },
        _ => None,
    }
}

/// `isLayoutBuilderEnabled()` of a display.
pub fn is_enabled(display: &PhpArray) -> bool {
    layout_builder_setting(display, "enabled").is_some_and(rupal_typed_data::php::to_bool)
}

/// `isOverridable()` of a display (`allow_custom`).
pub fn is_overridable(display: &PhpArray) -> bool {
    is_enabled(display)
        && layout_builder_setting(display, "allow_custom")
            .is_some_and(rupal_typed_data::php::to_bool)
}

/// The default sections of a display.
///
/// # Errors
///
/// A section of the wrong shape.
pub fn default_sections(display: &PhpArray) -> Result<Vec<Section>, SectionError> {
    sections_from_config(layout_builder_setting(display, "sections"))
}

/// The override sections of an entity (the field items in delta order).
///
/// # Errors
///
/// Invalid serialized data (or a class outside the allowlist).
pub fn override_sections(entity: &ContentEntity) -> Result<Vec<Section>, SectionError> {
    let mut out = Vec::new();
    for item in entity.get(FIELD_NAME) {
        let Some((_, v)) = item.iter().find(|(k, _)| k == "section") else {
            continue;
        };
        let bytes = match v {
            DbValue::Bytes(b) => b.clone(),
            DbValue::Str(s) => s.as_bytes().to_vec(),
            _ => continue,
        };
        out.push(Section::unserialize(&bytes)?);
    }
    Ok(out)
}

/// `findByContext()` for an entity and its view display: the overrides
/// when the display is overridable and the entity has sections, else the
/// display's defaults.
///
/// # Errors
///
/// Invalid section data.
pub fn find(
    display: &PhpArray,
    display_config_name: &str,
    entity: &ContentEntity,
) -> Result<SectionList, SectionError> {
    let display_tag = format!("config:{display_config_name}");
    if is_overridable(display) {
        let sections = override_sections(entity)?;
        if !sections.is_empty() {
            let mut cache_tags = vec![display_tag];
            if let Some(id) = entity.id() {
                cache_tags.push(format!("{}:{id}", entity.entity_type().id));
            }
            return Ok(SectionList {
                kind: StorageKind::Overrides,
                sections,
                cache_tags,
            });
        }
    }
    Ok(SectionList {
        kind: StorageKind::Defaults,
        sections: default_sections(display)?,
        cache_tags: vec![display_tag],
    })
}
