//! `ImageStyleDeleteForm` (`entity.image_style.delete_form`): "Optionally select a style before deleting %style",
//! the "Replacement style" select (`image_style_options()` without the
//! style), the configuration that the delete updates
//! (`addDependencyListsToForm()`), Delete and Cancel.
//!
//! The submit is `ConfigEntityBase::preDelete()` for the displays that use
//! the style: `EntityDisplayBase::onDependencyRemoval()` with
//! `ImageFormatter`/`ImageWidget::onDependencyRemoval()` replaces the style
//! in the component's settings (`image_style`, `preview_image_style`) by the
//! replacement; without one the component is disabled (moved to `hidden`,
//! with PHP's warning in the `system` log). Then the style is deleted, its
//! derivatives are flushed (`ImageStyle::postDelete()`), "The image style
//! %label has been deleted." is shown and logged on the `image` channel.
//!
//! A responsive image style that maps the style cannot be fixed
//! (`ResponsiveImageStyle` has no `onDependencyRemoval()`, so
//! `ConfigEntityBase::onDependencyRemoval()` answers `FALSE`): it is
//! deleted ("Configuration deletions"), also with a replacement, and the
//! components of the displays that show it (the `responsive_image`
//! formatter, `PluginSettingsBase::onDependencyRemoval()` = `FALSE`) are
//! disabled with PHP's warning. A config entity whose type registers a
//! [`config_entity::DependencyRemoval`] (a view: `View::onDependencyRemoval()`
//! removes the fields that show the style and disables the view) is updated; other configuration that depends on
//! the style answers 501.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

const COLLECTION: &str = "entity.image_style.collection";

/// The settings of a display component that name an image style.
const STYLE_SETTINGS: &[&str] = &["image_style", "preview_image_style"];

/// A display that uses the style: its config name, the entity type label
/// of the list and its label in the list.
#[derive(Debug, Clone)]
pub struct DependentDisplay {
    /// `core.entity_view_display.user.user.default`.
    pub name: String,
    /// `Entity view display` or `Entity form display`.
    pub group: &'static str,
    /// The list label (`label() ?: id()`).
    pub label: String,
}

/// `EntityDisplayBase::label()` of a view display: "<bundle label> <plural
/// label of the entity type>"; a form display has no label (its ID).
fn display_label(name: &str, data: &PhpArray, bundle_labels: &[(String, String)]) -> String {
    let id = data.get("id").map(php::to_str).unwrap_or_default();
    if name.starts_with("core.entity_form_display.") {
        return id;
    }
    let entity_type = data
        .get("targetEntityType")
        .map(php::to_str)
        .unwrap_or_default();
    let bundle = data.get("bundle").map(php::to_str).unwrap_or_default();
    let bundle_label = bundle_labels
        .iter()
        .find(|(k, _)| *k == format!("{entity_type}.{bundle}"))
        .map_or_else(|| bundle.clone(), |(_, l)| l.clone());
    let plural = match entity_type.as_str() {
        "node" => "content items",
        "user" => "users",
        "taxonomy_term" => "taxonomy terms",
        "comment" => "comments",
        "media" => "media items",
        "block_content" => "content blocks",
        "file" => "files",
        other => return format!("{bundle_label} {other} entities"),
    };
    format!("{bundle_label} {plural}")
}

/// A responsive image style that maps the style: it is deleted.
#[derive(Debug, Clone)]
pub struct DependentResponsiveStyle {
    /// `responsive_image.styles.<id>`.
    pub name: String,
    /// The style ID.
    pub id: String,
    /// The list label (`label() ?: id()`).
    pub label: String,
}

/// A config entity that fixes itself (a [`config_entity::DependencyRemoval`]
/// registration, e.g. a view): it is updated.
#[derive(Debug, Clone)]
pub struct DependentFixable {
    /// `views.view.media`.
    pub name: String,
    /// The entity ID.
    pub id: String,
    /// The list label (`label() ?: id()`).
    pub label: String,
    /// Its type's registration.
    pub removal: &'static config_entity::DependencyRemoval,
}

