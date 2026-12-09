//! `ResponsiveImageStyleForm` (add, edit, duplicate) and the delete form.
//! The breakpoint group select reloads the mappings
//! through AJAX in PHP; without JS (and here) a changed group drops the
//! mappings and the save returns to the edit form, as PHP's validation does.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{key_str, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity::{self, LogContext};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::{Breakpoint, breakpoints, breakpoints_by_group};

const COLLECTION: &str = "entity.responsive_image_style.collection";
const EXISTS: &str = "\\Drupal\\responsive_image\\Entity\\ResponsiveImageStyle::load";
/// `ResponsiveImageStyleInterface::ORIGINAL_IMAGE`.
const ORIGINAL_IMAGE: &str = "_original image_";
/// `ResponsiveImageStyleInterface::EMPTY_IMAGE`.
const EMPTY_IMAGE: &str = "_empty image_";

/// Add, edit or duplicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `add`.
    Add,
    /// `edit`.
    Edit,
    /// `duplicate`.
    Duplicate,
}

/// `ResponsiveImageStyleForm`.
#[derive(Debug, Clone)]
pub struct ResponsiveImageStyleForm {
    /// The operation.
    pub operation: Operation,
    /// The style's values (of the original for a duplicate; empty for add).
    pub values: PhpArray,
    /// The image styles (`image.style.*`) by ID with their labels.
    pub image_styles: Vec<(String, String)>,
    /// The enabled modules and installed themes (breakpoint providers).
    pub extensions: Vec<String>,
    /// Help is enabled (the description of the mapping type).
    pub help: bool,
    /// The site's default language.
    pub langcode: String,
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// The log context.
    pub log: LogContext,
}

/// `getGroupLabel()`: the extension name of a group named after one.
fn group_label(group: &str) -> String {
    rupal_extension::find(group).map_or_else(|| group.to_owned(), |e| e.label().to_owned())
}

impl ResponsiveImageStyleForm {
    fn is_new(&self) -> bool {
        self.operation != Operation::Edit
    }

    fn group(&self) -> String {
        text(self.values.get("breakpoint_group"))
    }

    /// `ImageDerivativeUtilities::styleOptions(TRUE)` and the two special
    /// values.
    fn style_options(&self) -> PhpArray {
        let mut o = PhpArray::new();
        if self.image_styles.is_empty() {
            o.insert("", t("No defined styles", &[]));
        } else {
            o.insert("", t("- None -", &[]));
            for (id, label) in &self.image_styles {
                o.insert(id.as_str(), Value::str(label));
            }
        }
        o.insert(ORIGINAL_IMAGE, t("- None (original image) -", &[]));
        o.insert(EMPTY_IMAGE, t("- empty image -", &[]));
        o
    }

    /// The stored mapping of a breakpoint and multiplier.
    fn mapping(&self, breakpoint: &str, multiplier: &str) -> Option<PhpArray> {
        self.values
            .get("image_style_mappings")
            .and_then(Value::as_array)?
            .iter()
            .filter_map(|(_, m)| m.as_array())
            .find(|m| {
                text(m.get("breakpoint_id")) == breakpoint
                    && text(m.get("multiplier")) == multiplier
            })
            .cloned()
    }
}

