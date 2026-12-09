//! The rows of views on `media_field_data` (the `media` view of
//! `/admin/content/media`): the `thumbnail`
//! (`image` formatter), `name` (link to the entity), `bundle` (media type
//! label), `uid` (author link), `status` (custom boolean labels) and
//! `changed` (`timestamp`) entity fields and the `entity_operations` field.

use std::collections::HashMap;

use rupal_form::php;
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::executable::ViewExecutable;
use crate::handlers::FieldPlugin;
use crate::render::{NodeRow, field_theme};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn s(v: &str) -> Value {
    Value::str(v)
}

/// One media item of the result.
#[derive(Debug, Clone, Default)]
pub struct MediaRow {
    /// `mid`.
    pub mid: i64,
    /// `name`.
    pub name: String,
    /// `bundle`.
    pub bundle: String,
    /// `uid` and the author's name.
    pub uid: i64,
    /// The author's account name.
    pub author: String,
    /// `status`.
    pub status: bool,
    /// `changed`.
    pub changed: i64,
    /// `langcode`.
    pub langcode: String,
    /// The thumbnail item (`target_id`, `alt`, `title`, `width`, `height`)
    /// with the file URI (`uri`).
    pub thumbnail: PhpArray,
}

/// Loads the media items of the result rows.
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, MediaRow>, rupal_database::Error> {
    let rows: Vec<(i64, Option<String>)> = ids.iter().map(|id| (*id, None)).collect();
    Ok(load_translation_rows(conn, &rows)
        .await?
        .into_iter()
        .map(|r| (r.mid, r))
        .collect())
}

/// Loads the media items of the result rows in the row's translation
/// (`TranslationLanguageRenderer`: the row's `langcode` on a multilingual
/// site; the default translation without one), in result order.
///
/// # Errors
///
/// A database error.
pub async fn load_translation_rows(
    conn: &rupal_database::Connection,
    ids: &[(i64, Option<String>)],
) -> Result<Vec<MediaRow>, rupal_database::Error> {
    let mut out = Vec::new();
    for (id, langcode) in ids {
        let (condition, args) = match langcode {
            Some(l) => (
                "m.[langcode] = :l",
                rupal_database::args![":mid" => *id, ":l" => l.clone()],
            ),
            None => (
                "m.[default_langcode] = 1",
                rupal_database::args![":mid" => *id],
            ),
        };
        let rows = conn
            .fetch_all(
                &format!("SELECT m.[mid], m.[name], m.[bundle], m.[uid], m.[status], m.[changed], m.[langcode], m.[thumbnail__target_id], m.[thumbnail__alt], m.[thumbnail__title], m.[thumbnail__width], m.[thumbnail__height], f.[uri], u.[name] AS [author] FROM {{media_field_data}} m LEFT JOIN {{file_managed}} f ON f.[fid] = m.[thumbnail__target_id] LEFT JOIN {{users_field_data}} u ON u.[uid] = m.[uid] AND u.[default_langcode] = 1 WHERE m.[mid] = :mid AND {condition}"),
                &args,
            )
            .await?;
        let Some(row) = rows.first() else { continue };
        let get = |c: &str| row.get(c).cloned().unwrap_or(rupal_database::Value::Null);
        let text = |c: &str| get(c).to_php_string().unwrap_or_default();
        let mut thumbnail = PhpArray::new();
        for (key, column) in [
            ("target_id", "thumbnail__target_id"),
            ("alt", "thumbnail__alt"),
            ("title", "thumbnail__title"),
            ("width", "thumbnail__width"),
            ("height", "thumbnail__height"),
        ] {
            thumbnail.insert(
                key,
                get(column)
                    .to_php_string()
                    .map_or(Value::Null, |v| Value::str(&v)),
            );
        }
        thumbnail.insert("uri", s(&text("uri")));
        out.push(MediaRow {
            mid: *id,
            name: text("name"),
            bundle: text("bundle"),
            uid: get("uid").as_i64().unwrap_or(0),
            author: text("author"),
            status: text("status") == "1",
            changed: get("changed").as_i64().unwrap_or(0),
            langcode: text("langcode"),
            thumbnail,
        });
    }
    Ok(out)
}