/// The config that depends on `image.style.<id>`, in the order of
/// `ConfigDependencyManager::getDependentEntities()` (the least dependent
/// first).
#[derive(Debug, Clone, Default)]
pub struct Dependents {
    /// The displays (updated).
    pub displays: Vec<DependentDisplay>,
    /// The responsive image styles (deleted).
    pub responsive: Vec<DependentResponsiveStyle>,
    /// Config entities that fix themselves (updated).
    pub fixable: Vec<DependentFixable>,
    /// Other dependents (not ported).
    pub others: Vec<String>,
}

/// The bundle labels that display labels need (`<entity type>.<bundle>`).
async fn bundle_labels(
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<(String, String)>, PageError> {
    let mut out = vec![("user.user".to_owned(), "User".to_owned())];
    for (prefix, entity_type, key) in [
        ("node.type.", "node", "name"),
        ("taxonomy.vocabulary.", "taxonomy_term", "name"),
        ("comment.type.", "comment", "label"),
        ("media.type.", "media", "label"),
        ("block_content.type.", "block_content", "label"),
    ] {
        for (id, data) in admin_list::config_entities(conn, prefix).await? {
            out.push((format!("{entity_type}.{id}"), text(data.get(key))));
        }
    }
    Ok(out)
}

/// The config that depends on `image.style.<id>` (also through a
/// responsive image style): the displays, the responsive image styles and
/// the names of other dependents (not ported).
///
/// # Errors
///
/// A config or database error.
pub async fn dependents(
    conn: &Arc<rupal_database::Connection>,
    id: &str,
) -> Result<Dependents, PageError> {
    let names = config_entity::dependents(conn, &format!("image.style.{id}"))
        .await
        .map_err(PageError::Setup)?;
    let labels = bundle_labels(conn).await?;
    let mut displays = Vec::new();
    let mut responsive = Vec::new();
    let mut others = Vec::new();
    let mut fixable = Vec::new();
    for name in names {
        if let Some(removal) = config_entity::dependency_removal(&name) {
            let data = admin_list::config_object(conn, &name)
                .await?
                .unwrap_or_default();
            let id = name
                .strip_prefix(removal.config_prefix)
                .unwrap_or_default()
                .to_owned();
            let label = text(data.get("label"));
            fixable.push(DependentFixable {
                label: if label.is_empty() { id.clone() } else { label },
                id,
                name,
                removal,
            });
            continue;
        }
        if let Some(rid) = name.strip_prefix("responsive_image.styles.") {
            let data = admin_list::config_object(conn, &name)
                .await?
                .unwrap_or_default();
            let label = text(data.get("label"));
            responsive.push(DependentResponsiveStyle {
                label: if label.is_empty() {
                    rid.to_owned()
                } else {
                    label
                },
                id: rid.to_owned(),
                name,
            });
            continue;
        }
        let group = if name.starts_with("core.entity_view_display.") {
            "Entity view display"
        } else if name.starts_with("core.entity_form_display.") {
            "Entity form display"
        } else {
            others.push(name);
            continue;
        };
        let data = admin_list::config_object(conn, &name)
            .await?
            .unwrap_or_default();
        displays.push(DependentDisplay {
            label: display_label(&name, &data, &labels),
            name,
            group,
        });
    }
    Ok(Dependents {
        displays,
        responsive,
        fixable,
        others,
    })
}

/// `onDependencyRemoval()` of one display: the changed config, and the
/// components that were disabled. `removed_responsive` are the responsive
/// image styles that the removal deletes: a component that shows one is
/// disabled (`ResponsiveImageFormatter` does not fix itself).
#[must_use]
pub fn replace_in_display(
    mut data: PhpArray,
    id: &str,
    replacement: Option<&str>,
    removed_responsive: &[String],
) -> (PhpArray, Vec<String>) {
    let mut content = match data.get("content") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    let mut hidden = match data.get("hidden") {
        Some(Value::Array(h)) => h.clone(),
        _ => PhpArray::new(),
    };
    let mut disabled = Vec::new();
    let keys: Vec<ArrayKey> = content.iter().map(|(k, _)| k.clone()).collect();
    for key in keys {
        let Some(Value::Array(mut component)) = content.get(key.clone()).cloned() else {
            continue;
        };
        let Some(Value::Array(mut settings)) = component.get("settings").cloned() else {
            continue;
        };
        let responsive = settings
            .get("responsive_image_style")
            .map(php::to_str)
            .is_some_and(|r| removed_responsive.contains(&r));
        if responsive {
            content.remove(key.clone());
            hidden.insert(key.clone(), Value::Bool(true));
            disabled.push(php::key_str(&key));
            continue;
        }
        let uses = STYLE_SETTINGS
            .iter()
            .any(|s| settings.get(*s).map(php::to_str).as_deref() == Some(id));
        if !uses {
            continue;
        }
        // ImageWidget::onDependencyRemoval(): the preview style becomes the
        // replacement or '' (the preview is off); the component stays.
        let widget = settings
            .get("preview_image_style")
            .map(php::to_str)
            .as_deref()
            == Some(id);
        match replacement {
            Some(r) => {
                for s in STYLE_SETTINGS {
                    if settings.get(*s).map(php::to_str).as_deref() == Some(id) {
                        settings.insert(*s, Value::str(r));
                    }
                }
                component.insert("settings", Value::Array(settings));
                content.insert(key, Value::Array(component));
            }
            None if widget => {
                settings.insert("preview_image_style", Value::str(""));
                component.insert("settings", Value::Array(settings));
                content.insert(key, Value::Array(component));
            }
            None => {
                content.remove(key.clone());
                hidden.insert(key.clone(), Value::Bool(true));
                disabled.push(php::key_str(&key));
            }
        }
    }
    // preSave(): ksort() of hidden.
    let mut sorted: Vec<(ArrayKey, Value)> =
        hidden.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    sorted.sort_by_key(|a| php::key_str(&a.0));
    let mut hidden = PhpArray::new();
    for (k, v) in sorted {
        hidden.insert(k, v);
    }
    // calculateDependencies(): the style dependency follows the settings;
    // the image module stays while an image plugin is in the content.
    let mut deps = match data.get("dependencies") {
        Some(Value::Array(d)) => d.clone(),
        _ => PhpArray::new(),
    };
    let old = format!("image.style.{id}");
    let mut config: Vec<String> = deps
        .get("config")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
        .unwrap_or_default();
    config.retain(|c| *c != old);
    config.retain(|c| {
        !c.strip_prefix("responsive_image.styles.")
            .is_some_and(|r| removed_responsive.iter().any(|x| x == r))
    });
    // ImageFormatter/ImageWidget::calculateDependencies(): the replacement
    // only while a component of the content names it.
    let names_replacement = |r: &str| {
        content.iter().any(|(_, v)| {
            STYLE_SETTINGS.iter().any(|s| {
                v.get("settings")
                    .and_then(|x| x.get(s))
                    .map(php::to_str)
                    .as_deref()
                    == Some(r)
            })
        })
    };
    if let Some(r) = replacement.filter(|r| names_replacement(r)) {
        let new = format!("image.style.{r}");
        if !config.contains(&new) {
            config.push(new);
        }
    }
    config.sort();
    let mut c = PhpArray::new();
    for x in &config {
        c.push(Value::str(x));
    }
    deps.insert("config", Value::Array(c));
    // The module of a plugin stays while one of its plugins is in the
    // content (`image`: image, image_url, image_image; `responsive_image`:
    // responsive_image).
    for module in ["image", "responsive_image"] {
        let used = content.iter().any(|(_, v)| {
            v.get("type")
                .map(php::to_str)
                .is_some_and(|t| t.starts_with(module))
        });
        if used {
            continue;
        }
        if let Some(Value::Array(modules)) = deps.get("module").cloned() {
            let mut kept = PhpArray::new();
            for (_, m) in modules.iter() {
                if php::to_str(m) != module {
                    kept.push(m.clone());
                }
            }
            if kept.is_empty() {
                deps.remove("module");
            } else {
                deps.insert("module", Value::Array(kept));
            }
        }
    }
    data.insert("dependencies", Value::Array(deps));
    data.insert("content", Value::Array(content));
    data.insert("hidden", Value::Array(hidden));
    (data, disabled)
}

/// The warning of `EntityDisplayBase::onDependencyRemoval()` for each
/// disabled component (channel `system`).
async fn log_disabled(
    log: &LogContext,
    conn: &Arc<rupal_database::Connection>,
    display: &DependentDisplay,
    disabled: &[String],
) {
    let id = display
        .name
        .trim_start_matches("core.entity_view_display.")
        .trim_start_matches("core.entity_form_display.")
        .to_owned();
    for name in disabled {
        log.log(
            conn,
            rupal_logger::RfcLogLevel::Warning,
            "system",
            "@display '@id': Component '@name' was disabled because its settings depend on removed dependencies.",
            &[
                ("@display", display.group.to_owned()),
                ("@id", id.clone()),
                ("@name", name.clone()),
            ],
            "",
        )
        .await;
    }
}

/// The form.
#[derive(Debug, Clone)]
pub struct ImageStyleDeleteForm {
    id: String,
    label: String,
    /// `image_style_options()` without the style: (id, label).
    options: Vec<(String, String)>,
    displays: Vec<DependentDisplay>,
    responsive: Vec<DependentResponsiveStyle>,
    fixable: Vec<DependentFixable>,
    removal: config_entity::RemovalContext,
    request: Arc<ControllerRequest>,
    log: LogContext,
}

#[async_trait]
impl FormInterface for ImageStyleDeleteForm {
    fn form_id(&self) -> String {
        "image_style_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("image_style_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // `count($replacement_styles) > 1` counts PHP's empty option too.
        let with_select = !self.options.is_empty();
        if with_select {
            let mut options = PhpArray::new();
            for (id, label) in &self.options {
                options.insert(ArrayKey::php(id.as_bytes()), Value::str(label));
            }
            form.insert(
                "replacement",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Replacement style", &[])),
                    ("#options", Value::Array(options)),
                    ("#empty_option", t("- No replacement -", &[])),
                    ("#weight", Value::Int(-5)),
                ])),
            );
        }
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        let mut form = config_entity::confirm_form(
            form,
            t(
                "Optionally select a style before deleting %style",
                &[("%style", Value::str(&self.label))],
            ),
            t("Delete", &[]),
            &cancel,
        );
        let description = if with_select {
            t(
                "If this style is in use on the site, you may select another style to replace it. All images that have been generated for this style will be permanently deleted. If no replacement style is selected, the dependent configurations might need manual reconfiguration.",
                &[],
            )
        } else {
            t(
                "All images that have been generated for this style will be permanently deleted. The dependent configurations might need manual reconfiguration.",
                &[],
            )
        };
        form.insert(
            "description",
            Value::Array(arr(&[("#markup", description)])),
        );
        if !self.displays.is_empty() || !self.fixable.is_empty() {
            let mut details = arr(&[
                ("#type", Value::str("details")),
                ("#title", t("Configuration updates", &[])),
                (
                    "#description",
                    t("The listed configuration will be updated.", &[]),
                ),
                ("#open", Value::Bool(true)),
                ("#access", Value::Bool(true)),
            ]);
            for (key, group) in [
                ("entity_form_display", "Entity form display"),
                ("entity_view_display", "Entity view display"),
            ] {
                // ksort() of the items keyed by the display ID.
                let mut listed: Vec<&DependentDisplay> =
                    self.displays.iter().filter(|d| d.group == group).collect();
                listed.sort_by(|a, b| a.name.cmp(&b.name));
                let mut items = PhpArray::new();
                for d in listed {
                    items.push(Value::str(&d.label));
                }
                if items.is_empty() {
                    continue;
                }
                details.insert(
                    key,
                    Value::Array(arr(&[
                        ("#theme", Value::str("item_list")),
                        ("#title", Value::str(group)),
                        ("#items", Value::Array(items)),
                    ])),
                );
            }
            // The other types after the displays (asort() of the type
            // labels: "View" sorts after "Entity ..."), items by ID.
            let mut types: Vec<(&str, &str)> = self
                .fixable
                .iter()
                .map(|f| (f.removal.entity_type, f.removal.type_label))
                .collect();
            types.sort_by(|a, b| admin_list::natural_case_cmp(a.1, b.1));
            types.dedup();
            for (key, group) in types {
                let mut listed: Vec<&DependentFixable> = self
                    .fixable
                    .iter()
                    .filter(|f| f.removal.entity_type == key)
                    .collect();
                listed.sort_by(|a, b| a.id.cmp(&b.id));
                let mut items = PhpArray::new();
                for f in listed {
                    items.push(Value::str(&f.label));
                }
                details.insert(
                    key,
                    Value::Array(arr(&[
                        ("#theme", Value::str("item_list")),
                        ("#title", Value::str(group)),
                        ("#items", Value::Array(items)),
                    ])),
                );
            }
            form.insert("entity_updates", Value::Array(details));
        }
        if !self.responsive.is_empty() {
            let mut listed: Vec<&DependentResponsiveStyle> = self.responsive.iter().collect();
            listed.sort_by(|a, b| a.id.cmp(&b.id));
            let mut items = PhpArray::new();
            for r in listed {
                items.push(Value::str(&r.label));
            }
            let mut details = arr(&[
                ("#type", Value::str("details")),
                ("#title", t("Configuration deletions", &[])),
                (
                    "#description",
                    t("The listed configuration will be deleted.", &[]),
                ),
                ("#open", Value::Bool(true)),
                ("#access", Value::Bool(true)),
            ]);
            details.insert(
                "responsive_image_style",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#title", Value::str("Responsive image style")),
                    ("#items", Value::Array(items)),
                ])),
            );
            form.insert("entity_deletes", Value::Array(details));
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        let replacement = state
            .get_value("replacement")
            .map(php::to_str)
            .filter(|r| !r.is_empty() && self.options.iter().any(|(id, _)| id == r));
        let conn = &self.request.services.conn;
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let removed_responsive: Vec<String> =
            self.responsive.iter().map(|r| r.id.clone()).collect();
        // ConfigManager::getConfigEntitiesToChangeOnDependencyRemoval():
        // the most dependent first (`array_pop()`).
        for display in self.displays.iter().rev() {
            let mut config = factory
                .get_editable(&display.name)
                .await
                .map_err(|e| db(e.to_string()))?;
            if config.is_new() {
                continue;
            }
            let (data, disabled) = replace_in_display(
                config.data().clone(),
                &self.id,
                replacement.as_deref(),
                &removed_responsive,
            );
            config.set_data(data);
            config.save().await.map_err(|e| db(e.to_string()))?;
            let (list_tag, view_tag) = if display.group == "Entity view display" {
                let entity_type = display
                    .name
                    .trim_start_matches("core.entity_view_display.")
                    .split('.')
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                (
                    "config:entity_view_display_list".to_owned(),
                    Some(format!("{entity_type}_view")),
                )
            } else {
                ("config:entity_form_display_list".to_owned(), None)
            };
            let mut tags = vec![list_tag];
            tags.extend(view_tag);
            config_entity::invalidate(conn, &tags).await.map_err(db)?;
            log_disabled(&self.log, conn, display, &disabled).await;
        }
        // The config entities that fix themselves (`onDependencyRemoval()`
        // of their type, e.g. `View`).
        let mut removed = vec![format!("image.style.{}", self.id)];
        removed.extend(self.responsive.iter().map(|r| r.name.clone()));
        for dependent in self.fixable.iter().rev() {
            let mut config = factory
                .get_editable(&dependent.name)
                .await
                .map_err(|e| db(e.to_string()))?;
            if config.is_new() {
                continue;
            }
            let Some(data) =
                (dependent.removal.on_dependency_removal)(config.data(), &removed, &self.removal)
            else {
                return Err(rupal_form::FormError::Database(format!(
                    "{} cannot be fixed in Rupal",
                    dependent.name
                )));
            };
            config.set_data(data);
            config.save().await.map_err(|e| db(e.to_string()))?;
            let tags: Vec<String> = dependent
                .removal
                .tags
                .iter()
                .map(|t| (*t).to_owned())
                .collect();
            config_entity::invalidate(conn, &tags).await.map_err(db)?;
        }
        // The deletes, the least dependent first: the responsive image
        // styles (their own preDelete() finds no dependents left).
        for style in &self.responsive {
            let mut config = factory
                .get_editable(&style.name)
                .await
                .map_err(|e| db(e.to_string()))?;
            if !config.is_new() {
                config.delete().await.map_err(|e| db(e.to_string()))?;
            }
            config_entity::invalidate(conn, &["config:responsive_image_style_list".to_owned()])
                .await
                .map_err(db)?;
        }
        // The style itself, then ImageStyle::postDelete(): its derivatives.
        let mut config = factory
            .get_editable(&format!("image.style.{}", self.id))
            .await
            .map_err(|e| db(e.to_string()))?;
        if !config.is_new() {
            config.delete().await.map_err(|e| db(e.to_string()))?;
        }
        config_entity::invalidate(conn, &["config:image_style_list".to_owned()])
            .await
            .map_err(db)?;
        crate::admin::flush_style(&self.request, &self.id)
            .await
            .map_err(db)?;
        let args = [
            ("@entity-type", Value::str("image style")),
            ("%label", Value::str(&self.label)),
        ];
        ctx.messenger.add_message(
            t("The @entity-type %label has been deleted.", &args),
            "status",
        );
        // `getSingularLabel()` is a TranslatableMarkup: PHP stores the object.
        self.log
            .log_values(
                conn,
                rupal_logger::RfcLogLevel::Info,
                "image",
                "The @entity-type %label has been deleted.",
                &[
                    (
                        "@entity-type".to_owned(),
                        rupal_logger::LogValue::Translatable("image style".into()),
                    ),
                    (
                        "%label".to_owned(),
                        rupal_logger::LogValue::Str(self.label.clone()),
                    ),
                ],
                "",
            )
            .await;
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