#[async_trait]
impl FormInterface for ResponsiveImageStyleForm {
    fn form_id(&self) -> String {
        match self.operation {
            Operation::Add => "responsive_image_style_add_form",
            Operation::Edit => "responsive_image_style_edit_form",
            Operation::Duplicate => "responsive_image_style_duplicate_form",
        }
        .into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("responsive_image_style_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = text(self.values.get("label"));
        match self.operation {
            Operation::Duplicate => {
                form.insert(
                    "#title",
                    t(
                        "<em>Duplicate responsive image style</em> @label",
                        &[("@label", Value::str(&label))],
                    ),
                );
            }
            Operation::Edit => {
                form.insert(
                    "#title",
                    t(
                        "<em>Edit responsive image style</em> @label",
                        &[("@label", Value::str(&label))],
                    ),
                );
            }
            Operation::Add => {}
        }
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Label", &[])),
                ("#maxlength", Value::Int(255)),
                ("#default_value", Value::str(&label)),
                (
                    "#description",
                    t("Example: 'Hero image' or 'Author image'.", &[]),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        let id = if self.operation == Operation::Edit {
            text(self.values.get("id"))
        } else {
            String::new()
        };
        form.insert(
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#default_value", Value::str(&id)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str(EXISTS)),
                        ("source", list(&["label"])),
                    ])),
                ),
                ("#disabled", Value::Bool(self.operation == Operation::Edit)),
            ])),
        );
        let styles = self.style_options();
        let mut groups: Vec<(String, String)> = Vec::new();
        for b in breakpoints(&self.extensions)
            .map_err(rupal_form::FormError::Database)?
            .iter()
        {
            if !groups.iter().any(|(g, _)| *g == b.group) {
                groups.push((b.group.clone(), group_label(&b.group)));
            }
        }
        // asort($group_labels): by label, stable.
        groups.sort_by(|a, b| a.1.cmp(&b.1));
        let mut group_options = PhpArray::new();
        for (g, l) in &groups {
            group_options.insert(g.as_str(), Value::str(l));
        }
        let description = if self.operation == Operation::Edit {
            format!(
                "{} {}",
                to_str(&t(
                    "Select a breakpoint group from the installed themes and modules. Below you can select which breakpoints to use from this group. You can also select which image style or styles to use for each breakpoint you use.",
                    &[],
                )),
                to_str(&t(
                    "Warning: if you change the breakpoint group you lose all your image style selections for each breakpoint.",
                    &[],
                ))
            )
        } else {
            to_str(&t(
                "Select a breakpoint group from the installed themes and modules.",
                &[],
            ))
        };
        let group = self.group();
        form.insert(
            "breakpoint_group",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#title", t("Breakpoint group", &[])),
                (
                    "#default_value",
                    Value::str(if group.is_empty() {
                        "responsive_image"
                    } else {
                        &group
                    }),
                ),
                ("#options", Value::Array(group_options)),
                ("#required", Value::Bool(true)),
                (
                    "#description",
                    rupal_render::markup::markup_value(&description),
                ),
            ])),
        );
        let mut keyed = arr(&[
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "id",
                    Value::str("responsive-image-style-breakpoints-wrapper"),
                )])),
            ),
        ]);
        let mut by_group: Vec<Breakpoint> = if group.is_empty() {
            Vec::new()
        } else {
            breakpoints_by_group(&self.extensions, &group)
                .map_err(rupal_form::FormError::Database)?
        };
        by_group.reverse();
        let help_text = if self.help {
            t(
                "See the <a href=\":responsive_image_help\">Responsive Image help page</a> for information on the sizes attribute.",
                &[(
                    ":responsive_image_help",
                    Value::str("/admin/help/responsive_image"),
                )],
            )
        } else {
            t(
                "Install the Help module for more information on the sizes attribute.",
                &[],
            )
        };
        let mut sizes_styles = styles.clone();
        sizes_styles.remove("");
        for b in &by_group {
            let mut per = PhpArray::new();
            for multiplier in &b.multipliers {
                let mapping = self.mapping(&b.id, multiplier);
                let kind = mapping
                    .as_ref()
                    .map_or_else(|| "_none".to_owned(), |m| text(m.get("image_mapping_type")));
                let single = mapping
                    .as_ref()
                    .and_then(|m| m.get("image_mapping"))
                    .and_then(|v| match v {
                        Value::String(_) => Some(text(Some(v))),
                        _ => None,
                    })
                    .unwrap_or_default();
                let sizes_map = mapping
                    .as_ref()
                    .and_then(|m| m.get("image_mapping"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let input = |field: &str| {
                    format!(
                        ":input[name=\"keyed_styles[{}][{multiplier}][{field}]\"]",
                        b.id
                    )
                };
                let state = |value: &str| {
                    Value::Array(arr(&[(
                        &input("image_mapping_type") as &str,
                        Value::Array(arr(&[("value", Value::str(value))])),
                    )]))
                };
                let mut details = arr(&[
                    ("#type", Value::str("details")),
                    (
                        "#title",
                        Value::str(&format!("{multiplier} {} [{}]", b.label, b.media_query)),
                    ),
                ]);
                details.insert(
                    "image_mapping_type",
                    Value::Array(arr(&[
                        ("#title", t("Type", &[])),
                        ("#type", Value::str("radios")),
                        (
                            "#options",
                            Value::Array(arr(&[
                                (
                                    "sizes",
                                    t(
                                        "Select multiple image styles and use the sizes attribute.",
                                        &[],
                                    ),
                                ),
                                ("image_style", t("Select a single image style.", &[])),
                                ("_none", t("Do not use this breakpoint.", &[])),
                            ])),
                        ),
                        ("#default_value", Value::str(&kind)),
                        ("#description", help_text.clone()),
                    ])),
                );
                details.insert(
                    "image_style",
                    Value::Array(arr(&[
                        ("#type", Value::str("select")),
                        ("#title", t("Image style", &[])),
                        ("#options", Value::Array(styles.clone())),
                        ("#default_value", Value::str(&single)),
                        (
                            "#description",
                            t("Select an image style for this breakpoint.", &[]),
                        ),
                        (
                            "#states",
                            Value::Array(arr(&[("visible", state("image_style"))])),
                        ),
                    ])),
                );
                let sizes = sizes_map
                    .get("sizes")
                    .map_or_else(|| "100vw".to_owned(), |v| text(Some(v)));
                details.insert(
                    "sizes",
                    Value::Array(arr(&[
                        ("#type", Value::str("textarea")),
                        ("#title", t("Sizes", &[])),
                        ("#default_value", Value::str(&sizes)),
                        (
                            "#description",
                            t(
                                "Enter the value for the sizes attribute, for example: %example_sizes.",
                                &[("%example_sizes", Value::str("(min-width:700px) 700px, 100vw"))],
                            ),
                        ),
                        (
                            "#states",
                            Value::Array(arr(&[
                                ("visible", state("sizes")),
                                ("required", state("sizes")),
                            ])),
                        ),
                    ])),
                );
                let selected = sizes_map
                    .get("sizes_image_styles")
                    .cloned()
                    .unwrap_or(Value::Array(PhpArray::new()));
                details.insert(
                    "sizes_image_styles",
                    Value::Array(arr(&[
                        ("#title", t("Image styles", &[])),
                        ("#type", Value::str("checkboxes")),
                        ("#options", Value::Array(sizes_styles.clone())),
                        (
                            "#description",
                            t(
                                "Select image styles with widths that range from the smallest amount of space this image will take up in the layout to the largest, bearing in mind that high resolution screens will need images 1.5x to 2x larger.",
                                &[],
                            ),
                        ),
                        ("#default_value", selected),
                        (
                            "#states",
                            Value::Array(arr(&[
                                ("visible", state("sizes")),
                                ("required", state("sizes")),
                            ])),
                        ),
                    ])),
                );
                if kind != "_none" {
                    details.insert("#open", Value::Bool(true));
                }
                per.insert(multiplier.as_str(), Value::Array(details));
            }
            keyed.insert(b.id.as_str(), Value::Array(per));
        }
        form.insert("keyed_styles", Value::Array(keyed));
        form.insert(
            "fallback_image_style",
            Value::Array(arr(&[
                ("#title", t("Fallback image style", &[])),
                ("#type", Value::str("select")),
                (
                    "#default_value",
                    Value::str(&text(self.values.get("fallback_image_style"))),
                ),
                ("#options", Value::Array(styles)),
                ("#required", Value::Bool(true)),
                (
                    "#description",
                    t(
                        "Select the image style you wish to use as the style when a browser does not support responsive images.",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert("#tree", Value::Bool(true));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(Value::Array(keyed)) = state.get_value("keyed_styles").cloned() else {
            return Ok(());
        };
        let current = if self.group().is_empty() {
            "responsive_image".to_owned()
        } else {
            self.group()
        };
        if text(state.get_value("breakpoint_group")) != current {
            state.values.remove("keyed_styles");
            return Ok(());
        }
        for (b, multipliers) in keyed.iter() {
            let Value::Array(multipliers) = multipliers else {
                continue;
            };
            for (m, mapping) in multipliers.iter() {
                let Value::Array(mapping) = mapping else {
                    continue;
                };
                if text(mapping.get("image_mapping_type")) != "sizes" {
                    continue;
                }
                let base = format!("keyed_styles][{}][{}", key_str(b), key_str(m));
                if !admin_list::truthy(mapping.get("sizes")) {
                    state.set_error_by_name(
                        &format!("{base}][sizes"),
                        Value::str("Provide a value for the sizes attribute."),
                    )?;
                }
                let any = mapping
                    .get("sizes_image_styles")
                    .and_then(Value::as_array)
                    .is_some_and(|s| s.iter().any(|(_, v)| admin_list::truthy(Some(v))));
                if !any {
                    state.set_error_by_name(
                        &format!("{base}][sizes_image_styles"),
                        Value::str("Select at least one image style."),
                    )?;
                }
            }
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = rupal_form::FormError::Database;
        let mut values = self.values.clone();
        if self.is_new() {
            values.remove("uuid");
            values.remove("_core");
            values.insert("id", Value::str(&text(state.get_value("id"))));
        }
        values.insert("label", Value::str(&text(state.get_value("label"))));
        let group = text(state.get_value("breakpoint_group"));
        values.insert("breakpoint_group", Value::str(&group));
        values.insert(
            "fallback_image_style",
            Value::str(&text(state.get_value("fallback_image_style"))),
        );
        // removeImageStyleMappings() + addImageStyleMapping() of the values.
        let mut mappings: Vec<PhpArray> = Vec::new();
        if let Some(Value::Array(keyed)) = state.get_value("keyed_styles") {
            for (b, multipliers) in keyed.iter() {
                let Value::Array(multipliers) = multipliers else {
                    continue;
                };
                for (m, mapping) in multipliers.iter() {
                    let Value::Array(mapping) = mapping else {
                        continue;
                    };
                    let kind = text(mapping.get("image_mapping_type"));
                    let image_mapping = match kind.as_str() {
                        "sizes" => {
                            let mut styles = PhpArray::new();
                            if let Some(Value::Array(s)) = mapping.get("sizes_image_styles") {
                                for (k, v) in s.iter() {
                                    if admin_list::truthy(Some(v)) {
                                        styles.push(Value::str(&key_str(k)));
                                    }
                                }
                            }
                            Value::Array(arr(&[
                                ("sizes", Value::str(&text(mapping.get("sizes")))),
                                ("sizes_image_styles", Value::Array(styles)),
                            ]))
                        }
                        "image_style" => Value::str(&text(mapping.get("image_style"))),
                        _ => continue,
                    };
                    mappings.push(arr(&[
                        ("image_mapping_type", Value::str(&kind)),
                        ("image_mapping", image_mapping),
                        ("breakpoint_id", Value::str(&key_str(b))),
                        ("multiplier", Value::str(&key_str(m))),
                    ]));
                }
            }
        }
        // sortMappings(): breakpoint weight, then multiplier, descending.
        let by_group = breakpoints_by_group(&self.extensions, &group).map_err(db)?;
        if !by_group.is_empty() {
            let weight = |m: &PhpArray| {
                by_group
                    .iter()
                    .find(|b| b.id == text(m.get("breakpoint_id")))
                    .map_or(0, |b| b.weight)
            };
            let factor = |m: &PhpArray| {
                let s = text(m.get("multiplier"));
                let n: f64 = s
                    .get(..s.len().saturating_sub(1))
                    .and_then(|x| x.parse().ok())
                    .unwrap_or(0.0);
                n * 100.0
            };
            mappings.sort_by(|a, b| {
                weight(b)
                    .cmp(&weight(a))
                    .then(factor(b).total_cmp(&factor(a)))
            });
        }
        let mut list_value = PhpArray::new();
        let mut used_styles: Vec<String> = Vec::new();
        for m in &mappings {
            match m.get("image_mapping") {
                Some(Value::Array(s)) => {
                    if let Some(Value::Array(ids)) = s.get("sizes_image_styles") {
                        used_styles.extend(ids.iter().map(|(_, v)| text(Some(v))));
                    }
                }
                Some(v) => used_styles.push(text(Some(v))),
                None => {}
            }
            list_value.push(Value::Array(m.clone()));
        }
        let has_mappings = !mappings.is_empty();
        values.insert("image_style_mappings", Value::Array(list_value));
        // calculateDependencies(): the group's providers and the image
        // styles of the mappings and the fallback.
        used_styles.push(text(values.get("fallback_image_style")));
        let mut config: Vec<String> = used_styles
            .into_iter()
            .filter(|s| self.image_styles.iter().any(|(id, _)| id == s))
            .map(|s| format!("image.style.{s}"))
            .collect();
        config.sort();
        config.dedup();
        let mut modules: Vec<String> = Vec::new();
        let mut themes: Vec<String> = Vec::new();
        for b in &by_group {
            match rupal_extension::find(&b.provider).map(|e| e.kind) {
                Some(rupal_extension::ExtensionKind::Theme) => themes.push(b.provider.clone()),
                // `ConfigEntityBase::addDependency()` skips the entity
                // type's own provider.
                Some(_) if b.provider != "responsive_image" => modules.push(b.provider.clone()),
                Some(_) => {}
                None => {}
            }
        }
        modules.sort();
        modules.dedup();
        themes.sort();
        themes.dedup();
        let mut deps = PhpArray::new();
        for (kind, names) in [("config", config), ("module", modules), ("theme", themes)] {
            if !names.is_empty() {
                let mut l = PhpArray::new();
                for n in names {
                    l.push(Value::str(&n));
                }
                deps.insert(kind, Value::Array(l));
            }
        }
        values.insert("dependencies", Value::Array(deps));
        let langcode = if self.is_new() {
            self.langcode.clone()
        } else {
            text(values.get("langcode"))
        };
        let saved = config_entity::save(
            &self.conn,
            "responsive_image_style",
            values,
            &langcode,
            self.is_new(),
        )
        .await
        .map_err(db)?;
        let label = text(saved.get("label"));
        self.log
            .log(
                &self.conn,
                rupal_logger::RfcLogLevel::Notice,
                "responsive_image",
                "Responsive image style @label saved.",
                &[("@label", label.clone())],
                "",
            )
            .await;
        ctx.messenger.add_message(
            t(
                "Responsive image style %label saved.",
                &[("%label", Value::str(&label))],
            ),
            "status",
        );
        if has_mappings {
            state.set_redirect(COLLECTION, PhpArray::new());
        } else {
            let mut p = PhpArray::new();
            p.insert("responsive_image_style", Value::str(&text(saved.get("id"))));
            state.set_redirect("entity.responsive_image_style.edit_form", p);
        }
        Ok(())
    }
}

async fn load_style(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<(String, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("responsive_image_style")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let values = admin_list::config_object(
        &request.services.conn,
        &format!("responsive_image.styles.{id}"),
    )
    .await?
    .ok_or(PageError::NotFound)?;
    Ok((id, values))
}

async fn form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    operation: Operation,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let values = if operation == Operation::Add {
        PhpArray::new()
    } else {
        load_style(ctx, request).await?.1
    };
    let mut image_styles: Vec<(String, String)> = admin_list::config_entities(conn, "image.style.")
        .await?
        .into_iter()
        .map(|(id, v)| (id, text(v.get("label"))))
        .collect();
    image_styles.sort_by(|a, b| a.0.cmp(&b.0));
    let mut extensions = ctx.modules.clone();
    extensions.extend(ctx.installed_themes.iter().cloned());
    let form = ResponsiveImageStyleForm {
        operation,
        values,
        image_styles,
        extensions,
        help: ctx.module_exists("help"),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        conn: Arc::clone(conn),
        log: LogContext::of(ctx, request),
    };
    let existing: Vec<String> = admin_list::config_entities(conn, "responsive_image.styles.")
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(EXISTS, move |v| existing.iter().any(|e| e == v));
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `entity_form.responsive_image_style.add`.
    ResponsiveImageStyleAddController,
    "entity_form.responsive_image_style.add",
    |ctx, request| { form_page(ctx, request, Operation::Add).await }
);

rupal_page::request_controller!(
    /// `entity_form.responsive_image_style.edit`.
    ResponsiveImageStyleEditController,
    "entity_form.responsive_image_style.edit",
    |ctx, request| { form_page(ctx, request, Operation::Edit).await }
);

rupal_page::request_controller!(
    /// `entity_form.responsive_image_style.duplicate`.
    ResponsiveImageStyleDuplicateController,
    "entity_form.responsive_image_style.duplicate",
    |ctx, request| { form_page(ctx, request, Operation::Duplicate).await }
);

rupal_page::request_controller!(
    /// `entity_form.responsive_image_style.delete`.
    ResponsiveImageStyleDeleteController,
    "entity_form.responsive_image_style.delete",
    |ctx, request| {
        let (id, values) = load_style(ctx, request).await?;
        let form = config_entity::DeleteForm {
            form_id: "responsive_image_style_delete_form".into(),
            entity_type: "responsive_image_style".into(),
            provider: "responsive_image".into(),
            singular_label: "responsive image style".into(),
            label: text(values.get("label")),
            id,
            collection_route: COLLECTION.into(),
            conn: Arc::clone(&request.services.conn),
            log: LogContext::of(ctx, request),
        };
        admin_list::form(&form, ctx, request).await
    }
);