/// `content_translation_translate_access()` for a media item, the part
/// that does not depend on the user's entity access: a multilingual site,
/// content translation on for the bundle (`language.content_settings.
/// media.<bundle>`), a language that is not locked, and one of the
/// translation permissions.
fn translate_access(ctx: &PageContext, row: &MediaRow) -> bool {
    if !ctx.module_exists("content_translation") || !ctx.request.language.multilingual {
        return false;
    }
    let enabled = ctx
        .config
        .get(&format!("language.content_settings.media.{}", row.bundle))
        .and_then(|c| match c.get("third_party_settings") {
            Some(Value::Array(t)) => match t.get("content_translation") {
                Some(Value::Array(ct)) => ct.get("enabled").cloned(),
                _ => None,
            },
            _ => None,
        })
        .is_some_and(|v| rupal_typed_data::php::to_bool(&v));
    let locked = matches!(row.langcode.as_str(), "und" | "zxx" | "");
    enabled
        && !locked
        && [
            "create content translations",
            "update content translations",
            "delete content translations",
            "translate editable entities",
        ]
        .iter()
        .any(|p| ctx.account.has_permission(p))
}

/// `$media->toUrl($rel)` with the entity language and the operation
/// options.
fn entity_url(
    route: &str,
    row: &MediaRow,
    destination: Option<&str>,
    aria: Option<&str>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    p.insert("media", Value::Int(row.mid));
    let langcode = if row.langcode.is_empty() {
        "en"
    } else {
        row.langcode.as_str()
    };
    let mut options = arr(&[("language", s(langcode))]);
    if let Some(d) = destination {
        options.insert("query", Value::Array(arr(&[("destination", s(d))])));
    }
    if let Some(a) = aria {
        options.insert("attributes", Value::Array(arr(&[("aria-label", s(a))])));
    }
    rupal_routing::Url::from_route(route, p, options)
}

fn operation(title: &str, url: &rupal_routing::Url, attributes: Option<PhpArray>) -> Value {
    let mut item = arr(&[
        ("title", rupal_form::php::t(title, &[])),
        ("url", rupal_theme::values::url_value(url)),
    ]);
    if let Some(a) = attributes {
        item.insert("attributes", Value::Array(a));
    }
    Value::Array(item)
}

