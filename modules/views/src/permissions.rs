//! `PermissionHandler::getPermissions()` for the `user_permissions` views
//! filter (a stand-in: the permission registry belongs to the user module):
//! the `*.permissions.yml` files of the enabled modules plus the permission
//! callbacks of node, block_content, taxonomy, filter, field_ui and
//! content_moderation, sorted
//! like `sortPermissions()`.
//!
//! PHP sorts by the module's display name, then by the title: titles are
//! `TranslatableMarkup` objects, and `<=>` on objects compares the
//! untranslated string first (`%type_name: Create new content`), then the
//! arguments. So the generated permissions of a module (their strings start
//! with `%`) come before its static ones, and bundles sort by label.

use std::cmp::Ordering;

use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

/// One permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    /// The machine name (`administer nodes`).
    pub name: String,
    /// The provider's display name (`Node`).
    pub module_name: String,
    /// The untranslated title string (`%type_name: Create new content`).
    pub raw: String,
    /// The placeholder values of a generated title in the order of their
    /// placeholders (`Article`; `Editorial`, `Publish`).
    pub arguments: Vec<String>,
}

impl Permission {
    /// The title as plain text (`strip_tags()` of the formatted markup).
    #[must_use]
    pub fn title(&self) -> String {
        let mut found: Vec<(usize, &str)> = PLACEHOLDERS
            .iter()
            .filter_map(|p| self.raw.find(p).map(|i| (i, *p)))
            .collect();
        found.sort_unstable();
        let mut t = self.raw.clone();
        for ((_, p), a) in found.iter().zip(&self.arguments) {
            t = t.replace(p, a);
        }
        t
    }
}

/// The placeholders of the generated titles.
const PLACEHOLDERS: [&str; 6] = [
    "%type_name",
    "%vocabulary",
    "%entity_label",
    "@label",
    "%workflow",
    "%transition",
];

fn info_name(module: &str) -> Option<String> {
    rupal_extension::find(module)?
        .info_str("name")
        .map(str::to_owned)
}

/// The bundles of a config prefix (`node.type.`) with their label key,
/// sorted by ID (config entity load order).
fn bundles(
    ctx: &PageContext,
    extra: &[(String, PhpArray)],
    prefix: &str,
    label_key: &str,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ctx
        .config
        .objects
        .iter()
        .chain(extra.iter().map(|(k, v)| (k, v)))
        .filter_map(|(k, v)| {
            let id = k.strip_prefix(prefix)?;
            let label = v.get(label_key).and_then(Value::as_str).unwrap_or(id);
            Some((id.to_owned(), label.to_owned()))
        })
        .collect();
    out.sort();
    out
}

/// The generated permissions of a module's permission callbacks.
fn generated(
    ctx: &PageContext,
    extra: &[(String, PhpArray)],
    module: &str,
) -> Vec<(String, String, Vec<String>)> {
    generated_single(ctx, extra, module)
        .into_iter()
        .map(|(name, raw, argument)| (name, raw, vec![argument]))
        .chain(if module == "content_moderation" {
            transition_permissions(ctx, extra)
        } else {
            Vec::new()
        })
        .collect()
}

/// `content_moderation`'s `Permissions::transitionPermissions()`: `use
/// {workflow} transition {transition}` for each transition of each
/// `content_moderation` workflow.
fn transition_permissions(
    ctx: &PageContext,
    extra: &[(String, PhpArray)],
) -> Vec<(String, String, Vec<String>)> {
    let mut out = Vec::new();
    for (key, workflow) in ctx
        .config
        .objects
        .iter()
        .chain(extra.iter().map(|(k, v)| (k, v)))
    {
        let Some(id) = key.strip_prefix("workflows.workflow.") else {
            continue;
        };
        if workflow.get("type").and_then(Value::as_str) != Some("content_moderation") {
            continue;
        }
        let label = workflow.get("label").and_then(Value::as_str).unwrap_or(id);
        let Some(Value::Array(transitions)) = workflow
            .get("type_settings")
            .and_then(|t| t.get("transitions"))
        else {
            continue;
        };
        for (tid, transition) in transitions.iter() {
            let tid = String::from_utf8_lossy(&tid.to_php_string()).into_owned();
            let tlabel = transition
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(&tid)
                .to_owned();
            out.push((
                format!("use {id} transition {tid}"),
                "%workflow workflow: Use %transition transition.".to_owned(),
                vec![label.to_owned(), tlabel],
            ));
        }
    }
    out
}

