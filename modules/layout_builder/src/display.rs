//! Saves of the Layout Builder UI: the
//! default sections of a node view display
//! (`DefaultsSectionStorage::save()`, with
//! `LayoutBuilderEntityViewDisplay::calculateDependencies()`) and the
//! revert of a node's override (`removeAllSections()->save()`).

use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_field::crud::{DisplayContext, EntityDisplay};
use rupal_module_node::node_type::{bundle_config_fields, display_spec};
use rupal_page::RequestServices;
use rupal_page::blocks::Block;
use rupal_php_compat::{PhpArray, Value};

use crate::section::Section;
use crate::storage::FIELD_NAME;
use crate::tempstore::StorageRef;
use crate::ui::SectionStorage;

/// The module of a layout plugin (`getProvider()`).
pub fn layout_provider(layout_id: &str) -> &'static str {
    if layout_id == "navigation_layout" {
        "navigation"
    } else if layout_id.ends_with("_section") {
        "layout_builder"
    } else {
        "layout_discovery"
    }
}

/// `calculatePluginDependencies()` of the layouts and block plugins of
/// sections: `(type, name)` pairs.
///
/// # Errors
///
/// An unknown block plugin.
pub fn section_dependencies(
    entity_type: &str,
    bundle: &str,
    config_fields: &[(String, String)],
    sections: &[Section],
) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |kind: &str, name: &str| {
        let e = (kind.to_owned(), name.to_owned());
        if !out.contains(&e) {
            out.push(e);
        }
    };
    let snapshot = rupal_kernel::RequestContext::with(|c| std::sync::Arc::clone(&c.snapshot));
    for section in sections {
        add("module", layout_provider(&section.layout_id));
        for c in &section.components {
            let plugin = c.plugin_id();
            let base = plugin.split(':').next().unwrap_or_default();
            match base {
                "field_block" => {
                    add("module", "layout_builder");
                    let field = plugin.rsplit(':').next().unwrap_or_default();
                    if config_fields.iter().any(|(n, _)| n == field) {
                        add(
                            "config",
                            &format!("field.field.{entity_type}.{bundle}.{field}"),
                        );
                    }
                }
                "extra_field_block" | "inline_block" => add("module", "layout_builder"),
                "block_content" => {
                    add("module", "block_content");
                    if let Some(uuid) = plugin.split_once(':').map(|(_, u)| u) {
                        add("content", &format!("block_content:basic:{uuid}"));
                    }
                }
                _ => {
                    let provider = snapshot
                        .as_ref()
                        .and_then(|s| s.plugins::<Block>().get_definition(&plugin).ok())
                        .map(|d| d.definition.provider.to_string())
                        .ok_or_else(|| format!("unknown block plugin {plugin}"))?;
                    add("module", &provider);
                }
            }
        }
    }
    Ok(out)
}

/// The config schema cast of a section of a display
/// (`layout_builder.section`): `layout_plugin.settings` keys in schema
/// order (`label`, `context_mapping`, then the layout's own keys such as
/// `column_widths`), and the `label_display` of block settings as a string
/// (`block.settings.*`: the add block form submits the integer `0` of an
/// unchecked checkbox).
pub fn config_cast(section: &Section) -> Section {
    let mut s = section.clone();
    let mut settings = PhpArray::new();
    for key in ["label", "context_mapping"] {
        if let Some(v) = s.layout_settings.get(key) {
            settings.insert(key, v.clone());
        }
    }
    for (k, v) in s.layout_settings.iter() {
        if settings.get(k.clone()).is_none() {
            settings.insert(k.clone(), v.clone());
        }
    }
    s.layout_settings = settings;
    for c in &mut s.components {
        let display = match c.configuration.get("label_display") {
            Some(Value::Int(i)) => Some(Value::str(&i.to_string())),
            Some(Value::Bool(b)) => Some(Value::str(if *b { "1" } else { "" })),
            _ => None,
        };
        if let Some(v) = display {
            c.configuration.insert("label_display", v);
        }
    }
    s
}

/// `DefaultsSectionStorage::save()`: the display with the sections of the
/// storage, its dependencies recalculated.
///
/// # Errors
///
/// Config and database errors.
pub async fn save_sections(services: &RequestServices, st: &SectionStorage) -> Result<(), String> {
    let StorageRef::Defaults {
        bundle, view_mode, ..
    } = &st.sref
    else {
        return Err("not a defaults section storage".into());
    };
    let conn = &services.conn;
    let fields = bundle_config_fields(conn, bundle)
        .await
        .map_err(|e| e.to_string())?;
    let langcode = st
        .display
        .get("langcode")
        .map(rupal_form::php::to_str)
        .unwrap_or_else(|| "en".into());
    let spec = display_spec(
        DisplayContext::View,
        bundle,
        view_mode,
        fields.clone(),
        &langcode,
    );
    let mut display = EntityDisplay::load(conn, spec)
        .await
        .map_err(|e| e.to_string())?;
    // EntityDisplayBase::init() of PHP hides the layout field of an
    // overridable display (it also hides `langcode`, which preSave() drops
    // again: not display-configurable).
    if fields.iter().any(|(n, _)| n == FIELD_NAME)
        && display.component(FIELD_NAME).is_none()
        && display.hidden().get(FIELD_NAME).is_none()
    {
        display.remove_component(FIELD_NAME);
    }
    let mut list = PhpArray::new();
    for s in &st.sections {
        list.push(Value::Array(config_cast(s).to_array()));
    }
    display.set_third_party_setting("layout_builder", "sections", Value::Array(list));
    for (kind, name) in section_dependencies("node", bundle, &fields, &st.sections)? {
        display.add_dependency(&kind, &name);
    }
    display.save(conn).await.map_err(|e| e.to_string())
}

/// `RevertOverridesForm::submitForm()`: the node saved without sections.
///
/// # Errors
///
/// Database errors.
pub async fn revert_override(services: &RequestServices, nid: i64) -> Result<(), String> {
    let t = rupal_entity::entity_type::entity_type("node").ok_or("no node entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let mut node = storage
        .load_entity(nid)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("node {nid} vanished"))?;
    node.set(FIELD_NAME, Vec::new());
    let langcode = node.langcode();
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode: &langcode,
    };
    storage
        .save(&mut node, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    rupal_entity_form::invalidate_tags(services, &[format!("node:{nid}"), "node_list".into()])
        .await;
    Ok(())
}
