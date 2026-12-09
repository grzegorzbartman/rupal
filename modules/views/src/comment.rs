//! The rows of views on `comment_field_data` (the `comment` admin view of
//! `/admin/content/comment` and `/admin/content/comment/approval`): the `subject` (`comment_permalink`),
//! `name` (`comment_username`), `changed` (`timestamp`) entity fields, the
//! `commented_entity` field (`entity_reference_label` of the host node) and
//! the `entity_operations` field. The bulk form cells come from the views
//! form. A stand-in of the comment module's views plugins, like the node,
//! user and block_content rows (the views crate does not depend on the
//! comment crate).

use std::collections::HashMap;

use rupal_database::Value as DbValue;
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

/// One comment of the result with what its fields print.
#[derive(Debug, Clone, Default)]
pub struct CommentRow {
    /// `cid`.
    pub cid: i64,
    /// `subject`.
    pub subject: String,
    /// `comment_body` value (the permalink title).
    pub body: String,
    /// `uid`.
    pub uid: i64,
    /// The comment's `name` (anonymous authors).
    pub name: String,
    /// The author's account name (registered authors).
    pub author: String,
    /// The author's account status.
    pub author_active: bool,
    /// `entity_type` of the host.
    pub entity_type: String,
    /// `entity_id` of the host.
    pub entity_id: i64,
    /// The host node's title (`label()`).
    pub host_label: String,
    /// The host node's language.
    pub host_langcode: String,
    /// `changed`.
    pub changed: i64,
    /// `langcode`.
    pub langcode: String,
}

fn text(row: &rupal_database::Row, c: &str) -> String {
    row.get(c)
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

fn int(row: &rupal_database::Row, c: &str) -> i64 {
    row.get(c).and_then(DbValue::as_i64).unwrap_or(0)
}

/// Loads the comments of the result rows with their author and host node
/// (`CommentedEntity::getItems()` loads the hosts per entity type).
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, CommentRow>, rupal_database::Error> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("comment_field_data", Some("c"));
    q.fields(
        "c",
        &[
            "cid",
            "subject",
            "uid",
            "name",
            "entity_type",
            "entity_id",
            "changed",
            "langcode",
        ],
    );
    q.left_join(
        "users_field_data",
        Some("u"),
        "[u].[uid] = [c].[uid] AND [u].[default_langcode] = 1",
        rupal_database::Args::new(),
    );
    q.add_field("u", "name", Some("author"));
    q.add_field("u", "status", Some("author_status"));
    q.left_join(
        "comment__comment_body",
        Some("b"),
        "[b].[entity_id] = [c].[cid] AND [b].[deleted] = 0 AND [b].[delta] = 0",
        rupal_database::Args::new(),
    );
    q.add_field("b", "comment_body_value", Some("body"));
    q.left_join(
        "node_field_data",
        Some("n"),
        "[n].[nid] = [c].[entity_id] AND [c].[entity_type] = 'node' AND [n].[default_langcode] = 1",
        rupal_database::Args::new(),
    );
    q.add_field("n", "title", Some("host_label"));
    q.add_field("n", "langcode", Some("host_langcode"));
    q.condition(
        "c.cid",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    q.condition("c.default_langcode", 1, "=");
    for row in conn.execute_select(&q).await? {
        let cid = int(&row, "cid");
        out.insert(
            cid,
            CommentRow {
                cid,
                subject: text(&row, "subject"),
                body: text(&row, "body"),
                uid: int(&row, "uid"),
                name: text(&row, "name"),
                author: text(&row, "author"),
                author_active: int(&row, "author_status") == 1,
                entity_type: text(&row, "entity_type"),
                entity_id: int(&row, "entity_id"),
                host_label: text(&row, "host_label"),
                host_langcode: text(&row, "host_langcode"),
                changed: int(&row, "changed"),
                langcode: text(&row, "langcode"),
            },
        );
    }
    Ok(out)
}

fn langcode(l: &str) -> &str {
    if l.is_empty() { "en" } else { l }
}

/// `$comment->toUrl($rel)` with the entity language and the operation
/// options.
fn comment_url(
    route: &str,
    row: &CommentRow,
    destination: Option<&str>,
    aria: Option<&str>,
) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    p.insert("comment", Value::Int(row.cid));
    let mut options = arr(&[("language", s(langcode(&row.langcode)))]);
    if let Some(d) = destination {
        options.insert("query", Value::Array(arr(&[("destination", s(d))])));
    }
    if let Some(a) = aria {
        options.insert("attributes", Value::Array(arr(&[("aria-label", s(a))])));
    }
    rupal_routing::Url::from_route(route, p, options)
}

/// PHP `strip_tags()` without allowed tags (`LinkGenerator::generate()`
/// strips the tags of a `title` attribute).
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `Comment::getOwner()` as a `#account` object: the author's account, or
/// the anonymous user with the comment's author name.
fn owner(ctx: &PageContext, row: &CommentRow) -> Value {
    let user = if row.uid > 0 {
        rupal_module_node::view::UserInfo {
            uid: row.uid,
            name: row.author.clone(),
            active: row.author_active,
        }
    } else {
        rupal_module_node::view::UserInfo {
            uid: 0,
            name: row.name.clone(),
            active: false,
        }
    };
    let profile_access = (user.uid > 0 && ctx.account.uid == u64::try_from(user.uid).unwrap_or(0))
        || (user.active && ctx.account.has_permission("access user profiles"));
    rupal_module_node::view::account_object(&user, profile_access)
}

