//! Image styles admin: `ImageStyleListBuilder`
//! (`entity.image_style.collection`), `ImageStyleAddForm`,
//! `ImageStyleEditForm` (label, the effects table with weights, "Add" a new
//! effect), `ImageStyleFlushForm`, the effect forms
//! `ImageEffectAddForm`/`ImageEffectEditForm` of the configurable core
//! effects and `ImageEffectDeleteForm`, and `ImageHooks::help()` for the
//! admin routes.
//!
//! An image style's effects are kept in their stored order and a new one is
//! appended (`DefaultLazyPluginCollection::getConfiguration()`). Saving an
//! existing style flushes its derivatives (`ImageStyle::postSave()`). The
//! machine name of an existing style is not editable here (PHP renames the
//! style and replaces it in its dependents). The delete form with its
//! replacement style is `crate::delete`.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::config_entity;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

const COLLECTION: &str = "entity.image_style.collection";
const EXISTS: &str = "Drupal\\image\\Entity\\ImageStyle::load";

/// One core image effect plugin: ID, label, description, configurable.
#[derive(Debug, Clone, Copy)]
pub struct EffectDefinition {
    /// Plugin ID.
    pub id: &'static str,
    /// Label.
    pub label: &'static str,
    /// Description.
    pub description: &'static str,
    /// `ConfigurableImageEffectInterface`.
    pub configurable: bool,
}

/// The core image effects.
pub const EFFECTS: &[EffectDefinition] = &[
    EffectDefinition {
        id: "image_convert",
        label: "Convert",
        description: "Converts an image to a format (such as JPEG).",
        configurable: true,
    },
    EffectDefinition {
        id: "image_convert_avif",
        label: "Convert to AVIF",
        description: "Converts an image to AVIF, with a fallback if AVIF is not supported.",
        configurable: true,
    },
    EffectDefinition {
        id: "image_crop",
        label: "Crop",
        description: "Resizing will make images an exact set of dimensions. This may cause images to be stretched or shrunk disproportionately.",
        configurable: true,
    },
    EffectDefinition {
        id: "image_desaturate",
        label: "Desaturate",
        description: "Desaturate converts an image to grayscale.",
        configurable: false,
    },
    EffectDefinition {
        id: "image_resize",
        label: "Resize",
        description: "Resizing will make images an exact set of dimensions. This may cause images to be stretched or shrunk disproportionately.",
        configurable: true,
    },
    EffectDefinition {
        id: "image_rotate",
        label: "Rotate",
        description: "Rotating an image may cause the dimensions of an image to increase to fit the diagonal.",
        configurable: true,
    },
    EffectDefinition {
        id: "image_scale",
        label: "Scale",
        description: "Scaling will maintain the aspect-ratio of the original image. If only a single dimension is specified, the other dimension will be calculated.",
        configurable: true,
    },
    EffectDefinition {
        id: "image_scale_and_crop",
        label: "Scale and crop",
        description: "Scale and crop will maintain the aspect-ratio of the original image, then crop the larger dimension. This is most useful for creating perfectly square thumbnails without stretching the image.",
        configurable: true,
    },
];

/// The definition of an effect plugin ID.
#[must_use]
pub fn effect_definition(id: &str) -> Option<&'static EffectDefinition> {
    EFFECTS.iter().find(|e| e.id == id)
}

/// The extensions of the image toolkit (GD's order: PNG, JPEG, GIF, WebP,
/// AVIF).
pub const TOOLKIT_EXTENSIONS: [&str; 7] = ["png", "jpeg", "jpg", "jpe", "gif", "webp", "avif"];

fn int_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => text(Some(v)),
    }
}

/// `getSummary()` of an effect as plain text (the `image_*_summary` theme
/// hooks of PHP).
#[must_use]
pub fn effect_summary(id: &str, data: &PhpArray) -> String {
    let w = int_text(data.get("width"));
    let h = int_text(data.get("height"));
    let size = || {
        if !w.is_empty() && !h.is_empty() {
            format!("{w}×{h}")
        } else if !w.is_empty() {
            rupal_form::php::to_str(&t("width @width", &[("@width", Value::str(&w))]))
        } else if !h.is_empty() {
            rupal_form::php::to_str(&t("height @height", &[("@height", Value::str(&h))]))
        } else {
            String::new()
        }
    };
    match id {
        "image_resize" => format!("{w}×{h}"),
        "image_scale" => {
            let mut s = size();
            if admin_list::truthy(data.get("upscale")) {
                s.push(' ');
                s.push_str(&rupal_form::php::to_str(&t("(upscaling allowed)", &[])));
            }
            s
        }
        "image_crop" | "image_scale_and_crop" => format!("{w}×{h}"),
        "image_rotate" => {
            let degrees = int_text(data.get("degrees"));
            let mut s = format!("{degrees}°");
            if admin_list::truthy(data.get("random")) {
                s.push_str(&format!(
                    " ({})",
                    rupal_form::php::to_str(&t(
                        "random between -@degrees° and @degrees°",
                        &[("@degrees", Value::str(&degrees.replace('-', "")))],
                    ))
                ));
            }
            let bg = text(data.get("bgcolor"));
            if !bg.is_empty() {
                s.push(' ');
                s.push_str(&rupal_form::php::to_str(&t(
                    "(background color @color)",
                    &[("@color", Value::str(&bg))],
                )));
            }
            s
        }
        "image_convert" | "image_convert_avif" => text(data.get("extension")).to_uppercase(),
        _ => String::new(),
    }
}

