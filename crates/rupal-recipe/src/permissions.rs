//! `PermissionHandler::getPermissions()` as `Role::calculateDependencies()`
//! reads it: each permission's provider and dependencies, from the
//! declared permissions of the installed modules and the permission
//! callbacks of node, media, taxonomy, block_content, filter, field_ui,
//! content_moderation and layout_builder. The callbacks of
//! content_translation and rest are not ported: with those modules
//! installed, their generated permissions are unknown here.

use indexmap::IndexMap;
use rupal_config::DatabaseStorage;
use rupal_database::Connection;
use rupal_installer::extension::ExtensionList;
use rupal_php_compat::{PhpArray, Value};

use crate::Result;

/// One permission as the role needs it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PermissionDef {
    /// The module that provides it.
    pub provider: String,
    /// `dependencies` (`config` → names, `module` → names).
    pub dependencies: Vec<(String, Vec<String>)>,
}

/// The modules whose permission callbacks are not ported.
pub const UNPORTED_CALLBACKS: [&str; 2] = ["content_translation", "rest"];

/// The content entity types with a `field_ui_base_route`, and their
/// provider.
const FIELD_UI_TYPES: [(&str, &str); 7] = [
    ("block_content", "block_content"),
    ("comment", "comment"),
    ("contact_message", "contact"),
    ("media", "media"),
    ("node", "node"),
    ("taxonomy_term", "taxonomy"),
    ("user", "user"),
];

async fn config_ids(
    storage: &DatabaseStorage<'_>,
    prefix: &str,
) -> Result<Vec<(String, PhpArray)>> {
    let mut out = Vec::new();
    for name in storage.list_all("", prefix).await? {
        if let Some(Value::Array(a)) = storage.read("", &name).await? {
            out.push((name, a));
        }
    }
    Ok(out)
}

fn bundle_permissions(
    out: &mut IndexMap<String, PermissionDef>,
    provider: &str,
    bundles: &[(String, PhpArray)],
    prefix: &str,
    templates: &[&str],
) {
    for (name, _) in bundles {
        let id = &name[prefix.len()..];
        for t in templates {
            let perm = t.replace("{}", id);
            // `$permissions += ...`: the first definition wins.
            out.entry(perm).or_insert_with(|| PermissionDef {
                provider: provider.to_owned(),
                dependencies: vec![("config".into(), vec![name.clone()])],
            });
        }
    }
}

