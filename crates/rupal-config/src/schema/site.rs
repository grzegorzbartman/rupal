//! [`ValidationServices`] for a site that Rupal reads without PHP: the config
//! names of the active storage, `core.extension` and the Drupal source tree.
//!
//! Gaps (reported as unsupported constraints, not as violations): plugin
//! managers (Rupal has no plugin registries yet) and `Choice` callbacks other
//! than `LanguageReference::getAllValidLangcodes`. Bundles are read from the
//! bundle config entities of core (`node.type.*`, ...).

use std::path::PathBuf;

use rupal_php_compat::Value;

use super::validate::ValidationServices;

/// `LanguageManager::getStandardLanguageList()` keys (Drupal 12.0.0-rc1).
const STANDARD_LANGCODES: &[&str] = &[
    "af",
    "am",
    "ar",
    "ast",
    "az",
    "be",
    "bg",
    "bn",
    "bo",
    "br",
    "bs",
    "ca",
    "cs",
    "cy",
    "da",
    "de",
    "dz",
    "el",
    "en",
    "en-gb",
    "en-x-simple",
    "eo",
    "es",
    "et",
    "eu",
    "fa",
    "fi",
    "fil",
    "fo",
    "fr",
    "fy",
    "ga",
    "gd",
    "gl",
    "gsw-berne",
    "gu",
    "haw",
    "he",
    "hi",
    "hr",
    "ht",
    "hu",
    "hy",
    "id",
    "is",
    "it",
    "ja",
    "jv",
    "ka",
    "kk",
    "km",
    "kn",
    "ko",
    "ku",
    "ky",
    "lo",
    "lt",
    "lv",
    "mg",
    "mk",
    "ml",
    "mn",
    "mr",
    "ms",
    "mt",
    "my",
    "ne",
    "nl",
    "nb",
    "nn",
    "oc",
    "or",
    "os",
    "pa",
    "pl",
    "prs",
    "ps",
    "pt",
    "pt-pt",
    "pt-br",
    "rhg",
    "rm-rumgr",
    "ro",
    "ru",
    "rw",
    "sco",
    "se",
    "si",
    "sk",
    "sl",
    "sq",
    "sr",
    "sv",
    "sw",
    "ta",
    "ta-lk",
    "te",
    "th",
    "tr",
    "tyv",
    "ug",
    "uk",
    "ur",
    "vi",
    "xx-lolspeak",
    "zh-hans",
    "zh-hant",
];

/// Config entity types of core: (entity type ID, config prefix).
const CONFIG_ENTITY_PREFIXES: &[(&str, &str)] = &[
    ("action", "system.action"),
    ("base_field_override", "core.base_field_override"),
    ("block", "block.block"),
    ("block_content_type", "block_content.type"),
    ("comment_type", "comment.type"),
    ("configurable_language", "language.entity"),
    ("contact_form", "contact.form"),
    ("date_format", "core.date_format"),
    ("design_token", "core.design_token"),
    ("editor", "editor.editor"),
    ("entity_form_display", "core.entity_form_display"),
    ("entity_form_mode", "core.entity_form_mode"),
    ("entity_view_display", "core.entity_view_display"),
    ("entity_view_mode", "core.entity_view_mode"),
    ("field_config", "field.field"),
    ("field_storage_config", "field.storage"),
    ("filter_format", "filter.format"),
    ("image_style", "image.style"),
    ("language_content_settings", "language.content_settings"),
    ("media_type", "media.type"),
    ("menu", "system.menu"),
    ("node_type", "node.type"),
    ("responsive_image_style", "responsive_image.styles"),
    ("rest_resource_config", "rest.resource"),
    ("search_page", "search.page"),
    ("shortcut_set", "shortcut.set"),
    ("taxonomy_vocabulary", "taxonomy.vocabulary"),
    ("user_role", "user.role"),
    ("view", "views.view"),
    ("workflow", "workflows.workflow"),
    ("navigation_block", "navigation.block"),
    ("workspace", "workspaces.workspace"),
];

/// Content entity types with bundle config entities: (entity type, prefix).
const BUNDLE_PREFIXES: &[(&str, &str)] = &[
    ("node", "node.type."),
    ("taxonomy_term", "taxonomy.vocabulary."),
    ("block_content", "block_content.type."),
    ("media", "media.type."),
    ("comment", "comment.type."),
    ("contact_message", "contact.form."),
    ("shortcut", "shortcut.set."),
];