async fn load_style(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<(String, PhpArray), PageError> {
    let id = ctx
        .request
        .raw_parameter("image_style")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let style = admin_list::config_object(&request.services.conn, &format!("image.style.{id}"))
        .await?
        .ok_or(PageError::NotFound)?;
    Ok((id, style))
}

/// `ImageStyle::flush()`: the derivatives of the style in every writable
/// stream wrapper (`public://styles/<style>`, `private://styles/<style>`),
/// then the style's cache tag.
///
/// # Errors
///
/// A file system or database error.
pub async fn flush_style(request: &ControllerRequest, style: &str) -> Result<(), String> {
    let settings = &request.services.settings;
    let wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
        settings,
        std::path::PathBuf::new(),
    );
    for scheme in ["public", "private"] {
        if !wrappers.is_valid_scheme(scheme) {
            continue;
        }
        if let Some(dir) = wrappers.realpath(&format!("{scheme}://styles/{style}"))
            && dir.is_dir()
        {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    config_entity::invalidate(
        &request.services.conn,
        &[format!("config:image.style.{style}")],
    )
    .await
}

async fn save_style(
    request: &ControllerRequest,
    values: PhpArray,
    is_new: bool,
) -> Result<(), String> {
    let id = text(values.get("name"));
    let langcode = text(values.get("langcode"));
    config_entity::save(
        &request.services.conn,
        "image_style",
        values,
        &langcode,
        is_new,
    )
    .await?;
    if !is_new {
        // ImageStyle::postSave(): an update flushes the derivatives.
        flush_style(request, &id).await?;
    }
    Ok(())
}

// --------------------------------------------------------------- the list

async fn list_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let mut styles = admin_list::config_entities(&request.services.conn, "image.style.").await?;
    admin_list::sort_config_entities(&mut styles, "label");
    let destination = "/admin/config/media/image-styles";
    let mut header = PhpArray::new();
    header.insert("label", t("Style name", &[]));
    header.insert("operations", t("Operations", &[]));
    let mut rows = PhpArray::new();
    for (id, s) in &styles {
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&text(s.get("label"))));
        let op = |title: &str, route: &str, dest: bool| {
            admin_list::operation(
                t(title, &[]),
                &admin_list::route_url(route, &[("image_style", id)], dest.then_some(destination)),
            )
        };
        let mut ops = vec![("edit", op("Edit", "entity.image_style.edit_form", true))];
        // media_library's `hook_image_style_access()` forbids the delete
        // of its fallback style.
        if !(id == "media_library" && ctx.module_exists("media_library")) {
            ops.push((
                "delete",
                op("Delete", "entity.image_style.delete_form", true),
            ));
        }
        ops.push(("flush", op("Flush", "entity.image_style.flush_form", false)));
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.push(Value::Array(row));
    }
    let add =
        rupal_page::config_form::route_path(ctx, &request.services.routes, "image.style_add")?;
    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t(
            "There are currently no styles. <a href=\":url\">Add a new one</a>.",
            &[(":url", Value::str(&add))],
        ),
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:image_style_list"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&arr(&[("table", Value::Array(table))]))
}

rupal_page::request_controller!(
    /// `entity_list.image_style` (`entity.image_style.collection`).
    ImageStyleListController,
    "entity_list.image_style",
    |ctx, request| { list_page(ctx, request).await }
);

// ------------------------------------------------------ add and edit forms

/// `ImageStyleAddForm` and `ImageStyleEditForm`.
#[derive(Debug, Clone)]
pub struct ImageStyleForm {
    /// The style (empty for a new one).
    pub values: PhpArray,
    /// Whether the style is new.
    pub is_new: bool,
    /// The site's default language.
    pub langcode: String,
    /// The request (save, flush).
    pub request: Arc<ControllerRequest>,
    /// The active theme (element info of the operations).
    pub theme: String,
}