/// All permissions of the site of `conn`.
///
/// # Errors
///
/// A database error.
pub async fn permissions(
    conn: &Connection,
    extensions: &ExtensionList,
    modules: &[String],
) -> Result<IndexMap<String, PermissionDef>> {
    let storage = DatabaseStorage::without_caches(conn);
    let mut out: IndexMap<String, PermissionDef> = IndexMap::new();
    for m in modules {
        if extensions.get(m).is_none() {
            continue;
        }
        // The static permissions are declared; no
        // core permission file has `dependencies`.
        for p in rupal_extension::find(m).map_or(&[][..], |e| e.permissions) {
            out.insert(
                p.name.to_owned(),
                PermissionDef {
                    provider: m.clone(),
                    dependencies: Vec::new(),
                },
            );
        }
        match m.as_str() {
            "node" => {
                let types = config_ids(&storage, "node.type.").await?;
                bundle_permissions(
                    &mut out,
                    "node",
                    &types,
                    "node.type.",
                    &[
                        "create {} content",
                        "edit own {} content",
                        "edit any {} content",
                        "delete own {} content",
                        "delete any {} content",
                        "view {} revisions",
                        "revert {} revisions",
                        "delete {} revisions",
                    ],
                );
            }
            "media" => {
                let types = config_ids(&storage, "media.type.").await?;
                bundle_permissions(
                    &mut out,
                    "media",
                    &types,
                    "media.type.",
                    &[
                        "create {} media",
                        "edit own {} media",
                        "edit any {} media",
                        "delete own {} media",
                        "delete any {} media",
                        "view any {} media revisions",
                        "revert any {} media revisions",
                        "delete any {} media revisions",
                    ],
                );
            }
            "taxonomy" => {
                let v = config_ids(&storage, "taxonomy.vocabulary.").await?;
                bundle_permissions(
                    &mut out,
                    "taxonomy",
                    &v,
                    "taxonomy.vocabulary.",
                    &[
                        "create terms in {}",
                        "delete terms in {}",
                        "edit terms in {}",
                        "view term revisions in {}",
                        "revert term revisions in {}",
                        "delete term revisions in {}",
                    ],
                );
            }
            "block_content" => {
                let t = config_ids(&storage, "block_content.type.").await?;
                bundle_permissions(
                    &mut out,
                    "block_content",
                    &t,
                    "block_content.type.",
                    &[
                        "create {} block content",
                        "edit any {} block content",
                        "delete any {} block content",
                        "view any {} block content history",
                        "revert any {} block content revisions",
                        "delete any {} block content revisions",
                    ],
                );
            }
            "filter" => {
                let fallback = match storage.read("", "filter.settings").await? {
                    Some(Value::Array(a)) => a
                        .get("fallback_format")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    _ => String::new(),
                };
                for (name, data) in config_ids(&storage, "filter.format.").await? {
                    let id = &name["filter.format.".len()..];
                    if id == fallback || !matches!(data.get("status"), Some(Value::Bool(true))) {
                        continue;
                    }
                    out.insert(
                        format!("use text format {id}"),
                        PermissionDef {
                            provider: "filter".into(),
                            dependencies: vec![("config".into(), vec![name.clone()])],
                        },
                    );
                }
            }
            "content_moderation" => {
                for (name, data) in config_ids(&storage, "workflows.workflow.").await? {
                    if data.get("type").and_then(Value::as_str) != Some("content_moderation") {
                        continue;
                    }
                    let id = &name["workflows.workflow.".len()..];
                    let transitions = data
                        .get("type_settings")
                        .and_then(Value::as_array)
                        .and_then(|s| s.get("transitions"))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    for (t, _) in transitions.iter() {
                        out.insert(
                            format!(
                                "use {id} transition {}",
                                rupal_installer::config::key_text(t)
                            ),
                            PermissionDef {
                                provider: "content_moderation".into(),
                                dependencies: vec![("config".into(), vec![name.clone()])],
                            },
                        );
                    }
                }
            }
            "field_ui" => {
                for (entity_type, provider) in FIELD_UI_TYPES {
                    if !modules.iter().any(|x| x == provider) {
                        continue;
                    }
                    for p in ["fields", "form display", "display"] {
                        out.insert(
                            format!("administer {entity_type} {p}"),
                            PermissionDef {
                                provider: "field_ui".into(),
                                dependencies: vec![("module".into(), vec![provider.to_owned()])],
                            },
                        );
                    }
                }
            }
            "layout_builder" => {
                // LayoutBuilderOverridesPermissions::permissions(): the view
                // displays with `allow_custom` (loadByProperties(), ID order).
                for (name, data) in config_ids(&storage, "core.entity_view_display.").await? {
                    let allow = data
                        .get("third_party_settings")
                        .and_then(|t| t.get("layout_builder"))
                        .and_then(|l| l.get("allow_custom"));
                    if !matches!(allow, Some(Value::Bool(true) | Value::Int(1))) {
                        continue;
                    }
                    let text = |k: &str| data.get(k).and_then(Value::as_str).unwrap_or_default();
                    let (entity_type, bundle) = (text("targetEntityType"), text("bundle"));
                    for kind in ["all", "editable"] {
                        out.entry(format!(
                            "configure {kind} {bundle} {entity_type} layout overrides"
                        ))
                        .or_insert_with(|| PermissionDef {
                            provider: "layout_builder".into(),
                            dependencies: vec![("config".into(), vec![name.clone()])],
                        });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LayoutBuilderOverridesPermissions::permissions()`: one pair for each
    /// view display with overrides; none on a fresh standard site, where
    /// `standard` grants the path module's `administer url aliases` that
    /// PHP drops as non-existent (it failed as "not ported" before).
    #[tokio::test]
    async fn layout_builder_override_permissions() {
        let conn = Connection::connect("sqlite::memory:", Default::default())
            .await
            .unwrap();
        let none = rupal_database::args![];
        conn.query(
            "CREATE TABLE {config} (collection TEXT, name TEXT, data BLOB)",
            &none,
        )
        .await
        .unwrap();
        let modules = vec!["layout_builder".to_owned()];
        let ext = ExtensionList::declared();
        let defs = permissions(&conn, &ext, &modules).await.unwrap();
        assert!(defs.contains_key("configure any layout"));
        assert!(!defs.keys().any(|k| k.ends_with("layout overrides")));
        let display = r#"a:4:{s:16:"targetEntityType";s:4:"node";s:6:"bundle";s:7:"article";s:4:"mode";s:7:"default";s:20:"third_party_settings";a:1:{s:14:"layout_builder";a:2:{s:7:"enabled";b:1;s:12:"allow_custom";b:1;}}}"#;
        conn.query(
            "INSERT INTO {config} (collection, name, data) VALUES ('', 'core.entity_view_display.node.article.default', :d)",
            &rupal_database::args![":d" => display],
        )
        .await
        .unwrap();
        let defs = permissions(&conn, &ext, &modules).await.unwrap();
        let def = &defs["configure editable article node layout overrides"];
        assert_eq!(def.provider, "layout_builder");
        assert_eq!(
            def.dependencies,
            [(
                "config".to_owned(),
                vec!["core.entity_view_display.node.article.default".to_owned()]
            )]
        );
        assert!(defs.contains_key("configure all article node layout overrides"));
        assert!(!UNPORTED_CALLBACKS.contains(&"layout_builder"));
    }
}
