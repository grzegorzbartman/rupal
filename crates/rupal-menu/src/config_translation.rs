//! The config entity mappers of config_translation
//! (`ConfigTranslationHooks::configTranslationInfo()`): one
//! `ConfigEntityMapper` per config entity type with an `edit-form` link
//! template and one `ConfigFieldMapper` per content entity type with a
//! `field_ui_base_route` (Drupal 12.0.0-rc1 core). Shared by the local task
//! deriver (`ConfigTranslationLocalTasks`, the "Translate <type>" tabs) and
//! the routes of rupal-module-config-translation.

/// A config entity or field mapper definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigEntityMapperDef {
    /// The plugin ID: the entity type ID, or `<entity type>_fields`.
    pub id: &'static str,
    /// The config entity type (`field_config` for a field mapper).
    pub entity_type: &'static str,
    /// `base_entity_type` of a field mapper (`None`: an entity mapper).
    pub base_entity_type: Option<&'static str>,
    /// The entity type's label (`getLabel()`): of the config entity type, or
    /// of the base entity type of a field mapper.
    pub label: &'static str,
    /// `getSingularLabel()` of the config entity type (the definition's
    /// `title`; empty for a field mapper).
    pub singular_label: &'static str,
    /// The modules that must be enabled: the provider, the module that adds
    /// the `edit-form` link template, and field_ui for a field mapper.
    pub modules: &'static [&'static str],
}

impl ConfigEntityMapperDef {
    /// `getBaseRouteName()`.
    #[must_use]
    pub fn base_route_name(&self) -> String {
        match self.base_entity_type {
            Some(t) => format!("entity.field_config.{t}_field_edit_form"),
            None => format!("entity.{}.edit_form", self.entity_type),
        }
    }

    /// `getOverviewRouteName()`.
    #[must_use]
    pub fn overview_route_name(&self) -> String {
        match self.base_entity_type {
            Some(t) => format!("entity.field_config.config_translation_overview.{t}"),
            None => format!("entity.{}.config_translation_overview", self.entity_type),
        }
    }

    /// `getTypeLabel()`: the entity type label, `@label fields` for a field
    /// mapper (untranslated).
    #[must_use]
    pub fn type_label(&self) -> String {
        match self.base_entity_type {
            Some(_) => format!("{} fields", self.label),
            None => self.label.to_owned(),
        }
    }

    /// `ConfigTranslationLocalTask::getTitle()`: `Translate @type_name`
    /// with the lower-case type label.
    #[must_use]
    pub fn tab_title(&self) -> String {
        format!("Translate {}", self.type_label().to_lowercase())
    }

    /// Whether the mapper exists with these enabled modules.
    pub fn enabled(&self, module_exists: impl Fn(&str) -> bool) -> bool {
        self.modules.iter().all(|m| module_exists(m))
    }
}

const fn entity(
    id: &'static str,
    label: &'static str,
    singular_label: &'static str,
    modules: &'static [&'static str],
) -> ConfigEntityMapperDef {
    ConfigEntityMapperDef {
        id,
        entity_type: id,
        base_entity_type: None,
        label,
        singular_label,
        modules,
    }
}

const fn fields(
    id: &'static str,
    base: &'static str,
    label: &'static str,
    modules: &'static [&'static str],
) -> ConfigEntityMapperDef {
    ConfigEntityMapperDef {
        id,
        entity_type: "field_config",
        base_entity_type: Some(base),
        label,
        singular_label: "",
        modules,
    }
}

/// The mappers of `configTranslationInfo()`: the field mappers (with
/// field_ui), then the config entity mappers.
pub const CONFIG_ENTITY_MAPPERS: &[ConfigEntityMapperDef] = &[
    fields("node_fields", "node", "Content", &["node", "field_ui"]),
    fields("user_fields", "user", "User", &["user", "field_ui"]),
    fields(
        "block_content_fields",
        "block_content",
        "Content block",
        &["block_content", "field_ui"],
    ),
    fields("media_fields", "media", "Media", &["media", "field_ui"]),
    fields(
        "taxonomy_term_fields",
        "taxonomy_term",
        "Taxonomy term",
        &["taxonomy", "field_ui"],
    ),
    fields(
        "comment_fields",
        "comment",
        "Comment",
        &["comment", "field_ui"],
    ),
    entity("block", "Block", "block", &["block"]),
    entity(
        "block_content_type",
        "Block type",
        "block type",
        &["block_content"],
    ),
    entity("comment_type", "Comment type", "comment type", &["comment"]),
    entity(
        "configurable_language",
        "Language",
        "language",
        &["language"],
    ),
    entity("date_format", "Date format", "date format", &["system"]),
    entity("entity_form_mode", "Form mode", "form mode", &["field_ui"]),
    entity("entity_view_mode", "View mode", "view mode", &["field_ui"]),
    entity("filter_format", "Text format", "text format", &["filter"]),
    entity("image_style", "Image style", "image style", &["image"]),
    entity("media_type", "Media type", "media type", &["media"]),
    entity("menu", "Menu", "menu", &["system", "menu_ui"]),
    entity("node_type", "Content type", "content type", &["node"]),
    entity(
        "responsive_image_style",
        "Responsive image style",
        "responsive image style",
        &["responsive_image"],
    ),
    entity(
        "taxonomy_vocabulary",
        "Taxonomy vocabulary",
        "vocabulary",
        &["taxonomy"],
    ),
    entity("user_role", "Role", "role", &["user"]),
    entity("view", "View", "view", &["views", "views_ui"]),
    entity("workflow", "Workflow", "workflow", &["workflows"]),
];

/// The mapper of a plugin ID.
#[must_use]
pub fn config_entity_mapper(id: &str) -> Option<&'static ConfigEntityMapperDef> {
    CONFIG_ENTITY_MAPPERS.iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_titles() {
        let node_type = config_entity_mapper("node_type").unwrap();
        assert_eq!(node_type.base_route_name(), "entity.node_type.edit_form");
        assert_eq!(
            node_type.overview_route_name(),
            "entity.node_type.config_translation_overview"
        );
        assert_eq!(node_type.tab_title(), "Translate content type");
        let fields = config_entity_mapper("node_fields").unwrap();
        assert_eq!(
            fields.base_route_name(),
            "entity.field_config.node_field_edit_form"
        );
        assert_eq!(
            fields.overview_route_name(),
            "entity.field_config.config_translation_overview.node"
        );
        assert_eq!(fields.tab_title(), "Translate content fields");
        assert!(node_type.enabled(|m| m == "node"));
        assert!(!fields.enabled(|m| m == "node"));
    }
}