impl ImageStyleForm {
    fn effects(&self) -> Vec<(String, PhpArray)> {
        let mut e: Vec<(String, PhpArray)> = self
            .values
            .get("effects")
            .and_then(Value::as_array)
            .map(|e| {
                e.iter()
                    .filter_map(|(k, v)| Some((rupal_form::php::key_str(k), v.as_array()?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        e.sort_by_key(|(_, v)| v.get("weight").and_then(Value::as_int).unwrap_or(0));
        e
    }

    fn name(&self) -> String {
        text(self.values.get("name"))
    }
}

#[async_trait]
impl FormInterface for ImageStyleForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "image_style_add_form".into()
        } else {
            "image_style_edit_form".into()
        }
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = text(self.values.get("label"));
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Image style name", &[])),
                ("#default_value", Value::str(&label)),
                ("#required", Value::Bool(true)),
            ])),
        );
        form.insert(
            "name",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                (
                    "#machine_name",
                    Value::Array(arr(&[("exists", Value::str(EXISTS))])),
                ),
                ("#default_value", Value::str(&self.name())),
                ("#required", Value::Bool(true)),
                ("#disabled", Value::Bool(!self.is_new)),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                (
                    "#value",
                    t(
                        if self.is_new {
                            "Create new style"
                        } else {
                            "Save"
                        },
                        &[],
                    ),
                ),
                ("#button_type", Value::str("primary")),
            ])),
        );
        if self.is_new {
            form.insert("actions", Value::Array(actions));
            return Ok(form);
        }
        form.insert(
            "#title",
            t("Edit style %name", &[("%name", Value::str(&label))]),
        );
        form.insert("#tree", Value::Bool(true));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            (
                "#header",
                Value::Array({
                    let mut h = PhpArray::new();
                    h.push(t("Effect", &[]));
                    h.push(t("Weight", &[]));
                    h.push(t("Operations", &[]));
                    h
                }),
            ),
            (
                "#tabledrag",
                Value::Array(arr(&[(
                    "0",
                    Value::Array(arr(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("image-effect-order-weight")),
                    ])),
                )])),
            ),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("image-style-effects"))])),
            ),
            (
                "#empty",
                t(
                    "There are currently no effects in this style. Add one by selecting an option below.",
                    &[],
                ),
            ),
            ("#weight", Value::Int(5)),
        ]);
        let style = self.name();
        for (uuid, effect) in self.effects() {
            let id = text(effect.get("id"));
            let def = effect_definition(&id);
            let elabel = def.map_or(id.as_str(), |d| d.label);
            let data = effect
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let summary = effect_summary(&id, &data);
            let weight = effect.get("weight").and_then(Value::as_int).unwrap_or(0);
            let mut links = PhpArray::new();
            if def.is_some_and(|d| d.configurable) {
                links.insert(
                    "edit",
                    admin_list::operation(
                        t("Edit", &[]),
                        &admin_list::route_url(
                            "image.effect_edit_form",
                            &[("image_style", &style), ("image_effect", &uuid)],
                            None,
                        ),
                    ),
                );
            }
            links.insert(
                "delete",
                admin_list::operation(
                    t("Delete", &[]),
                    &admin_list::route_url(
                        "image.effect_delete",
                        &[("image_style", &style), ("image_effect", &uuid)],
                        None,
                    ),
                ),
            );
            let mut ops = arr(&[
                ("#type", Value::str("operations")),
                ("#links", Value::Array(links)),
            ]);
            rupal_form::admin_elements::with_element_info(&mut ops, "operations", &self.theme);
            let effect_cell = arr(&[
                ("#tree", Value::Bool(false)),
                (
                    "data",
                    Value::Array(arr(&[
                        (
                            "label",
                            Value::Array(arr(&[("#plain_text", Value::str(elabel))])),
                        ),
                        (
                            "summary",
                            Value::Array(arr(&[(
                                "#plain_text",
                                Value::str(&if summary.is_empty() {
                                    String::new()
                                } else {
                                    format!(" {summary}")
                                }),
                            )])),
                        ),
                    ])),
                ),
            ]);
            let row = arr(&[
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["draggable"]))])),
                ),
                ("#weight", Value::Int(weight)),
                ("effect", Value::Array(effect_cell)),
                (
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#title",
                            t("Weight for @title", &[("@title", Value::str(elabel))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::Int(weight)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["image-effect-order-weight"]))])),
                        ),
                    ])),
                ),
                ("operations", Value::Array(ops)),
            ]);
            table.insert(uuid.as_str(), Value::Array(row));
        }
        let mut options = PhpArray::new();
        let mut sorted: Vec<&EffectDefinition> = EFFECTS.iter().collect();
        sorted.sort_by_key(|d| d.label.to_lowercase());
        for d in sorted {
            options.insert(d.id, t(d.label, &[]));
        }
        let count = i64::try_from(self.effects().len()).unwrap_or(0);
        let new_row = arr(&[
            ("#tree", Value::Bool(false)),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["draggable"]))])),
            ),
            (
                "effect",
                Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[
                        (
                            "new",
                            Value::Array(arr(&[
                                ("#type", Value::str("select")),
                                ("#title", t("Effect", &[])),
                                ("#title_display", Value::str("invisible")),
                                ("#options", Value::Array(options)),
                                ("#empty_option", t("Select a new effect", &[])),
                            ])),
                        ),
                        (
                            "add",
                            Value::Array(arr(&[
                                ("#type", Value::str("submit")),
                                ("#value", t("Add", &[])),
                                ("#validate", list(&["::effectValidate"])),
                                // PHP: `::submitForm` (builds the entity),
                                // then `::effectSave` (saves it first).
                                ("#submit", list(&["::effectSave"])),
                            ])),
                        ),
                    ])),
                )])),
            ),
            (
                "weight",
                Value::Array(arr(&[
                    ("#type", Value::str("weight")),
                    ("#title", t("Weight for new effect", &[])),
                    ("#title_display", Value::str("invisible")),
                    ("#default_value", Value::Int(count + 1)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["image-effect-order-weight"]))])),
                    ),
                ])),
            ),
            (
                "operations",
                Value::Array(arr(&[("data", Value::Array(PhpArray::new()))])),
            ),
        ]);
        table.insert("new", Value::Array(new_row));
        form.insert("effects", Value::Array(table));
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = rupal_form::FormError::Database;
        let mut values = self.values.clone();
        if self.is_new {
            values.insert("name", Value::str(&text(state.get_value("name"))));
            values.insert("effects", Value::Array(PhpArray::new()));
            values.insert("langcode", Value::str(&self.langcode));
        }
        values.insert("label", Value::str(&text(state.get_value("label"))));
        // ImageStyleEditForm::updateEffectWeights().
        if let Some(Value::Array(weights)) = state.get_value("effects").cloned()
            && let Some(Value::Array(effects)) = values.get_mut("effects")
        {
            for (uuid, w) in weights.iter() {
                if let (Some(Value::Array(e)), Some(Value::Array(w))) =
                    (effects.get_mut(uuid.clone()), Some(w))
                    && let Some(weight) = w.get("weight")
                {
                    e.insert(
                        "weight",
                        Value::Int(rupal_form::php::to_str(weight).parse().unwrap_or(0)),
                    );
                }
            }
        }
        save_style(&self.request, values, self.is_new)
            .await
            .map_err(err)?;
        let name = text(state.get_value("name"));
        let label = text(state.get_value("label"));
        if self.is_new {
            ctx.messenger.add_message(
                t("Style %name was created.", &[("%name", Value::str(&label))]),
                "status",
            );
        } else {
            ctx.messenger
                .add_message(t("Changes to the style have been saved.", &[]), "status");
        }
        let style = if self.is_new { name } else { self.name() };
        let mut p = PhpArray::new();
        p.insert("image_style", Value::str(&style));
        state.set_redirect("entity.image_style.edit_form", p);
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => Ok(()),
            // ImageStyleEditForm::effectValidate().
            "effectValidate" => {
                if text(state.get_value("new")).is_empty() {
                    state.set_error_by_name("new", t("Select an effect to add.", &[]))?;
                }
                Ok(())
            }
            // ImageStyleEditForm::effectSave().
            "effectSave" => {
                // `$this->save()`: the style with the submitted label and
                // weights, "Changes to the style have been saved.".
                self.submit_form(form, state, ctx).await?;
                let id = text(state.get_value("new"));
                let weight = text(state.get_value("weight"));
                let style = self.name();
                if effect_definition(&id).is_some_and(|d| d.configurable) {
                    let mut p = PhpArray::new();
                    p.insert("image_style", Value::str(&style));
                    p.insert("image_effect", Value::str(&id));
                    let mut options = PhpArray::new();
                    options.insert(
                        "query",
                        Value::Array(arr(&[("weight", Value::str(&weight))])),
                    );
                    state.redirect = Some(rupal_routing::Url::from_route(
                        "image.effect_add_form",
                        p,
                        options,
                    ));
                    // $form_state->setIgnoreDestination().
                    state.ignore_destination = true;
                    return Ok(());
                }
                // A non-configurable effect is added at once.
                let fresh = admin_list::config_object(
                    &self.request.services.conn,
                    &format!("image.style.{style}"),
                )
                .await
                .map_err(|e| rupal_form::FormError::Database(e.to_string()))?
                .unwrap_or_default();
                let mut values = fresh;
                add_effect(
                    &mut values,
                    &id,
                    weight.parse().unwrap_or(0),
                    PhpArray::new(),
                );
                save_style(&self.request, values, false)
                    .await
                    .map_err(rupal_form::FormError::Database)?;
                ctx.messenger.add_message(
                    t("The image effect was successfully applied.", &[]),
                    "status",
                );
                let mut p = PhpArray::new();
                p.insert("image_style", Value::str(&style));
                state.set_redirect("entity.image_style.edit_form", p);
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `ImageStyle::addImageEffect()`: a new effect with a UUID, appended.
/// Returns the UUID.
pub fn add_effect(style: &mut PhpArray, id: &str, weight: i64, data: PhpArray) -> String {
    let uuid = rupal_component::uuid::generate();
    let mut effects = style
        .get("effects")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    effects.insert(
        uuid.as_str(),
        Value::Array(arr(&[
            ("uuid", Value::str(&uuid)),
            ("id", Value::str(id)),
            ("weight", Value::Int(weight)),
            ("data", Value::Array(data)),
        ])),
    );
    style.insert("effects", Value::Array(effects));
    uuid
}

fn site_langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

async fn style_form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let values = if is_new {
        PhpArray::new()
    } else {
        load_style(ctx, request).await?.1
    };
    let form = ImageStyleForm {
        values,
        is_new,
        langcode: site_langcode(ctx),
        request: Arc::clone(request),
        theme: ctx.theme.clone(),
    };
    let existing: Vec<String> = admin_list::config_entities(&request.services.conn, "image.style.")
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
    /// `entity_form.image_style.add` (`image.style_add`).
    ImageStyleAddController,
    "entity_form.image_style.add",
    |ctx, request| { style_form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `entity_form.image_style.edit` (`entity.image_style.edit_form`).
    ImageStyleEditController,
    "entity_form.image_style.edit",
    |ctx, request| { style_form_page(ctx, request, false).await }
);

// ------------------------------------------------- delete and flush forms

rupal_page::request_controller!(
    /// `entity_form.image_style.delete` (`entity.image_style.delete_form`).
    ImageStyleDeleteController,
    "entity_form.image_style.delete",
    |ctx, request| { crate::delete::page(ctx, request).await }
);

/// `ImageStyleFlushForm`.
#[derive(Debug, Clone)]
pub struct ImageStyleFlushForm {
    /// The style ID.
    pub id: String,
    /// Its label.
    pub label: String,
    /// The request.
    pub request: Arc<ControllerRequest>,
}

#[async_trait]
impl FormInterface for ImageStyleFlushForm {
    fn form_id(&self) -> String {
        "image_style_flush_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = rupal_routing::Url::from_route(COLLECTION, PhpArray::new(), PhpArray::new());
        let mut form = config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to apply the updated %name image effect to all images?",
                &[("%name", Value::str(&self.label))],
            ),
            t("Flush", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "This operation does not change the original images but the copies created for this style will be recreated.",
                    &[],
                ),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        flush_style(&self.request, &self.id)
            .await
            .map_err(rupal_form::FormError::Database)?;
        ctx.messenger.add_message(
            t(
                "The image style %name has been flushed.",
                &[("%name", Value::str(&self.label))],
            ),
            "status",
        );
        state.set_redirect(COLLECTION, PhpArray::new());
        Ok(())
    }
}

