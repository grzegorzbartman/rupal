//! The Field UI reports and lists:
//! `EntityDisplayModeListBuilder`/`EntityFormModeListBuilder`
//! (`entity.entity_view_mode.collection`, `entity.entity_form_mode.collection`:
//! one table per fieldable entity type, content first, with the "Add <mode>
//! for <type>" row) and `FieldStorageConfigListBuilder`
//! (`entity.field_storage_config.collection`, the "Field list" report), and
//! `FieldUiHooks::help()` of the report. The add, edit and delete forms of
//! display modes are not ported (501).

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// A bundle entity type of a fieldable type: config prefix, route
/// parameter, label key.
pub type BundleInfo = (&'static str, &'static str, &'static str);

/// The content entity types with a Field UI base route, and their bundle
/// entity type ([`BundleInfo`]).
pub const FIELDABLE: [(&str, Option<BundleInfo>); 7] = [
    (
        "block_content",
        Some(("block_content.type.", "block_content_type", "label")),
    ),
    ("comment", Some(("comment.type.", "comment_type", "label"))),
    (
        "contact_message",
        Some(("contact.form.", "contact_form", "label")),
    ),
    ("media", Some(("media.type.", "media_type", "label"))),
    ("node", Some(("node.type.", "node_type", "name"))),
    (
        "taxonomy_term",
        Some(("taxonomy.vocabulary.", "taxonomy_vocabulary", "name")),
    ),
    ("user", None),
];

fn entity_label(id: &str) -> String {
    rupal_entity::entity_type::entity_type(id).map_or_else(|| id.to_owned(), |t| t.label.to_owned())
}

/// Whether an entity type of the enabled modules has a Field UI.
fn fieldable(ctx: &PageContext, id: &str) -> bool {
    FIELDABLE.iter().any(|(t, _)| *t == id)
        && rupal_entity::entity_type::entity_type(id).is_some_and(|t| ctx.module_exists(t.provider))
}

/// `EntityDisplayModeListBuilder::render()`.
async fn display_modes(
    ctx: &PageContext,
    request: &ControllerRequest,
    kind: &str,
) -> Result<ControllerResponse, PageError> {
    let prefix = format!("core.entity_{kind}_mode.");
    let mut modes = admin_list::config_entities(&request.services.conn, &prefix).await?;
    admin_list::sort_config_entities(&mut modes, "label");
    // load(): grouped by target type, in the order of the first mode.
    let mut groups: Vec<(String, Vec<(String, PhpArray)>)> = Vec::new();
    for (id, m) in modes {
        let target = text(m.get("targetEntityType"));
        match groups.iter_mut().find(|(t, _)| *t == target) {
            Some(g) => g.1.push((id, m)),
            None => groups.push((target, vec![(id, m)])),
        }
    }
    // The content table first (`#weight` -10).
    groups.sort_by_key(|(t, _)| i32::from(t != "node"));
    let singular = if kind == "view" {
        "view mode"
    } else {
        "form mode"
    };
    let mut build = PhpArray::new();
    for (target, modes) in groups {
        if !fieldable(ctx, &target) {
            continue;
        }
        let type_label = entity_label(&target);
        let mut header = PhpArray::new();
        header.insert("label", t("Name", &[]));
        header.insert("description", t("Description", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut rows = PhpArray::new();
        for (id, m) in &modes {
            let param = format!("entity_{kind}_mode");
            let edit = admin_list::route_url(
                &format!("entity.entity_{kind}_mode.edit_form"),
                &[(param.as_str(), id)],
                None,
            );
            let delete = admin_list::route_url(
                &format!("entity.entity_{kind}_mode.delete_form"),
                &[(param.as_str(), id)],
                None,
            );
            let mut row = PhpArray::new();
            row.insert("label", Value::str(&text(m.get("label"))));
            row.insert("description", Value::str(&text(m.get("description"))));
            row.insert(
                "operations",
                admin_list::operations_cell(
                    vec![
                        ("edit", admin_list::operation(t("Edit", &[]), &edit)),
                        ("delete", admin_list::operation(t("Delete", &[]), &delete)),
                    ],
                    &ctx.theme,
                ),
            );
            rows.push(Value::Array(row));
        }
        let add = admin_list::route_url(
            &format!("entity.entity_{kind}_mode.add_form"),
            &[("entity_type_id", &target)],
            None,
        );
        let mut add_row = PhpArray::new();
        add_row.push(Value::Array(arr(&[
            (
                "data",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#url", rupal_theme::values::url_value(&add)),
                    (
                        "#title",
                        t(
                            "Add %label for @entity-type",
                            &[
                                ("@entity-type", Value::str(&type_label)),
                                ("%label", Value::str(singular)),
                            ],
                        ),
                    ),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["button", "button--small"]))])),
                    ),
                ])),
            ),
            ("colspan", Value::Int(3)),
        ])));
        rows.push(Value::Array(add_row));
        let mut table = admin_list::table(ctx, header, rows, Value::str(""));
        table.insert(
            "#prefix",
            Value::str(&format!(
                "<h2>{}</h2>",
                rupal_component::html::escape(&type_label)
            )),
        );
        table.insert(
            "#attributes",
            Value::Array(arr(&[("class", list(&["display-mode-table"]))])),
        );
        build.insert(target.as_str(), Value::Array(table));
    }
    build.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&[&format!("config:entity_{kind}_mode_list")])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `entity_list.entity_view_mode` (`entity.entity_view_mode.collection`).
    ViewModeListController,
    "entity_list.entity_view_mode",
    |ctx, request| { display_modes(ctx, request, "view").await }
);