/// The generated permissions with one placeholder.
fn generated_single(
    ctx: &PageContext,
    extra: &[(String, PhpArray)],
    module: &str,
) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    match module {
        "node" => {
            for (id, label) in bundles(ctx, extra, "node.type.", "name") {
                for (name, raw) in [
                    (
                        format!("create {id} content"),
                        "%type_name: Create new content",
                    ),
                    (
                        format!("edit own {id} content"),
                        "%type_name: Edit own content",
                    ),
                    (
                        format!("edit any {id} content"),
                        "%type_name: Edit any content",
                    ),
                    (
                        format!("delete own {id} content"),
                        "%type_name: Delete own content",
                    ),
                    (
                        format!("delete any {id} content"),
                        "%type_name: Delete any content",
                    ),
                    (format!("view {id} revisions"), "%type_name: View revisions"),
                    (
                        format!("revert {id} revisions"),
                        "%type_name: Revert revisions",
                    ),
                    (
                        format!("delete {id} revisions"),
                        "%type_name: Delete revisions",
                    ),
                ] {
                    out.push((name, raw.to_owned(), label.clone()));
                }
            }
        }
        "block_content" => {
            for (id, label) in bundles(ctx, extra, "block_content.type.", "label") {
                for (name, raw) in [
                    (
                        format!("create {id} block content"),
                        "%type_name: Create new content block",
                    ),
                    (
                        format!("edit any {id} block content"),
                        "%type_name: Edit content block",
                    ),
                    (
                        format!("delete any {id} block content"),
                        "%type_name: Delete content block",
                    ),
                    (
                        format!("view any {id} block content history"),
                        "%type_name: View content block history pages",
                    ),
                    (
                        format!("revert any {id} block content revisions"),
                        "%type_name: Revert content block revisions",
                    ),
                    (
                        format!("delete any {id} block content revisions"),
                        "%type_name: Delete content block revisions",
                    ),
                ] {
                    out.push((name, raw.to_owned(), label.clone()));
                }
            }
        }
        "taxonomy" => {
            for (id, label) in bundles(ctx, extra, "taxonomy.vocabulary.", "name") {
                for (name, raw) in [
                    (format!("create terms in {id}"), "%vocabulary: Create terms"),
                    (format!("delete terms in {id}"), "%vocabulary: Delete terms"),
                    (format!("edit terms in {id}"), "%vocabulary: Edit terms"),
                    (
                        format!("view term revisions in {id}"),
                        "%vocabulary: View term revisions",
                    ),
                    (
                        format!("revert term revisions in {id}"),
                        "%vocabulary: Revert term revisions",
                    ),
                    (
                        format!("delete term revisions in {id}"),
                        "%vocabulary: Delete term revisions",
                    ),
                ] {
                    out.push((name, raw.to_owned(), label.clone()));
                }
            }
        }
        "filter" => {
            // FilterPermissions::permissions(): formats with a permission
            // (not the fallback format), enabled.
            let fallback = ctx
                .config
                .string("filter.settings", &["fallback_format"])
                .unwrap_or_else(|| "plain_text".into());
            for (id, label) in bundles(ctx, extra, "filter.format.", "name") {
                let enabled = ctx
                    .config
                    .get(&format!("filter.format.{id}"))
                    .and_then(|f| f.get("status"))
                    .is_none_or(rupal_typed_data::php::to_bool);
                if id == fallback || !enabled {
                    continue;
                }
                out.push((
                    format!("use text format {id}"),
                    "Use the @label text format".into(),
                    label,
                ));
            }
        }
        "field_ui" => {
            // FieldUiPermissions: entity types with a Field UI base route.
            for (entity_type, label, provider) in [
                ("block_content", "Content block", "block_content"),
                ("comment", "Comment", "comment"),
                ("contact_message", "Contact message", "contact"),
                ("media", "Media", "media"),
                ("node", "Content", "node"),
                ("taxonomy_term", "Taxonomy term", "taxonomy"),
                ("user", "User", "user"),
            ] {
                if !ctx.module_exists(provider) {
                    continue;
                }
                for (name, raw) in [
                    (
                        format!("administer {entity_type} fields"),
                        "%entity_label: Administer fields",
                    ),
                    (
                        format!("administer {entity_type} form display"),
                        "%entity_label: Administer form display",
                    ),
                    (
                        format!("administer {entity_type} display"),
                        "%entity_label: Administer display",
                    ),
                ] {
                    out.push((name, raw.to_owned(), label.to_owned()));
                }
            }
        }
        _ => {}
    }
    out
}

/// `getPermissions()` sorted like `sortPermissions()`.
#[must_use]
pub fn permissions(ctx: &PageContext, extra: &[(String, PhpArray)]) -> Vec<Permission> {
    let mut out = Vec::new();
    for module in &ctx.modules {
        let Some(module_name) = info_name(module) else {
            continue;
        };
        if let Some(ext) = rupal_extension::find(module) {
            for p in ext.permissions {
                out.push(Permission {
                    name: p.name.to_owned(),
                    module_name: module_name.clone(),
                    raw: p.title.to_owned(),
                    arguments: Vec::new(),
                });
            }
        }
        for (name, raw, arguments) in generated(ctx, extra, module) {
            out.push(Permission {
                name,
                module_name: module_name.clone(),
                raw,
                arguments,
            });
        }
    }
    out.sort_by(|a, b| match a.module_name.cmp(&b.module_name) {
        Ordering::Equal => a
            .raw
            .cmp(&b.raw)
            .then_with(|| a.arguments.cmp(&b.arguments)),
        o => o,
    });
    out
}