rupal_page::request_controller!(
    /// `entity_form.image_style.flush` (`entity.image_style.flush_form`).
    ImageStyleFlushController,
    "entity_form.image_style.flush",
    |ctx, request| {
        let (id, style) = load_style(ctx, request).await?;
        let form = ImageStyleFlushForm {
            id,
            label: text(style.get("label")),
            request: Arc::clone(request),
        };
        admin_list::form(&form, ctx, request).await
    }
);

// ----------------------------------------------------------- effect forms

/// `ImageEffectAddForm`/`ImageEffectEditForm` of a configurable effect.
#[derive(Debug, Clone)]
pub struct ImageEffectForm {
    /// The style ID.
    pub style: String,
    /// The style's values.
    pub values: PhpArray,
    /// The effect plugin.
    pub definition: &'static EffectDefinition,
    /// The effect's UUID (`None`: a new effect).
    pub uuid: Option<String>,
    /// The effect's configuration (`data`).
    pub data: PhpArray,
    /// The weight (`?weight=` of a new effect).
    pub weight: i64,
    /// The request.
    pub request: Arc<ControllerRequest>,
}

fn number(title: &str, value: Option<&Value>, required: bool) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("number")),
        ("#title", t(title, &[])),
        ("#default_value", value.cloned().unwrap_or(Value::Null)),
        (
            "#field_suffix",
            Value::str(&format!(" {}", rupal_form::php::to_str(&t("pixels", &[])))),
        ),
        ("#required", Value::Bool(required)),
        ("#min", Value::Int(1)),
    ]))
}

