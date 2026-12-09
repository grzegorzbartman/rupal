//! Rows of the node revision base table `node_field_revision` (the
//! `moderated_content` view of content_moderation): each result row is a revision (`vid`). The fields render
//! like the node rows of [`crate::render`] with the revision's values, and:
//!
//! - `title` (`string` with `link_to_entity`): `getEntityUrl()` links a
//!   revision that is not the default one to `entity.node.revision`
//!   (`/node/{nid}/revisions/{vid}/view`), the default revision to the node;
//! - `moderation_state` (`content_moderation_state`): the label of the
//!   revision's state in its workflow.

use std::collections::HashMap;

use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::executable::ViewExecutable;
use crate::handlers::{FieldPlugin, ModerationWorkflowInfo};
use crate::render::{NodeRow, field_output, field_theme};

/// One node revision of a result row.
#[derive(Debug, Clone, Default)]
pub struct RevisionRow {
    /// The node values of the revision (`nid`, `title`, `changed`, ... of
    /// `node_field_revision`; `type` of the node).
    pub node: NodeRow,
    /// `vid`.
    pub vid: i64,
    /// The node's default revision (`node.vid`).
    pub default_vid: i64,
    /// The workflow and state of the revision's moderation state.
    pub moderation: Option<(String, String)>,
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// Loads the revisions of the result rows (`loadRevision()` of each `vid`
/// in the default translation), their node's bundle and default revision,
/// the author's name and the moderation state.
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    vids: &[i64],
) -> Result<HashMap<i64, RevisionRow>, rupal_database::Error> {
    let mut out = HashMap::new();
    if vids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("node_field_revision", Some("r"));
    q.fields(
        "r",
        &[
            "nid", "vid", "title", "status", "changed", "uid", "langcode",
        ],
    );
    q.inner_join(
        "node",
        Some("n"),
        "[n].[nid] = [r].[nid]",
        rupal_database::Args::new(),
    );
    q.add_field("n", "type", Some("type"));
    q.add_field("n", "vid", Some("default_vid"));
    q.left_join(
        "users_field_data",
        Some("u"),
        "[u].[uid] = [r].[uid] AND [u].[default_langcode] = 1",
        rupal_database::Args::new(),
    );
    q.add_field("u", "name", Some("author"));
    q.left_join(
        "content_moderation_state_field_revision",
        Some("m"),
        "[m].[content_entity_revision_id] = [r].[vid] AND [m].[content_entity_type_id] = 'node' AND [m].[content_entity_id] = [r].[nid] AND [m].[langcode] = [r].[langcode]",
        rupal_database::Args::new(),
    );
    q.add_field("m", "workflow", Some("workflow"));
    q.add_field("m", "moderation_state", Some("moderation_state"));
    q.condition(
        "r.vid",
        rupal_database::CondValue::list(vids.iter().copied()),
        "IN",
    );
    q.condition("r.default_langcode", 1, "=");
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| {
            row.columns()
                .iter()
                .find(|(k, _)| k == c)
                .map(|(_, v)| v.clone())
                .unwrap_or(rupal_database::Value::Null)
        };
        let text = |c: &str| get(c).to_php_string().unwrap_or_default();
        let int = |c: &str| get(c).as_i64().unwrap_or(0);
        let vid = int("vid");
        let workflow = text("workflow");
        out.insert(
            vid,
            RevisionRow {
                node: NodeRow {
                    nid: int("nid"),
                    title: text("title"),
                    bundle: text("type"),
                    status: int("status") == 1,
                    changed: int("changed"),
                    uid: int("uid"),
                    author: text("author"),
                    langcode: text("langcode"),
                    row_class: String::new(),
                    row_index: 0,
                    raw: Vec::new(),
                    page: None,
                },
                vid,
                default_vid: int("default_vid"),
                moderation: (!workflow.is_empty()).then(|| (workflow, text("moderation_state"))),
            },
        );
    }
    Ok(out)
}

/// The output of a field that differs from a node row's: the title link
/// and the moderation state.
fn revision_output(
    view: &ViewExecutable,
    field_id: &str,
    plugin: FieldPlugin,
    row: &RevisionRow,
    workflows: &[ModerationWorkflowInfo],
) -> Option<Option<PhpArray>> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    if plugin != FieldPlugin::EntityField {
        return None;
    }
    match field.item.field.as_str() {
        "title" => {
            let settings = match field.item.options.get("settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            if !rupal_form::php::truthy(&settings, "link_to_entity") {
                return None;
            }
            let langcode = if row.node.langcode.is_empty() {
                "en"
            } else {
                row.node.langcode.as_str()
            };
            let mut p = PhpArray::new();
            p.insert("node", Value::Int(row.node.nid));
            // EntityBase::toUrl('revision'): the default revision links to
            // the canonical route.
            let route = if row.vid == row.default_vid {
                "entity.node.canonical"
            } else {
                p.insert("node_revision", Value::Int(row.vid));
                "entity.node.revision"
            };
            let url = rupal_routing::Url::from_route(
                route,
                p,
                arr(&[("language", Value::str(langcode))]),
            );
            Some(Some(arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(&row.node.title)),
                ("#url", rupal_theme::values::url_value(&url)),
            ])))
        }
        // ContentModerationStateFormatter: the state's label.
        "moderation_state" => {
            let Some((workflow, state)) = &row.moderation else {
                return Some(Some(PhpArray::new()));
            };
            let label = workflows
                .iter()
                .find(|w| w.id == *workflow)
                .and_then(|w| w.states.iter().find(|(id, _)| id == state))
                .map(|(_, l)| l.clone())
                .unwrap_or_default();
            Some(Some(arr(&[("#markup", Value::str(&label))])))
        }
        _ => None,
    }
}

/// The field outputs of the revision rows (the [`NodeRow`] part stands
/// for the row: the bulk form key and the operations use the node).
#[must_use]
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[RevisionRow],
    destination: &str,
    workflows: &[ModerationWorkflowInfo],
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter_map(|f| {
                    let o = match revision_output(view, &f.item.id, f.plugin, row, workflows) {
                        Some(o) => o,
                        None => {
                            let mut links = Vec::new();
                            field_output(
                                ctx,
                                view,
                                &f.item.id,
                                f.plugin,
                                &row.node,
                                destination,
                                &mut links,
                            )
                        }
                    }?;
                    Some((f.item.id.clone(), field_theme(view, &f.item.id, o, None)))
                })
                .collect();
            (row.node.clone(), outputs)
        })
        .collect()
}