/// The delete page.
///
/// # Errors
///
/// 404 for an unknown style, 501 for dependents other than displays and
/// responsive image styles.
pub async fn page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let id = ctx
        .request
        .raw_parameter("image_style")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let conn = &request.services.conn;
    let style = admin_list::config_object(conn, &format!("image.style.{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    let Dependents {
        displays,
        responsive,
        fixable,
        others,
    } = dependents(conn, &id).await?;
    let removed_responsive: Vec<String> = responsive.iter().map(|r| r.id.clone()).collect();
    // The form's addDependencyListsToForm() is a dry run of the removal
    // without a replacement (the replacement is only known on submit):
    // `EntityDisplayBase::onDependencyRemoval()` logs the components it
    // would disable, at every build of the form (PHP's rows).
    let log = LogContext::of(ctx, request);
    for display in displays.iter().rev() {
        let Some(data) = admin_list::config_object(conn, &display.name).await? else {
            continue;
        };
        let (_, disabled) = replace_in_display(data, &id, None, &removed_responsive);
        log_disabled(&log, conn, display, &disabled).await;
    }
    if !others.is_empty() {
        return Err(PageError::NotImplemented(format!(
            "deleting the image style {id} that {} uses (only displays, views and responsive image styles are updated in Rupal)",
            others.join(", ")
        )));
    }
    // The dry run of the config entities that fix themselves: one that
    // Rupal cannot fix is not deleted (501).
    let removal = config_entity::RemovalContext {
        multilingual: admin_list::config_entities(conn, "language.entity.")
            .await?
            .iter()
            .filter(|(l, _)| l != "und" && l != "zxx")
            .count()
            > 1,
    };
    let mut removed = vec![format!("image.style.{id}")];
    removed.extend(responsive.iter().map(|r| r.name.clone()));
    for dependent in &fixable {
        let data = admin_list::config_object(conn, &dependent.name)
            .await?
            .unwrap_or_default();
        if (dependent.removal.on_dependency_removal)(&data, &removed, &removal).is_none() {
            return Err(PageError::NotImplemented(format!(
                "deleting the image style {id} that {} uses (Rupal cannot fix it)",
                dependent.name
            )));
        }
    }
    // image_style_options(): the styles sorted by label.
    let mut options: Vec<(String, String)> = admin_list::config_entities(conn, "image.style.")
        .await?
        .into_iter()
        .filter(|(s, _)| *s != id)
        .map(|(s, data)| (s, text(data.get("label"))))
        .collect();
    options.sort_by(|a, b| admin_list::natural_case_cmp(&a.1, &b.1));
    let form = ImageStyleDeleteForm {
        label: text(style.get("label")),
        id,
        options,
        displays,
        responsive,
        fixable,
        removal,
        log: LogContext::of(ctx, request),
        request: Arc::clone(request),
    };
    admin_list::form(&form, ctx, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> PhpArray {
        let mut settings = PhpArray::new();
        settings.insert("image_style", Value::str("thumbnail"));
        settings.insert("image_link", Value::str("content"));
        let component = arr(&[
            ("type", Value::str("image")),
            ("label", Value::str("hidden")),
            ("settings", Value::Array(settings)),
        ]);
        let mut content = PhpArray::new();
        content.insert("user_picture", Value::Array(component));
        let mut deps = PhpArray::new();
        let mut config = PhpArray::new();
        config.push(Value::str("field.field.user.user.user_picture"));
        config.push(Value::str("image.style.thumbnail"));
        deps.insert("config", Value::Array(config));
        let mut module = PhpArray::new();
        module.push(Value::str("image"));
        module.push(Value::str("user"));
        deps.insert("module", Value::Array(module));
        let mut hidden = PhpArray::new();
        hidden.insert("member_for", Value::Bool(true));
        arr(&[
            ("dependencies", Value::Array(deps)),
            ("content", Value::Array(content)),
            ("hidden", Value::Array(hidden)),
        ])
    }

    #[test]
    fn replacement_follows_the_settings() {
        let (data, disabled) = replace_in_display(display(), "thumbnail", Some("medium"), &[]);
        assert!(disabled.is_empty());
        assert_eq!(
            data.get("content")
                .and_then(|c| c.get("user_picture"))
                .and_then(|c| c.get("settings"))
                .and_then(|s| s.get("image_style"))
                .map(php::to_str)
                .as_deref(),
            Some("medium")
        );
        let config: Vec<String> = data
            .get("dependencies")
            .and_then(|d| d.get("config"))
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
            .unwrap_or_default();
        assert_eq!(
            config,
            ["field.field.user.user.user_picture", "image.style.medium"]
        );
    }

    #[test]
    fn no_replacement_disables_the_component() {
        let (data, disabled) = replace_in_display(display(), "thumbnail", None, &[]);
        assert_eq!(disabled, ["user_picture"]);
        let hidden: Vec<String> = data
            .get("hidden")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(k, _)| php::key_str(k)).collect())
            .unwrap_or_default();
        assert_eq!(hidden, ["member_for", "user_picture"]);
        let modules: Vec<String> = data
            .get("dependencies")
            .and_then(|d| d.get("module"))
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
            .unwrap_or_default();
        assert_eq!(modules, ["user"]);
    }

    #[test]
    fn a_deleted_responsive_style_disables_its_formatter() {
        let mut settings = PhpArray::new();
        settings.insert("responsive_image_style", Value::str("3_2_image"));
        settings.insert("image_link", Value::str(""));
        let component = arr(&[
            ("type", Value::str("responsive_image")),
            ("settings", Value::Array(settings)),
        ]);
        let mut content = PhpArray::new();
        content.insert("field_media_image", Value::Array(component));
        let mut config = PhpArray::new();
        config.push(Value::str("field.field.media.image.field_media_image"));
        config.push(Value::str("media.type.image"));
        config.push(Value::str("responsive_image.styles.3_2_image"));
        let mut module = PhpArray::new();
        module.push(Value::str("responsive_image"));
        let deps = arr(&[
            ("config", Value::Array(config)),
            ("module", Value::Array(module)),
        ]);
        let mut hidden = PhpArray::new();
        hidden.insert("uid", Value::Bool(true));
        hidden.insert("created", Value::Bool(true));
        let data = arr(&[
            ("dependencies", Value::Array(deps)),
            ("content", Value::Array(content)),
            ("hidden", Value::Array(hidden)),
        ]);
        let (data, disabled) = replace_in_display(
            data,
            "medium_3_2_600x400",
            Some("medium"),
            &["3_2_image".to_owned()],
        );
        assert_eq!(disabled, ["field_media_image"]);
        let hidden: Vec<String> = data
            .get("hidden")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(k, _)| php::key_str(k)).collect())
            .unwrap_or_default();
        assert_eq!(hidden, ["created", "field_media_image", "uid"]);
        let deps = data.get("dependencies").unwrap();
        assert!(deps.get("module").is_none());
        let config: Vec<String> = deps
            .get("config")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|(_, v)| php::to_str(v)).collect())
            .unwrap_or_default();
        assert_eq!(
            config,
            [
                "field.field.media.image.field_media_image",
                "media.type.image"
            ]
        );
    }
}