/// The default configuration of an effect.
#[must_use]
pub fn default_configuration(id: &str) -> PhpArray {
    match id {
        "image_resize" => arr(&[("width", Value::Null), ("height", Value::Null)]),
        "image_scale" => arr(&[
            ("width", Value::Null),
            ("height", Value::Null),
            ("upscale", Value::Bool(false)),
        ]),
        "image_crop" | "image_scale_and_crop" => arr(&[
            ("width", Value::Null),
            ("height", Value::Null),
            ("anchor", Value::str("center-center")),
        ]),
        "image_rotate" => arr(&[
            ("degrees", Value::Int(0)),
            ("bgcolor", Value::Null),
            ("random", Value::Bool(false)),
        ]),
        "image_convert" | "image_convert_avif" => arr(&[("extension", Value::Null)]),
        _ => PhpArray::new(),
    }
}

/// The schema cast of an effect's `data` (`image.effect.<id>`: the
/// dimensions and degrees are integers or `NULL` when empty, the flags
/// booleans, the rest strings).
pub fn cast_effect_data(data: &mut PhpArray) {
    let keys: Vec<String> = data
        .iter()
        .map(|(k, _)| rupal_form::php::key_str(k))
        .collect();
    for k in keys {
        let v = data.get(k.as_str()).cloned().unwrap_or(Value::Null);
        let s = match &v {
            Value::Null => None,
            other => Some(text(Some(other))),
        };
        let cast = match k.as_str() {
            "width" | "height" | "degrees" => match s.as_deref().map(str::trim) {
                None | Some("") => Value::Null,
                Some(n) => n.parse::<i64>().map_or(Value::Null, Value::Int),
            },
            "upscale" | "random" => Value::Bool(admin_list::truthy(Some(&v))),
            _ => s.map_or(Value::Null, |s| Value::str(&s)),
        };
        data.insert(k.as_str(), cast);
    }
}