fn field_output(
    ctx: &PageContext,
    view: &ViewExecutable,
    field_id: &str,
    plugin: FieldPlugin,
    row: &CommentRow,
    destination: &str,
) -> Option<PhpArray> {
    let field = view.fields.iter().find(|f| f.item.id == field_id)?;
    match plugin {
        // EntityListBuilder::getDefaultOperations() (the comment entity
        // type has no list builder of its own) + EntityOperations'
        // destination.
        FieldPlugin::EntityOperations => {
            let mut links = PhpArray::new();
            let edit = comment_url(
                "entity.comment.edit_form",
                row,
                Some(destination),
                Some(&format!("Edit {}", row.subject)),
            );
            links.insert(
                "edit",
                rupal_module_node::node_type::operation("Edit", &edit, None),
            );
            let delete = comment_url(
                "entity.comment.delete_form",
                row,
                Some(destination),
                Some(&format!("Delete {}", row.subject)),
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
            links.insert(
                "delete",
                rupal_module_node::node_type::operation("Delete", &delete, Some(dialog)),
            );
            let view_url = comment_url(
                "entity.comment.canonical",
                row,
                Some(destination),
                Some(&format!("View {}", row.subject)),
            );
            links.insert(
                "view",
                rupal_module_node::node_type::operation("View", &view_url, None),
            );
            Some(rupal_form::admin_elements::operations_element(
                links, &ctx.theme,
            ))
        }
        // `entity_reference_label` with `link`: the host entity's label
        // linked to its canonical URL.
        FieldPlugin::CommentedEntity => {
            if row.entity_type != "node" || row.host_label.is_empty() {
                return Some(PhpArray::new());
            }
            let settings = php::arr(&field.item.options, "settings");
            if !php::truthy(&settings, "link") {
                return Some(arr(&[("#plain_text", s(&row.host_label))]));
            }
            let mut p = PhpArray::new();
            p.insert("node", Value::Int(row.entity_id));
            let url = rupal_routing::Url::from_route(
                "entity.node.canonical",
                p,
                arr(&[("language", s(langcode(&row.host_langcode)))]),
            );
            Some(arr(&[
                ("#type", s("link")),
                ("#title", s(&row.host_label)),
                ("#url", rupal_theme::values::url_value(&url)),
            ]))
        }
        FieldPlugin::EntityField => {
            let settings = php::arr(&field.item.options, "settings");
            let formatter = field.item.text("type");
            Some(match (field.item.field.as_str(), formatter.as_str()) {
                // CommentPermalinkFormatter: the permalink with the body
                // (128 characters) as its title.
                ("subject", _) => {
                    if !php::truthy(&settings, "link_to_entity") {
                        return Some(arr(&[("#plain_text", s(&row.subject))]));
                    }
                    let mut p = PhpArray::new();
                    p.insert("comment", Value::Int(row.cid));
                    // CommentPermalinkFormatter: `$comment->permalink()`
                    // (the `comment-<cid>` fragment); StringFormatter:
                    // `$comment->toUrl()` (the `comments_recent` block).
                    let mut options = if formatter == "comment_permalink" {
                        arr(&[
                            ("fragment", s(&format!("comment-{}", row.cid))),
                            ("language", s(langcode(&row.langcode))),
                        ])
                    } else {
                        arr(&[("language", s(langcode(&row.langcode)))])
                    };
                    if formatter == "comment_permalink" && !row.body.is_empty() {
                        let title =
                            rupal_component::unicode::truncate(&row.body, 128, false, false, 1);
                        options.insert(
                            "attributes",
                            Value::Array(arr(&[("title", s(&strip_tags(&title)))])),
                        );
                    }
                    let url =
                        rupal_routing::Url::from_route("entity.comment.canonical", p, options);
                    arr(&[
                        ("#type", s("link")),
                        ("#title", s(&row.subject)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])
                }
                // A registered author's comment has no `name` value: the
                // field is empty and prints its "No results text", which is
                // `{{ uid }}` in the comment view: the `uid` field's
                // `entity_reference_label` (the account name linked to the
                // user page).
                ("name", _) if row.name.is_empty() => {
                    if field.item.text("empty") != "{{ uid }}" || row.uid == 0 {
                        return Some(PhpArray::new());
                    }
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
                // AuthorNameFormatter (`comment_username`).
                ("name", _) => arr(&[("#theme", s("username")), ("#account", owner(ctx, row))]),
                ("changed", "timestamp") => {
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
                // TimestampAgoFormatter (`comments_recent`).
                ("changed", "timestamp_ago") => {
                    crate::render::timestamp_ago(&settings, row.changed)
                }
                _ => return None,
            })
        }
        _ => None,
    }
}

/// The field outputs of the rows (`NodeRow` stand-ins carry the ID and the
/// bulk form key's language).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[CommentRow],
    destination: &str,
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    rows.iter()
        .map(|row| {
            let outputs = view
                .fields
                .iter()
                .filter(|f| !php::truthy(&f.item.options, "exclude"))
                .filter_map(|f| {
                    let o = field_output(ctx, view, &f.item.id, f.plugin, row, destination)?;
                    Some((f.item.id.clone(), field_theme(view, &f.item.id, o, None)))
                })
                .collect();
            let stand_in = NodeRow {
                nid: row.cid,
                title: row.subject.clone(),
                langcode: row.langcode.clone(),
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::strip_tags;

    #[test]
    fn strips_tags_of_the_title() {
        assert_eq!(strip_tags("<p>A threaded reply</p>"), "A threaded reply");
    }
}