/// `ThemeExtensionList::$defaults['regions']`: the regions of a theme whose
/// info file has no `regions` key (stark), in PHP's order, with their
/// labels. `ExtensionList::createExtensionInfo()` sets the default when the
/// key is missing. The one copy of this list (rupal-page and the block
/// module use it).
pub const THEME_DEFAULT_REGIONS: [(&str, &str); 12] = [
    ("sidebar_first", "Left sidebar"),
    ("sidebar_second", "Right sidebar"),
    ("content", "Content"),
    ("header", "Header"),
    ("primary_menu", "Primary menu"),
    ("secondary_menu", "Secondary menu"),
    ("footer", "Footer"),
    ("highlighted", "Highlighted"),
    ("help", "Help"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
    ("breadcrumb", "Breadcrumb"),
];

/// Validation services from the active config and the Drupal source.
#[derive(Debug, Clone, Default)]
pub struct SiteServices {
    /// All config names of the active storage.
    pub config_names: Vec<String>,
    /// Installed modules (`core.extension:module`).
    pub modules: Vec<String>,
    /// Installed themes (`core.extension:theme`).
    pub themes: Vec<String>,
    /// The install profile.
    pub profile: Option<String>,
    /// The site root: `FileExists` paths start there (PHP: the working
    /// directory, the Drupal root); `None`: unknown.
    pub site_root: Option<PathBuf>,
    /// Config objects that constraints load by name (`FilterFormat::load()`
    /// of ckeditor5's constraints). A name of [`Self::config_names`] that is
    /// not here is unknown: the constraint is not checked.
    pub config_objects: std::collections::BTreeMap<String, rupal_php_compat::PhpArray>,
}

impl SiteServices {
    /// The declared extension `name` of `extension_type`.
    fn declared(extension_type: &str, name: &str) -> Option<&'static rupal_extension::Extension> {
        let kind = match extension_type {
            "module" => rupal_extension::ExtensionKind::Module,
            "theme" => rupal_extension::ExtensionKind::Theme,
            "profile" => rupal_extension::ExtensionKind::Profile,
            _ => return None,
        };
        rupal_extension::find(name).filter(|e| e.kind == kind)
    }
}

impl ValidationServices for SiteServices {
    fn has_plugin_manager(&self, _manager: &str) -> bool {
        false
    }

    fn plugin_exists(&self, _manager: &str, _plugin_id: &str) -> bool {
        false
    }

    fn fallback_plugin_id(&self, _manager: &str, _plugin_id: &str) -> Option<String> {
        None
    }

    fn plugin_implements(&self, _manager: &str, _plugin_id: &str, _interface: &str) -> bool {
        false
    }