#[async_trait]
impl FormInterface for ImageEffectForm {
    fn form_id(&self) -> String {
        "image_effect_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let d = &self.data;
        let mut data = PhpArray::new();
        match self.definition.id {
            "image_resize" | "image_scale" | "image_crop" | "image_scale_and_crop" => {
                let required = self.definition.id != "image_scale";
                data.insert("width", number("Width", d.get("width"), required));
                data.insert("height", number("Height", d.get("height"), required));
                if self.definition.id == "image_scale" {
                    data.insert(
                        "upscale",
                        Value::Array(arr(&[
                            ("#type", Value::str("checkbox")),
                            (
                                "#default_value",
                                d.get("upscale").cloned().unwrap_or(Value::Bool(false)),
                            ),
                            ("#title", t("Allow Upscaling", &[])),
                            (
                                "#description",
                                t(
                                    "Let scale make images larger than their original size.",
                                    &[],
                                ),
                            ),
                        ])),
                    );
                }
                if matches!(self.definition.id, "image_crop" | "image_scale_and_crop") {
                    let mut options = PhpArray::new();
                    for (k, label) in [
                        ("left-top", "Top left"),
                        ("center-top", "Top center"),
                        ("right-top", "Top right"),
                        ("left-center", "Center left"),
                        ("center-center", "Center"),
                        ("right-center", "Center right"),
                        ("left-bottom", "Bottom left"),
                        ("center-bottom", "Bottom center"),
                        ("right-bottom", "Bottom right"),
                    ] {
                        options.insert(k, t(label, &[]));
                    }
                    data.insert(
                        "anchor",
                        Value::Array(arr(&[
                            ("#type", Value::str("radios")),
                            ("#title", t("Anchor", &[])),
                            ("#options", Value::Array(options)),
                            (
                                "#default_value",
                                d.get("anchor")
                                    .cloned()
                                    .unwrap_or(Value::str("center-center")),
                            ),
                            (
                                "#description",
                                t(
                                    "The part of the image that will be retained during the crop.",
                                    &[],
                                ),
                            ),
                        ])),
                    );
                }
            }
            "image_rotate" => {
                data.insert(
                    "degrees",
                    Value::Array(arr(&[
                        ("#type", Value::str("number")),
                        ("#default_value", d.get("degrees").cloned().unwrap_or(Value::Int(0))),
                        ("#title", t("Rotation angle", &[])),
                        (
                            "#description",
                            t(
                                "The number of degrees the image should be rotated. Positive numbers are clockwise, negative are counter-clockwise.",
                                &[],
                            ),
                        ),
                        ("#field_suffix", Value::str("°")),
                        ("#required", Value::Bool(true)),
                    ])),
                );
                data.insert(
                    "bgcolor",
                    Value::Array(arr(&[
                        ("#type", Value::str("textfield")),
                        ("#default_value", d.get("bgcolor").cloned().unwrap_or(Value::Null)),
                        ("#title", t("Background color", &[])),
                        (
                            "#description",
                            t(
                                "The background color to use for exposed areas of the image. Use web-style hex colors (#FFFFFF for white, #000000 for black). Leave blank for transparency on image types that support it.",
                                &[],
                            ),
                        ),
                        ("#size", Value::Int(7)),
                        ("#maxlength", Value::Int(7)),
                    ])),
                );
                data.insert(
                    "random",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkbox")),
                        ("#default_value", d.get("random").cloned().unwrap_or(Value::Bool(false))),
                        ("#title", t("Randomize", &[])),
                        (
                            "#description",
                            t(
                                "Randomize the rotation angle for each image. The angle specified above is used as a maximum.",
                                &[],
                            ),
                        ),
                    ])),
                );
            }
            _ => {
                let mut options = PhpArray::new();
                for e in TOOLKIT_EXTENSIONS {
                    options.insert(e, Value::str(&e.to_uppercase()));
                }
                data.insert(
                    "extension",
                    Value::Array(arr(&[
                        ("#type", Value::str("select")),
                        ("#title", t("Convert to", &[])),
                        (
                            "#default_value",
                            d.get("extension").cloned().unwrap_or(Value::Null),
                        ),
                        ("#required", Value::Bool(true)),
                        ("#options", Value::Array(options)),
                    ])),
                );
            }
        }
        data.insert("#tree", Value::Bool(true));
        form.insert("data", Value::Array(data));
        form.insert(
            "weight",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(self.weight)),
            ])),
        );
        let style_label = text(self.values.get("label"));
        let is_new = self.uuid.is_none();
        form.insert(
            "#title",
            if is_new {
                t(
                    "Add %label effect to style %style",
                    &[
                        ("%label", Value::str(self.definition.label)),
                        ("%style", Value::str(&style_label)),
                    ],
                )
            } else {
                t(
                    "Edit %label effect on style %style",
                    &[
                        ("%label", Value::str(self.definition.label)),
                        ("%style", Value::str(&style_label)),
                    ],
                )
            },
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                (
                    "#value",
                    t(
                        if is_new {
                            "Add effect"
                        } else {
                            "Update effect"
                        },
                        &[],
                    ),
                ),
                ("#button_type", Value::str("primary")),
            ])),
        );
        let cancel = admin_list::route_url(
            "entity.image_style.edit_form",
            &[("image_style", &self.style)],
            None,
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Cancel", &[])),
                ("#url", rupal_theme::values::url_value(&cancel)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button"]))])),
                ),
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
        let data = state
            .get_value("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let empty = |k: &str| text(data.get(k)).is_empty();
        if self.definition.id == "image_scale" && empty("width") && empty("height") {
            state.set_error_by_name("data", t("Width and height can not both be blank.", &[]))?;
        }
        if self.definition.id == "image_rotate" && !empty("bgcolor") {
            let c = text(data.get("bgcolor"));
            let hex = c.trim_start_matches('#');
            if !(matches!(hex.len(), 3 | 6) && hex.chars().all(|ch| ch.is_ascii_hexdigit())) {
                state.set_error_by_name(
                    "data][bgcolor",
                    t("Background color must be a hexadecimal color value.", &[]),
                )?;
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
        let submitted = state
            .get_value("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // submitConfigurationForm(): the plugin's keys from the values.
        let mut data = default_configuration(self.definition.id);
        let keys: Vec<String> = data
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        for k in keys {
            if let Some(v) = submitted.get(k.as_str()) {
                data.insert(k.as_str(), v.clone());
            }
        }
        cast_effect_data(&mut data);
        let weight: i64 = text(state.get_value("weight"))
            .parse()
            .unwrap_or(self.weight);
        let mut values = self.values.clone();
        match &self.uuid {
            None => {
                add_effect(&mut values, self.definition.id, weight, data);
            }
            Some(uuid) => {
                if let Some(Value::Array(effects)) = values.get_mut("effects")
                    && let Some(Value::Array(e)) = effects.get_mut(uuid.as_str())
                {
                    e.insert("data", Value::Array(data));
                    e.insert("weight", Value::Int(weight));
                }
            }
        }
        save_style(&self.request, values, false)
            .await
            .map_err(rupal_form::FormError::Database)?;
        ctx.messenger.add_message(
            t("The image effect was successfully applied.", &[]),
            "status",
        );
        let mut p = PhpArray::new();
        p.insert("image_style", Value::str(&self.style));
        state.set_redirect("entity.image_style.edit_form", p);
        Ok(())
    }
}

async fn effect_form_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let (style, values) = load_style(ctx, request).await?;
    let effect = ctx
        .request
        .raw_parameter("image_effect")
        .unwrap_or_default()
        .to_owned();
    let (definition, uuid, data, weight) = if is_new {
        let def = effect_definition(&effect).ok_or(PageError::NotFound)?;
        let count = values
            .get("effects")
            .and_then(Value::as_array)
            .map_or(0, PhpArray::len);
        let weight = request
            .query
            .get("weight")
            .map(|w| rupal_form::php::to_str(w).parse().unwrap_or(0))
            .unwrap_or_else(|| i64::try_from(count).unwrap_or(0));
        (def, None, default_configuration(&effect), weight)
    } else {
        let e = values
            .get("effects")
            .and_then(Value::as_array)
            .and_then(|e| e.get(effect.as_str()))
            .and_then(Value::as_array)
            .cloned()
            .ok_or(PageError::NotFound)?;
        let def = effect_definition(&text(e.get("id"))).ok_or(PageError::NotFound)?;
        let mut data = default_configuration(def.id);
        if let Some(Value::Array(d)) = e.get("data") {
            for (k, v) in d.iter() {
                data.insert(k.clone(), v.clone());
            }
        }
        (
            def,
            Some(effect),
            data,
            e.get("weight").and_then(Value::as_int).unwrap_or(0),
        )
    };
    if !definition.configurable {
        return Err(PageError::NotFound);
    }
    let form = ImageEffectForm {
        style,
        values,
        definition,
        uuid,
        data,
        weight,
        request: Arc::clone(request),
    };
    admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `ImageEffectAddForm` (`image.effect_add_form`).
    ImageEffectAddController,
    "Drupal\\image\\Form\\ImageEffectAddForm",
    |ctx, request| { effect_form_page(ctx, request, true).await }
);

rupal_page::request_controller!(
    /// `ImageEffectEditForm` (`image.effect_edit_form`).
    ImageEffectEditController,
    "Drupal\\image\\Form\\ImageEffectEditForm",
    |ctx, request| { effect_form_page(ctx, request, false).await }
);

/// `ImageEffectDeleteForm`.
#[derive(Debug, Clone)]
pub struct ImageEffectDeleteForm {
    /// The style ID.
    pub style: String,
    /// The style's values.
    pub values: PhpArray,
    /// The effect UUID.
    pub uuid: String,
    /// The effect's label.
    pub label: String,
    /// The request.
    pub request: Arc<ControllerRequest>,
}

#[async_trait]
impl FormInterface for ImageEffectDeleteForm {
    fn form_id(&self) -> String {
        "image_effect_delete_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = admin_list::route_url(
            "entity.image_style.edit_form",
            &[("image_style", &self.style)],
            None,
        );
        Ok(config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @effect effect from the %style style?",
                &[
                    ("%style", Value::str(&text(self.values.get("label")))),
                    ("@effect", Value::str(&self.label)),
                ],
            ),
            t("Delete", &[]),
            &cancel,
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut values = self.values.clone();
        if let Some(Value::Array(effects)) = values.get_mut("effects") {
            effects.remove(self.uuid.as_str());
        }
        save_style(&self.request, values, false)
            .await
            .map_err(rupal_form::FormError::Database)?;
        ctx.messenger.add_message(
            t(
                "The image effect %name has been deleted.",
                &[("%name", Value::str(&self.label))],
            ),
            "status",
        );
        let mut p = PhpArray::new();
        p.insert("image_style", Value::str(&self.style));
        state.set_redirect("entity.image_style.edit_form", p);
        Ok(())
    }
}

rupal_page::request_controller!(
    /// `ImageEffectDeleteForm` (`image.effect_delete`).
    ImageEffectDeleteController,
    "Drupal\\image\\Form\\ImageEffectDeleteForm",
    |ctx, request| {
        let (style, values) = load_style(ctx, request).await?;
        let uuid = ctx.request.raw_parameter("image_effect").unwrap_or_default().to_owned();
        let e = values
            .get("effects")
            .and_then(Value::as_array)
            .and_then(|e| e.get(uuid.as_str()))
            .and_then(Value::as_array)
            .cloned()
            .ok_or(PageError::NotFound)?;
        let id = text(e.get("id"));
        let form = ImageEffectDeleteForm {
            style,
            values,
            uuid,
            label: effect_definition(&id).map_or(id.clone(), |d| d.label.to_owned()),
            request: Arc::clone(request),
        };
        admin_list::form(&form, ctx, request).await
    }
);

/// `ImageHooks::help()` (`help.page.image`
/// 5, `crate::help::page()`).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    let p = |s: String| Some(format!("<p>{s}</p>"));
    Ok(match args.route_name {
        "help.page.image" => Some(crate::help::page(&*args)),
        "entity.image_style.collection" => p(rupal_page::help::t(
            "Image styles commonly provide thumbnail sizes by scaling and cropping images, but can also add various effects before an image is displayed. When an image is displayed with a style, a new file is created and the original image is left unchanged.",
            &[],
        )),
        "image.effect_add_form" => effect_definition(args.raw("image_effect"))
            .map(|d| format!("<p>{}</p>", rupal_form::php::to_str(&t(d.description, &[])))),
        "image.effect_edit_form" => {
            // The plugin of the effect UUID of the route.
            let style = args.raw("image_style");
            args.ctx
                .config
                .get(&format!("image.style.{style}"))
                .and_then(|s| s.get("effects"))
                .and_then(Value::as_array)
                .and_then(|e| e.get(args.raw("image_effect")))
                .and_then(Value::as_array)
                .and_then(|e| effect_definition(&text(e.get("id"))))
                .map(|d| format!("<p>{}</p>", rupal_form::php::to_str(&t(d.description, &[]))))
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries() {
        let d = arr(&[
            ("width", Value::Int(220)),
            ("height", Value::Int(220)),
            ("upscale", Value::Bool(true)),
        ]);
        assert_eq!(
            effect_summary("image_scale", &d),
            "220×220 (upscaling allowed)"
        );
        let d = arr(&[
            ("width", Value::Int(480)),
            ("height", Value::Null),
            ("upscale", Value::Bool(false)),
        ]);
        assert_eq!(effect_summary("image_scale", &d), "width 480");
        assert_eq!(
            effect_summary("image_convert", &arr(&[("extension", Value::str("webp"))])),
            "WEBP"
        );
        assert_eq!(effect_summary("image_desaturate", &PhpArray::new()), "");
    }

    #[test]
    fn effect_data_is_cast_like_the_schema() {
        let mut d = arr(&[
            ("width", Value::str("120")),
            ("height", Value::str("")),
            ("upscale", Value::str("1")),
            ("extension", Value::str("webp")),
        ]);
        cast_effect_data(&mut d);
        assert_eq!(d.get("width"), Some(&Value::Int(120)));
        assert_eq!(d.get("height"), Some(&Value::Null));
        assert_eq!(d.get("upscale"), Some(&Value::Bool(true)));
        assert_eq!(d.get("extension"), Some(&Value::str("webp")));
    }

    #[test]
    fn new_effects_are_appended_with_a_uuid() {
        let mut style = arr(&[("effects", Value::Array(PhpArray::new()))]);
        let a = add_effect(
            &mut style,
            "image_scale",
            1,
            default_configuration("image_scale"),
        );
        let b = add_effect(&mut style, "image_desaturate", 0, PhpArray::new());
        let effects = style
            .get("effects")
            .and_then(Value::as_array)
            .expect("effects");
        let keys: Vec<String> = effects
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        assert_eq!(keys, [a, b]);
    }
}