fn field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field_id: &str,
    plugin: FieldPlugin,
    row: &MediaRow,
    destination: &str,
) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    match plugin {
        // The checkbox of the views form (`place_bulk_form_fields()`) in the
        // `fields` row; the table style places it in its cell.
        FieldPlugin::BulkForm if view.style != "table" => Some(PhpArray::new()),
        // MediaLibrarySelectForm: the checkbox of the views form
        // (`place_select_form_fields()`).
        FieldPlugin::MediaLibrarySelectForm => Some(PhpArray::new()),
        FieldPlugin::EntityOperations => {
            let mut links = PhpArray::new();
            let edit = entity_url(
                "entity.media.edit_form",
                row,
                Some(destination),
                Some(&format!("Edit {}", row.name)),
            );
            links.insert("edit", operation("Edit", &edit, None));
            // ContentTranslationHooks::entityOperation(): `translate`
            // (weight 50, between edit and delete).
            if translate_access(ctx, row) {
                let translate = entity_url(
                    "entity.media.content_translation_overview",
                    row,
                    Some(destination),
                    None,
                );
                links.insert("translate", operation("Translate", &translate, None));
            }
            let delete = entity_url(
                "entity.media.delete_form",
                row,
                Some(destination),
                Some(&format!("Delete {}", row.name)),
            );
            let dialog = arr(&[
                ("class", php::list(&["use-ajax"])),
                ("data-dialog-type", s("modal")),
                (
                    "data-dialog-options",
                    s(&rupal_page::json::encode(&Value::Array(arr(&[(
                        "width",
                        Value::Int(880),
                    )])))),
                ),
            ]);
            links.insert("delete", operation("Delete", &delete, Some(dialog)));
            // EntityListBuilder::getDefaultOperations(): `view` of the
            // canonical URL (the edit form while `standalone_url` is off).
            let view_url = entity_url(
                "entity.media.canonical",
                row,
                Some(destination),
                Some(&format!("View {}", row.name)),
            );
            links.insert("view", operation("View", &view_url, None));
            Some(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            ))
        }
        FieldPlugin::EntityField => {
            let settings = match field.item.options.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            Some(match field.item.field.as_str() {
                "thumbnail__target_id" => {
                    let style = php::to_str(settings.get("image_style").unwrap_or(&Value::Null));
                    let loading = match settings.get("image_loading") {
                        Some(Value::Array(l)) => {
                            php::to_str(l.get("attribute").unwrap_or(&s("lazy")))
                        }
                        _ => "lazy".to_owned(),
                    };
                    arr(&[
                        ("#theme", s("image_formatter")),
                        ("#item", Value::Array(row.thumbnail.clone())),
                        (
                            "#attributes",
                            Value::Array(arr(&[("loading", s(&loading))])),
                        ),
                        ("#image_style", s(&style)),
                        ("#url", Value::Null),
                    ])
                }
                "name" => {
                    if !php::truthy(&settings, "link_to_entity") {
                        return Some(arr(&[("#plain_text", s(&row.name))]));
                    }
                    let url = entity_url("entity.media.canonical", row, None, None);
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&row.name)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])
                }
                "bundle" => {
                    let label = ctx
                        .config
                        .string(&format!("media.type.{}", row.bundle), &["label"])
                        .unwrap_or_else(|| row.bundle.clone());
                    arr(&[("#plain_text", s(&label))])
                }
                // EntityReferenceLabelFormatter: the anonymous user (ID 0)
                // `isNew()`, so its label (`user.settings` `anonymous`) is
                // not a link.
                "uid" if row.uid == 0 => {
                    let name = ctx
                        .config
                        .string("user.settings", &["anonymous"])
                        .unwrap_or_else(|| "Anonymous".into());
                    arr(&[("#plain_text", s(&name))])
                }
                "uid" => {
                    let mut p = PhpArray::new();
                    p.insert("user", Value::Int(row.uid));
                    let url = rupal_routing::Url::from_route(
                        "entity.user.canonical",
                        p,
                        arr(&[("language", s("en"))]),
                    );
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&row.author)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])
                }
                "status" => {
                    let key = if row.status {
                        "format_custom_true"
                    } else {
                        "format_custom_false"
                    };
                    arr(&[(
                        "#markup",
                        s(&php::to_str(settings.get(key).unwrap_or(&Value::Null))),
                    )])
                }
                "changed" => {
                    let fmt = |kind: &str, format: &str| {
                        rupal_module_node::view::format_date(
                            &ctx.config,
                            row.changed,
                            kind,
                            format,
                            "",
                        )
                    };
                    arr(&[
                        ("#theme", s("time")),
                        (
                            "#attributes",
                            Value::Array(arr(&[
                                ("datetime", s(&fmt("custom", "Y-m-d\\TH:i:sP"))),
                                ("title", s(&fmt("long", ""))),
                            ])),
                        ),
                        ("#text", s(&fmt("short", ""))),
                    ])
                }
                _ => return None,
            })
        }
        // EntityLinkEdit / EntityLinkDelete::renderLink(): the entity link
        // with the destination; `alter.text` of the media_library view
        // (`Edit {{ name }}`) replaces the label (the `name` field token).
        FieldPlugin::EntityLinkEdit | FieldPlugin::EntityLinkDelete => {
            let (route, label) = if plugin == FieldPlugin::EntityLinkEdit {
                ("entity.media.edit_form", "edit")
            } else {
                ("entity.media.delete_form", "delete")
            };
            let alter = php::arr(&field.item.options, "alter");
            let text = if php::truthy(&alter, "alter_text") {
                php::to_str(alter.get("text").unwrap_or(&Value::Null))
                    .replace("{{ name }}", &rupal_component::html::escape(&row.name))
            } else {
                let t = php::to_str(field.item.options.get("text").unwrap_or(&Value::Null));
                if t.is_empty() {
                    php::to_str(&rupal_form::php::t(label, &[]))
                } else {
                    t
                }
            };
            let link_class = php::to_str(alter.get("link_class").unwrap_or(&Value::Null));
            let mut url = entity_url(route, row, Some(destination), None);
            if !link_class.is_empty() {
                let classes: Vec<&str> = link_class.split(' ').collect();
                url.options.insert(
                    "attributes",
                    Value::Array(arr(&[("class", php::list(&classes))])),
                );
            }
            Some(arr(&[
                ("#type", s("link")),
                ("#title", rupal_render::markup::markup_value(&text)),
                ("#url", rupal_theme::values::url_value(&url)),
            ]))
        }
        // RenderedEntity::render(): the media item in the view mode (the
        // media lazy builder of `modules/media`).
        FieldPlugin::RenderedEntity => {
            let view_mode =
                php::to_str(field.item.options.get("view_mode").unwrap_or(&s("default")));
            let mut lazy = PhpArray::new();
            lazy.push(s(rupal_field::formatter::ENTITY_VIEW_LAZY_BUILDER));
            lazy.push(php::list(&[
                "media",
                &row.mid.to_string(),
                &view_mode,
                if row.langcode.is_empty() {
                    "en"
                } else {
                    &row.langcode
                },
            ]));
            // The keys of `$view_builder->view()` (the item the media
            // library widget finds on a GET, as in PHP).
            Some(arr(&[
                ("#lazy_builder", Value::Array(lazy)),
                (
                    "#cache",
                    Value::Array(rupal_field::formatter::entity_view_cache(
                        "media",
                        row.mid,
                        &view_mode,
                        ctx.module_exists("layout_builder"),
                    )),
                ),
            ]))
        }
        _ => None,
    }
}