    fn config_names(&self, prefix: &str) -> Vec<String> {
        self.config_names
            .iter()
            .filter(|n| n.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn module_exists(&self, name: &str) -> bool {
        self.modules.iter().any(|m| m == name)
    }

    fn config_data(&self, name: &str) -> Option<Option<rupal_php_compat::PhpArray>> {
        if !self.config_names.iter().any(|n| n == name) {
            return Some(None);
        }
        self.config_objects.get(name).cloned().map(Some)
    }

    fn module_list(&self) -> Option<Vec<String>> {
        Some(self.modules.clone())
    }

    fn theme_exists(&self, name: &str) -> bool {
        self.themes.iter().any(|m| m == name)
    }

    fn extension_available(&self, extension_type: &str, name: &str) -> bool {
        // Rupal's own themes are Rust definitions of rupal-template.
        (extension_type == "theme" && rupal_template::is_rupal_theme(name))
            || Self::declared(extension_type, name).is_some()
    }

    fn install_profile(&self) -> Option<String> {
        self.profile.clone()
    }

    fn bundles(&self, entity_type_id: &str) -> Vec<String> {
        match BUNDLE_PREFIXES.iter().find(|(t, _)| *t == entity_type_id) {
            Some((_, prefix)) => self
                .config_names(prefix)
                .into_iter()
                .map(|n| n[prefix.len()..].to_string())
                .collect(),
            // An entity type without bundle entities has one bundle: its ID.
            None => vec![entity_type_id.to_string()],
        }
    }

    fn choices(&self, callback: &str) -> Option<Vec<Value>> {
        if callback
            != "Drupal\\Core\\TypedData\\Plugin\\DataType\\LanguageReference::getAllValidLangcodes"
        {
            return None;
        }
        let mut list: Vec<String> = STANDARD_LANGCODES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        // The configured languages (the language module), then the special
        // codes that PHP always adds: `LANGCODE_NOT_APPLICABLE`,
        // `LANGCODE_SITE_DEFAULT`, `LANGCODE_DEFAULT`, `LANGCODE_SYSTEM` and
        // `LANGCODE_NOT_SPECIFIED` (demo_umami's `language.negotiation`
        // stores `selected_langcode: site_default`).
        let configured = self
            .config_names("language.entity.")
            .into_iter()
            .map(|name| name["language.entity.".len()..].to_string());
        let special = ["zxx", "site_default", "x-default", "system", "und"].map(String::from);
        for code in configured.chain(special) {
            if !list.contains(&code) {
                list.push(code);
            }
        }
        Some(list.into_iter().map(|s| Value::str(&s)).collect())
    }

    fn config_entity_type_id_by_name(&self, name: &str) -> Option<String> {
        CONFIG_ENTITY_PREFIXES
            .iter()
            .find(|(_, prefix)| {
                name.strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
            .map(|(id, _)| (*id).to_string())
    }

    fn file_exists(&self, path: &str) -> Option<bool> {
        // A path of a Drupal file (`image.settings:preview_image` names
        // `core/modules/image/sample.png`): Rupal has no Drupal files, so it is unknown, not missing. With the
        // `drupal-themes` feature the site root may be a Drupal docroot.
        #[cfg(not(feature = "drupal-themes"))]
        if path.starts_with("core/") {
            return None;
        }
        let root = self.site_root.as_ref().filter(|r| r.is_dir())?;
        Some(root.join(path).is_file())
    }

    fn theme_regions(&self, theme: &str) -> Option<Vec<String>> {
        if let Some(t) = rupal_template::theme(theme) {
            let mut regions: Vec<String> = t.regions.iter().map(|(k, _)| (*k).to_owned()).collect();
            for hidden in ["page_top", "page_bottom"] {
                if !regions.iter().any(|r| r == hidden) {
                    regions.push(hidden.to_owned());
                }
            }
            return Some(regions);
        }
        // A theme without `regions` (stark) gets the defaults.
        let info = Value::Array(Self::declared("theme", theme)?.info_array());
        let mut regions: Vec<String> = info
            .get("regions")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect()
            })
            .unwrap_or_else(|| {
                THEME_DEFAULT_REGIONS
                    .iter()
                    .map(|(k, _)| (*k).to_owned())
                    .collect()
            });
        // ThemeExtensionList adds the hidden page_top and page_bottom regions.
        for hidden in ["page_top", "page_bottom"] {
            if !regions.iter().any(|r| r == hidden) {
                regions.push(hidden.to_string());
            }
        }
        Some(regions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGCODES: &str =
        "Drupal\\Core\\TypedData\\Plugin\\DataType\\LanguageReference::getAllValidLangcodes";

    fn services(config_names: &[&str]) -> SiteServices {
        SiteServices {
            config_names: config_names.iter().map(|s| (*s).to_string()).collect(),
            modules: Vec::new(),
            themes: Vec::new(),
            profile: None,
            site_root: None,
            config_objects: Default::default(),
        }
    }

    #[test]
    fn valid_langcodes_include_the_special_codes_with_and_without_language() {
        for names in [
            &[][..],
            &[
                "language.entity.en",
                "language.entity.es",
                "language.entity.und",
            ][..],
        ] {
            let list = services(names).choices(LANGCODES).unwrap_or_default();
            for code in ["en", "zxx", "site_default", "x-default", "system", "und"] {
                assert!(
                    list.contains(&Value::str(code)),
                    "{code} missing for {names:?}"
                );
            }
            let und = list.iter().filter(|v| **v == Value::str("und")).count();
            assert_eq!(und, 1, "no duplicates");
        }
        assert!(services(&[]).choices("Other::callback").is_none());
    }

    #[test]
    fn file_exists_is_unknown_without_a_drupal_root() {
        let services = SiteServices {
            config_names: Vec::new(),
            modules: Vec::new(),
            themes: Vec::new(),
            profile: None,
            site_root: Some(PathBuf::from("/nonexistent-rupal-test-root")),
            config_objects: Default::default(),
        };
        assert_eq!(services.file_exists("core/modules/image/sample.png"), None);
        let here = SiteServices {
            site_root: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR"))),
            ..services
        };
        // Without the feature a Drupal path is never checked.
        #[cfg(not(feature = "drupal-themes"))]
        assert_eq!(here.file_exists("core/lib/Drupal.php"), None);
        assert_eq!(here.file_exists("src/lib.rs"), Some(true));
        assert_eq!(here.file_exists("src/missing.rs"), Some(false));
    }
}