rupal_page::request_controller!(
    /// `entity_list.entity_form_mode` (`entity.entity_form_mode.collection`).
    FormModeListController,
    "entity_list.entity_form_mode",
    |ctx, request| { display_modes(ctx, request, "form").await }
);

/// The label of a bundle of an entity type.
fn bundle_label(
    ctx: &PageContext,
    config: &[(String, PhpArray)],
    entity_type: &str,
    bundle: &str,
) -> String {
    let Some((_, Some((prefix, _, key)))) = FIELDABLE.iter().find(|(t, _)| *t == entity_type)
    else {
        // A type without bundle entities: its one bundle has the type's label.
        let _ = ctx;
        return entity_label(entity_type);
    };
    let name = format!("{prefix}{bundle}");
    config
        .iter()
        .find(|(n, _)| *n == name)
        .map_or_else(|| bundle.to_owned(), |(_, c)| text(c.get(*key)))
}

/// `FieldStorageConfigListBuilder::render()`.
async fn field_list(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let storages = admin_list::config_entities(conn, "field.storage.").await?;
    let fields = admin_list::config_entities(conn, "field.field.").await?;
    let mut bundles_config = Vec::new();
    for (_, b) in FIELDABLE {
        if let Some((prefix, _, _)) = b {
            for (id, c) in admin_list::config_entities(conn, prefix).await? {
                bundles_config.push((format!("{prefix}{id}"), c));
            }
        }
    }
    let mut header = PhpArray::new();
    header.insert("id", t("Field name", &[]));
    header.insert("entity_type", t("Entity type", &[]));
    header.insert(
        "type",
        Value::Array(arr(&[
            ("data", t("Field type", &[])),
            ("class", list(&["priority-medium"])),
        ])),
    );
    header.insert("usage", t("Used in", &[]));
    header.insert("settings_summary", t("Summary", &[]));
    let mut rows = PhpArray::new();
    for (_, s) in &storages {
        let entity_type = text(s.get("entity_type"));
        let name = text(s.get("field_name"));
        let field_type = text(s.get("type"));
        let mut row = PhpArray::new();
        row.insert(
            "id",
            if admin_list::truthy(s.get("locked")) {
                t(
                    "@field_name (Locked)",
                    &[("@field_name", Value::str(&name))],
                )
            } else {
                Value::str(&name)
            },
        );
        row.insert("entity_type", Value::str(&entity_type));
        let (type_label, provider) = rupal_entity::field_type::field_type_info(&field_type)
            .map_or((field_type.clone(), String::new()), |i| {
                (i.label.to_owned(), i.provider.to_owned())
            });
        row.insert(
            "type",
            t(
                "@type (module: @module)",
                &[
                    ("@type", Value::str(&type_label)),
                    ("@module", Value::str(&provider)),
                ],
            ),
        );
        // getBundles(): the bundles with a field of this storage.
        let mut usage = PhpArray::new();
        for (fid, _) in fields.iter().filter(|(fid, _)| {
            let parts: Vec<&str> = fid.splitn(3, '.').collect();
            parts.len() == 3 && parts[0] == entity_type && parts[2] == name
        }) {
            let bundle = fid.split('.').nth(1).unwrap_or_default();
            let label = bundle_label(ctx, &bundles_config, &entity_type, bundle);
            // FieldUI::getOverviewRouteInfo(): the "Manage fields" page.
            let item = match FIELDABLE.iter().find(|(t, _)| *t == entity_type) {
                Some((_, Some((_, param, _)))) => {
                    let url = admin_list::route_url(
                        &format!("entity.{entity_type}.field_ui_fields"),
                        &[(*param, bundle)],
                        None,
                    );
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", Value::str(&label)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ]))
                }
                Some((_, None)) => {
                    let url = admin_list::route_url(
                        &format!("entity.{entity_type}.field_ui_fields"),
                        &[],
                        None,
                    );
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", Value::str(&label)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ]))
                }
                None => Value::str(&label),
            };
            usage.push(item);
        }
        row.insert(
            "usage",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(usage)),
                    (
                        "#context",
                        Value::Array(arr(&[("list_style", Value::str("comma-list"))])),
                    ),
                ])),
            )])),
        );
        // storageSettingsSummary(): entity references name their target.
        let summary = if field_type == "entity_reference" {
            let target = s
                .get("settings")
                .and_then(Value::as_array)
                .map(|st| text(st.get("target_type")))
                .unwrap_or_default();
            vec![rupal_form::php::to_str(&t(
                "Reference type: @entity_type",
                &[("@entity_type", Value::str(&entity_label(&target)))],
            ))]
        } else {
            Vec::new()
        };
        row.insert(
            "settings_summary",
            if summary.is_empty() {
                Value::str("")
            } else {
                let mut items = PhpArray::new();
                for s in summary {
                    items.push(Value::str(&s));
                }
                Value::Array(arr(&[
                    (
                        "data",
                        Value::Array(arr(&[
                            ("#theme", Value::str("item_list")),
                            ("#items", Value::Array(items)),
                        ])),
                    ),
                    ("class", list(&["storage-settings-summary-cell"])),
                ]))
            },
        );
        rows.push(Value::Array(row));
    }
    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t("No fields have been created yet.", &[]),
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            (
                "tags",
                list(&[
                    "config:field_storage_config_list",
                    "config:field_config_list",
                ]),
            ),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&arr(&[("table", Value::Array(table))]))
}

rupal_page::request_controller!(
    /// `entity_list.field_storage_config` (`entity.field_storage_config.collection`).
    FieldStorageListController,
    "entity_list.field_storage_config",
    |ctx, request| { field_list(ctx, request).await }
);

/// `FieldUiHooks::help()` (`help.page.field_ui`
/// revision 5, `crate::help::page()`).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    Ok(match args.route_name {
        "help.page.field_ui" => Some(crate::help::page(&*args)),
        "entity.field_storage_config.collection" => Some(format!(
            "<p>{}</p>",
            rupal_form::php::to_str(&t(
                "This list shows all fields currently in use for easy reference.",
                &[]
            ))
        )),
        _ => None,
    })
}