/// `MediaLibraryHooks::viewsPreRender()` and default_admin's
/// `ViewsHooks::viewsPreRender()` for the `media_library` view: the row,
/// field and view classes (`css_class` is the display's, or the default
/// display's when the display does not override it).
pub fn media_library_pre_render(view: &mut ViewExecutable, css_class: &mut String) {
    if view.config.id != "media_library" {
        return;
    }
    let add = |option: &mut String, classes: &[&str]| {
        let mut list: Vec<String> = option.split_whitespace().map(str::to_owned).collect();
        for c in classes {
            if !list.iter().any(|l| l == c) {
                list.push((*c).to_owned());
            }
        }
        *option = list.join(" ");
    };
    let option = |o: &PhpArray, key: &str| php::to_str(o.get(key).unwrap_or(&Value::Null));
    let display = view.display_id.clone();
    let mut row_class = option(&view.style_options, "row_class");
    let field_class = |view: &mut ViewExecutable, id: &str, key: &str, classes: &[&str]| {
        if let Some(f) = view.fields.iter_mut().find(|f| f.item.id == id) {
            let mut v = option(&f.item.options, key);
            add(&mut v, classes);
            f.item.options.insert(key, s(&v));
        }
    };
    // The media_library module.
    if display == "page" {
        add(
            &mut row_class,
            &["js-media-library-item", "js-click-to-select"],
        );
        field_class(
            view,
            "media_bulk_form",
            "element_class",
            &["js-click-to-select-checkbox"],
        );
    } else if display.starts_with("widget") {
        field_class(
            view,
            "media_library_select_form",
            "element_wrapper_class",
            &["js-click-to-select-checkbox"],
        );
        add(css_class, &["js-media-library-view"]);
    }
    add(
        &mut row_class,
        &["js-media-library-item", "js-click-to-select"],
    );
    add(css_class, &["js-media-library-view"]);
    // The default_admin theme.
    add(&mut row_class, &["media-library-item"]);
    add(css_class, &["media-library-view"]);
    if display == "page" {
        field_class(
            view,
            "media_bulk_form",
            "element_class",
            &["media-library-item__click-to-select-checkbox"],
        );
        field_class(
            view,
            "rendered_entity",
            "element_class",
            &["media-library-item__content"],
        );
        for (id, classes) in [
            ("edit_media", ["media-library-item__edit", "icon-link"]),
            ("delete_media", ["media-library-item__remove", "icon-link"]),
        ] {
            if let Some(f) = view.fields.iter_mut().find(|f| f.item.id == id) {
                let mut alter = php::arr(&f.item.options, "alter");
                let mut v = option(&alter, "link_class");
                add(&mut v, &classes);
                alter.insert("link_class", s(&v));
                f.item.options.insert("alter", Value::Array(alter));
            }
        }
    } else if display.starts_with("widget") {
        field_class(
            view,
            "rendered_entity",
            "element_class",
            &["media-library-item__content"],
        );
        field_class(
            view,
            "media_library_select_form",
            "element_wrapper_class",
            &["media-library-item__click-to-select-checkbox"],
        );
        add(css_class, &["media-library-view--widget"]);
    }
    view.style_options.insert("row_class", s(&row_class));
}

/// `$variables['fields']['rendered_entity']->wrapper_attributes->addClass()`.
fn rendered_entity_wrapper_class(v: &mut PhpArray, class: &str) {
    let Some(Value::Array(fields)) = v.get_mut("fields") else {
        return;
    };
    let Some(Value::Array(field)) = fields.get_mut("rendered_entity") else {
        return;
    };
    let Some(attrs) = field.get("wrapper_attributes") else {
        return;
    };
    let mut a = rupal_theme::values::attribute_array(attrs).unwrap_or_default();
    let mut classes = php::arr(&a, "class");
    classes.push(s(class));
    a.insert("class", Value::Array(classes));
    field.insert(
        "wrapper_attributes",
        rupal_theme::values::attribute_value(a),
    );
}

fn view_id(v: &PhpArray) -> String {
    php::to_str(php::arr(v, "view").get("id").unwrap_or(&Value::Null))
}

/// The media_library preprocess hooks of the views templates
/// (`MediaLibraryThemeHooks::preprocessViewsViewFields()`,
/// `preprocessViewsViewMediaLibrary()`) and default_admin's
/// `preprocessViewsViewFieldsMediaLibrary()`.
#[rupal_hook::hook(rupal_page::hooks::RenderSetup)]
pub fn render_setup(args: &mut rupal_page::hooks::RenderSetupArgs<'_>) {
    args.preprocess
        .register("media_library_preprocess_views_view_fields", |v, _| {
            if view_id(v) == "media_library" {
                rendered_entity_wrapper_class(v, "js-click-to-select-trigger");
            }
        })
        .register(
            "media_library_preprocess_views_view__media_library",
            |v, _| {
                let display = php::to_str(
                    php::arr(v, "view")
                        .get("current_display")
                        .unwrap_or(&Value::Null),
                );
                let mut attrs = v
                    .get("attributes")
                    .and_then(rupal_theme::values::attribute_array)
                    .unwrap_or_default();
                attrs.insert("data-view-display-id", s(&display));
                v.insert("attributes", rupal_theme::values::attribute_value(attrs));
            },
        )
        .register(
            "default_admin_preprocess_views_view_fields__media_library",
            |v, _| {
                rendered_entity_wrapper_class(v, "media-library-item__click-to-select-trigger");
            },
        );
}

/// The field outputs of the rows (`NodeRow` stand-ins carry the ID).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[MediaRow],
    destination: &str,
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = field_output(ctx, view, &f.item.id, f.plugin, row, destination)?;
                    let published = (f.item.id == "status").then_some(row.status);
                    Some((
                        f.item.id.clone(),
                        field_theme(view, &f.item.id, o, published),
                    ))
                })
                .collect();
            let stand_in = NodeRow {
                nid: row.mid,
                title: row.name.clone(),
                langcode: row.langcode.clone(),
                status: row.status,
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}
