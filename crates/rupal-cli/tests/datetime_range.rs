//! The `datetime_range` module (guide
//! `docs/guides/modules/datetime_range.md`) on a SQLite `standard` site:
//! `rupal pm:install datetime_range`, three `daterange` fields added to
//! `article` through the Field UI forms (date only, date and time, all
//! day), the formatters `daterange_default`, `daterange_custom` (set with
//! the cog of Manage display) and `daterange_plain`, then a node saved and
//! edited through `daterange_default` widgets, the end-before-start error,
//! the `node__field_*` rows and the rendered dates.
//!
//! The expected rows and texts are PHP's (`parity/journeys/datetime_range`
//! compares the same steps over HTTP with a PHP scratch site).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tower::ServiceExt;

// The modules of the `rupal` binary (crates/rupal-cli/src/main.rs).
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_basic_auth,
    rupal_module_big_pipe,
    rupal_module_content_moderation,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_comment,
    rupal_module_config_translation,
    rupal_module_content_translation,
    rupal_module_ckeditor5,
    rupal_module_editor,
    rupal_module_dblog,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_rupal_migrate_test,
    rupal_module_rupal_parity,
    rupal_module_standard,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_views_ui,
    rupal_module_workflows,
    rupal_module_workspaces,
    rupal_module_workspaces_ui
);

fn rupal(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(args)
        .current_dir(dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "rupal {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Installs `standard` with Rupal's defaults into a new SQLite site, then
/// datetime_range.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-datetime-range-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-datetime-range-test-salt-0123456789\"\n\
             file_public_path = \"{d}/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    rupal(
        &dir,
        &[
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ],
    );
    rupal(&dir, &["pm:install", "datetime_range", "-y"]);
    dir
}

struct Response {
    status: u16,
    location: Option<String>,
    cookie: Option<String>,
    not_implemented: Option<String>,
    body: String,
}

async fn send(
    live: &Arc<rupal_http::LiveSite>,
    method: &str,
    uri: &str,
    cookie: &str,
    form: Option<&[(String, String)]>,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(pairs) => {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(
                pairs
                    .iter()
                    .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
                    .collect::<Vec<_>>()
                    .join("&"),
            )
        }
        None => Body::empty(),
    };
    let r = Arc::clone(live)
        .router()
        .oneshot(req.body(body).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let header_text = |name: &str| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
    };
    let location = header_text("location");
    let not_implemented = header_text("x-rupal-not-implemented-reason");
    let cookie = header_text("set-cookie").map(|c| c.split(';').next().unwrap().to_owned());
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        location,
        cookie,
        not_implemented,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The successful controls of a form, like a browser submit: text and
/// hidden inputs, checked boxes, textareas, the selected option.
fn all_fields(html: &str) -> Vec<(String, String)> {
    let attr = |tag: &str, name: &str| {
        regex::Regex::new(&format!(r#"\s{name}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| unescape(&c[1]))
    };
    let mut out = Vec::new();
    for m in regex::Regex::new(r"<input\b[^>]*>")
        .unwrap()
        .find_iter(html)
    {
        let tag = m.as_str();
        let (Some(name), kind) = (attr(tag, "name"), attr(tag, "type").unwrap_or_default()) else {
            continue;
        };
        if matches!(kind.as_str(), "submit" | "button" | "image" | "file")
            || (matches!(kind.as_str(), "checkbox" | "radio") && !tag.contains(" checked"))
        {
            continue;
        }
        out.push((name, attr(tag, "value").unwrap_or_default()));
    }
    for c in regex::Regex::new(r#"(?s)<textarea\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</textarea>"#)
        .unwrap()
        .captures_iter(html)
    {
        out.push((unescape(&c[1]), unescape(c[2].trim_start_matches('\n'))));
    }
    let options = regex::Regex::new(r"<option\b[^>]*>").unwrap();
    for c in regex::Regex::new(r#"(?s)<select\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</select>"#)
        .unwrap()
        .captures_iter(html)
    {
        let all: Vec<&str> = options.find_iter(&c[2]).map(|m| m.as_str()).collect();
        let chosen = all
            .iter()
            .find(|o| o.contains(" selected"))
            .or_else(|| all.first());
        if let Some(o) = chosen {
            out.push((unescape(&c[1]), attr(o, "value").unwrap_or_default()));
        }
    }
    out
}

/// The HTML of the form whose `id` attribute starts with `id`.
fn form_html<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html.find(&format!("id=\"{id}")).unwrap_or_else(|| {
        let _ = std::fs::write(std::env::temp_dir().join("drange-noform.html"), html);
        panic!("no form {id}")
    });
    let start = html[..start].rfind("<form").unwrap_or(start);
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    &html[start..end]
}

/// The value of the control `name` (`None`: no such control).
fn value_of(fields: &[(String, String)], name: &str) -> Option<String> {
    fields
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.clone())
}

fn local(location: &str) -> String {
    location
        .split_once("127.0.0.1")
        .map_or(location, |(_, p)| p)
        .to_owned()
}

/// Posts the form `form_id` of the page `path` with its controls, some
/// changed (`Some`) or left out (`None`), and the button `op`.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    form_id: &str,
    changes: &[(&str, Option<&str>)],
    op: (&str, &str),
) -> Response {
    let page = send(live, "GET", path, cookie, None).await;
    assert_eq!(page.status, 200, "GET {path}: {:?}", page.not_implemented);
    post_page(live, cookie, path, &page.body, form_id, changes, op).await
}

async fn post_page(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    page: &str,
    form_id: &str,
    changes: &[(&str, Option<&str>)],
    op: (&str, &str),
) -> Response {
    let mut fields = all_fields(form_html(page, form_id));
    for (k, v) in changes {
        fields.retain(|(n, _)| n != k);
        if let Some(v) = v {
            fields.push(((*k).to_owned(), (*v).to_owned()));
        }
    }
    fields.push((op.0.to_owned(), op.1.to_owned()));
    send(live, "POST", path, cookie, Some(&fields)).await
}

/// The config data of `name` (`None`: no row).
async fn config(conn: &Connection, name: &str) -> Option<rupal_php_compat::Value> {
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :n",
            &rupal_database::args![":n" => name.to_owned()],
        )
        .await
        .unwrap();
    let bytes = rows.first()?.get("data")?.to_php_string()?;
    Some(rupal_php_compat::unserialize(bytes.as_bytes()).unwrap())
}

/// The value at a `/`-separated path of config data, as PHP text.
fn at(data: &Option<rupal_php_compat::Value>, path: &str) -> String {
    let mut cur = data.clone();
    for k in path.split('/') {
        cur = cur.and_then(|v| v.get(k).cloned());
    }
    match cur {
        None => "<none>".into(),
        Some(rupal_php_compat::Value::Bool(b)) => if b { "1" } else { "" }.into(),
        Some(rupal_php_compat::Value::Int(i)) => i.to_string(),
        Some(v) if v.as_str().is_some() => v.as_str().unwrap_or_default().to_owned(),
        Some(v) => format!("{v:?}"),
    }
}

/// `(value, end_value)` of delta 0 of a daterange field of a node.
async fn range(conn: &Connection, field: &str, nid: i64) -> Option<(String, String)> {
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [{field}_value], [{field}_end_value] FROM {{node__{field}}} \
                 WHERE [entity_id] = :nid AND [delta] = 0"
            ),
            &rupal_database::args![":nid" => nid],
        )
        .await
        .unwrap();
    let r = rows.first()?;
    let text = |c: &str| {
        r.get(c)
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    Some((
        text(&format!("{field}_value")),
        text(&format!("{field}_end_value")),
    ))
}

async fn columns(conn: &Connection, table: &str) -> Vec<String> {
    conn.fetch_all(
        &format!("PRAGMA table_info({table})"),
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .filter_map(|r| r.get("name").and_then(|v| v.as_str()).map(str::to_owned))
    .collect()
}

async fn indexes(conn: &Connection, table: &str) -> Vec<String> {
    let mut out: Vec<String> = conn
        .fetch_all(
            &format!("PRAGMA index_list({table})"),
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .iter()
        .filter_map(|r| r.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
    out.sort();
    out
}

const BUNDLE: &str = "/admin/structure/types/manage/article";

/// The three fields: name, label, `datetime_type`.
const FIELDS: &[(&str, &str, &str)] = &[
    ("dr_date", "DR Date", "date"),
    ("dr_time", "DR Time", "datetime"),
    ("dr_allday", "DR Allday", "allday"),
];

/// The texts of `<time>` elements and of the field items of a field.
fn field_html<'a>(page: &'a str, field: &str) -> &'a str {
    // Rupal's field template: `r-field r-field--<field name>`.
    let class = format!("r-field--{}", field.replace('_', "-"));
    let start = page
        .find(&class)
        .unwrap_or_else(|| panic!("no {class} on the node page"));
    let start = page[..start].rfind('<').unwrap_or(start);
    // The next field wrapper (or the end of the node content).
    let end = page[start + class.len()..]
        .find("class=\"r-field ")
        .map_or(page.len(), |e| start + class.len() + e);
    &page[start..end]
}

fn text_of(html: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>")
        .unwrap()
        .replace_all(html, " ");
    unescape(&no_tags)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn times(html: &str) -> Vec<(String, String)> {
    regex::Regex::new(r#"<time[^>]*\sdatetime="([^"]*)"[^>]*>([^<]*)</time>"#)
        .unwrap()
        .captures_iter(html)
        .map(|c| (c[1].to_owned(), c[2].trim().to_owned()))
        .collect()
}

/// The node form values of the three ranges: `(field, start date, start
/// time, end date, end time)`.
fn range_values(values: &[(&str, &str, &str, &str, &str)]) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for (field, sd, st, ed, et) in values {
        out.push((
            format!("field_{field}[0][value][date]"),
            Some((*sd).to_owned()),
        ));
        out.push((
            format!("field_{field}[0][end_value][date]"),
            Some((*ed).to_owned()),
        ));
        if !st.is_empty() {
            out.push((
                format!("field_{field}[0][value][time]"),
                Some((*st).to_owned()),
            ));
            out.push((
                format!("field_{field}[0][end_value][time]"),
                Some((*et).to_owned()),
            ));
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)]
async fn daterange_fields_through_field_ui_and_node_forms() {
    let dir = install();
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    // pm:install: core.extension has the module (after datetime).
    let ext = config(&conn, "core.extension").await;
    assert_eq!(at(&ext, "module/datetime_range"), "0");
    let live = rupal_http::LiveSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let admin = send(&live, "GET", "/_rupal/debug/login?name=admin", "", None)
        .await
        .cookie
        .expect("admin session");

    // Field UI: the "Date and time" group offers "Datetime range".
    let add_path = format!("{BUNDLE}/fields/add-field/date_time/true?entity_type=node");
    let page = send(&live, "GET", &add_path, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(
        page.body.contains("Datetime range"),
        "no Datetime range option"
    );
    assert!(page.body.contains("value=\"daterange\""));

    for (name, label, kind) in FIELDS {
        let r = submit(
            &live,
            &admin,
            &add_path,
            "field-ui-field-storage-add-form",
            &[
                ("label", Some(label)),
                ("field_name", Some(name)),
                ("field_options_wrapper", Some("daterange")),
            ],
            ("op", "Continue"),
        )
        .await;
        assert_eq!(r.status, 303, "add {name}: {:?}", r.not_implemented);
        let edit = local(&r.location.unwrap());
        let page = send(&live, "GET", &edit, &admin, None).await;
        assert_eq!(page.status, 200, "{edit}: {:?}", page.not_implemented);
        // DateRangeItem::storageSettingsForm(): the `allday` option.
        assert!(page.body.contains("All Day"), "{name}: no All Day option");
        let r = post_page(
            &live,
            &admin,
            &edit,
            &page.body,
            "field-config-edit-form",
            &[(
                "field_storage[subform][settings][datetime_type]",
                Some(kind),
            )],
            ("op", "Save"),
        )
        .await;
        assert_eq!(r.status, 303, "save {name}: {:?}", r.not_implemented);

        let storage = config(&conn, &format!("field.storage.node.field_{name}")).await;
        assert_eq!(at(&storage, "type"), "daterange");
        assert_eq!(at(&storage, "module"), "datetime_range");
        assert_eq!(at(&storage, "settings/datetime_type"), *kind);
        assert_eq!(at(&storage, "dependencies/module/0"), "datetime_range");
        let field = config(&conn, &format!("field.field.node.article.field_{name}")).await;
        assert_eq!(at(&field, "field_type"), "daterange");
        assert_eq!(at(&field, "label"), *label);
        // DateRangeItem::schema(): value and end_value, each indexed.
        let table = format!("node__field_{name}");
        let cols = columns(&conn, &table).await;
        for c in [
            format!("field_{name}_value"),
            format!("field_{name}_end_value"),
        ] {
            assert!(cols.contains(&c), "{table}: no {c} in {cols:?}");
        }
        let idx = indexes(&conn, &table).await;
        for i in ["value", "end_value"] {
            assert!(
                idx.iter()
                    .any(|x| x.ends_with(&format!("field_{name}_{i}"))),
                "{table}: no {i} index in {idx:?}"
            );
        }
        // The default widget and formatter of the type.
        let form = config(&conn, "core.entity_form_display.node.article.default").await;
        assert_eq!(
            at(&form, &format!("content/field_{name}/type")),
            "daterange_default"
        );
        let view = config(&conn, "core.entity_view_display.node.article.default").await;
        assert_eq!(
            at(&view, &format!("content/field_{name}/type")),
            "daterange_default"
        );
        assert_eq!(
            at(&view, &format!("content/field_{name}/settings/separator")),
            "-"
        );
    }
    let view = config(&conn, "core.entity_view_display.node.article.default").await;
    let modules: Vec<String> = (0..10)
        .map(|n| at(&view, &format!("dependencies/module/{n}")))
        .collect();
    assert!(
        modules.iter().any(|m| m == "datetime_range"),
        "the view display depends on datetime_range: {modules:?}"
    );

    // Manage display: `daterange_plain` for the all-day field, the custom
    // formatter with its settings (cog, Update, Save) for the time field.
    let display = format!("{BUNDLE}/display/default");
    let r = submit(
        &live,
        &admin,
        &display,
        "entity-view-display-edit-form",
        &[
            ("fields[field_dr_allday][type]", Some("daterange_plain")),
            ("fields[field_dr_time][type]", Some("daterange_custom")),
        ],
        ("op", "Save"),
    )
    .await;
    assert!(
        matches!(r.status, 200 | 303),
        "display: {} {:?}",
        r.status,
        r.not_implemented
    );
    let page = send(&live, "GET", &display, &admin, None).await;
    // The settings summaries of the range formatters.
    for line in [
        "Display both start and end dates",
        "Separator: <em class=\"placeholder\">-</em>",
    ] {
        assert!(page.body.contains(line), "summary: no {line}");
    }
    let r = post_page(
        &live,
        &admin,
        &display,
        &page.body,
        "entity-view-display-edit-form",
        &[
            ("field_dr_time_settings_edit.x", Some("5")),
            ("field_dr_time_settings_edit.y", Some("5")),
        ],
        ("_rupal_noop", ""),
    )
    .await;
    assert_eq!(r.status, 200, "cog: {:?}", r.not_implemented);
    let prefix = "fields[field_dr_time][settings_edit_form][settings]";
    for control in ["date_format", "from_to", "separator", "timezone_override"] {
        assert!(
            r.body.contains(&format!("name=\"{prefix}[{control}]\"")),
            "cog form: no {control}"
        );
    }
    let date_format = format!("{prefix}[date_format]");
    let separator = format!("{prefix}[separator]");
    let r = post_page(
        &live,
        &admin,
        &display,
        &r.body,
        "entity-view-display-edit-form",
        &[
            (date_format.as_str(), Some("d.m.Y H:i")),
            (separator.as_str(), Some("to")),
        ],
        ("field_dr_time_plugin_settings_update", "Update"),
    )
    .await;
    assert_eq!(r.status, 200, "update: {:?}", r.not_implemented);
    let r = post_page(
        &live,
        &admin,
        &display,
        &r.body,
        "entity-view-display-edit-form",
        &[],
        ("op", "Save"),
    )
    .await;
    assert!(matches!(r.status, 200 | 303), "save display: {}", r.status);
    let view = config(&conn, "core.entity_view_display.node.article.default").await;
    assert_eq!(at(&view, "content/field_dr_allday/type"), "daterange_plain");
    assert_eq!(at(&view, "content/field_dr_time/type"), "daterange_custom");
    assert_eq!(
        at(&view, "content/field_dr_time/settings/date_format"),
        "d.m.Y H:i"
    );
    assert_eq!(at(&view, "content/field_dr_time/settings/separator"), "to");

    // The node add form: date elements (and time elements of the date and
    // time field) for the start and the end.
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let fields = all_fields(form_html(&page.body, "node-article-form"));
    for (name, _, kind) in FIELDS {
        for part in ["value", "end_value"] {
            assert!(
                value_of(&fields, &format!("field_{name}[0][{part}][date]")).is_some(),
                "{name}: no {part} date"
            );
            assert_eq!(
                value_of(&fields, &format!("field_{name}[0][{part}][time]")).is_some(),
                *kind == "datetime",
                "{name}: {part} time element"
            );
        }
    }
    assert!(page.body.contains("Start date") && page.body.contains("End date"));

    // End before start: DateRangeWidgetBase::validateStartEnd().
    let base = [
        ("title[0][value]", Some("Range")),
        ("field_category", Some("guide")),
    ];
    let bad = range_values(&[("dr_date", "2026-01-20", "", "2026-01-15", "")]);
    let mut changes: Vec<(&str, Option<&str>)> = base.to_vec();
    changes.extend(bad.iter().map(|(k, v)| (k.as_str(), v.as_deref())));
    let r = post_page(
        &live,
        &admin,
        "/node/add/article",
        &page.body,
        "node-article-form",
        &changes,
        ("op", "Save"),
    )
    .await;
    assert_eq!(r.status, 200, "end before start must not save");
    assert!(
        r.body
            .contains("The DR Date end date cannot be before the start date"),
        "no end-before-start error"
    );

    // Save: date only, date and time, all day.
    let good = range_values(&[
        ("dr_date", "2026-01-15", "", "2026-01-20", ""),
        (
            "dr_time",
            "2026-02-01",
            "10:30:00",
            "2026-02-01",
            "12:00:00",
        ),
        ("dr_allday", "2026-03-05", "", "2026-03-06", ""),
    ]);
    let mut changes: Vec<(&str, Option<&str>)> = base.to_vec();
    changes.extend(good.iter().map(|(k, v)| (k.as_str(), v.as_deref())));
    let r = submit(
        &live,
        &admin,
        "/node/add/article",
        "node-article-form",
        &changes,
        ("op", "Save"),
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "save: {:?}",
        &r.body[..r.body.len().min(300)]
    );
    let nid: i64 = r
        .location
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    // The site's time zone is UTC: DateRangeWidgetBase::massageFormValues().
    let tz = config(&conn, "system.date").await;
    assert!(
        matches!(at(&tz, "timezone/default").as_str(), "UTC" | "Etc/UTC"),
        "site time zone {}",
        at(&tz, "timezone/default")
    );
    assert_eq!(
        range(&conn, "field_dr_date", nid).await,
        Some(("2026-01-15".into(), "2026-01-20".into()))
    );
    assert_eq!(
        range(&conn, "field_dr_time", nid).await,
        Some(("2026-02-01T10:30:00".into(), "2026-02-01T12:00:00".into()))
    );
    assert_eq!(
        range(&conn, "field_dr_allday", nid).await,
        Some(("2026-03-05T00:00:00".into(), "2026-03-06T23:59:59".into()))
    );

    // The node page: the three formatters.
    let page = send(&live, "GET", &format!("/node/{nid}"), &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    // daterange_default: `<time>` with the ISO attribute, the `medium`
    // format, " - " between.
    let date = field_html(&page.body, "field_dr_date");
    assert_eq!(
        times(date),
        [
            (
                "2026-01-15T12:00:00Z".to_owned(),
                "Thu, 15 Jan 2026 - 12:00".to_owned()
            ),
            (
                "2026-01-20T12:00:00Z".to_owned(),
                "Tue, 20 Jan 2026 - 12:00".to_owned()
            ),
        ]
    );
    assert!(
        text_of(date).contains("Thu, 15 Jan 2026 - 12:00 - Tue, 20 Jan 2026 - 12:00"),
        "{}",
        text_of(date)
    );
    // daterange_custom with "d.m.Y H:i" and "to".
    let time = field_html(&page.body, "field_dr_time");
    assert!(
        text_of(time).contains("01.02.2026 10:30 to 01.02.2026 12:00"),
        "{}",
        text_of(time)
    );
    // daterange_plain: the storage format.
    let allday = field_html(&page.body, "field_dr_allday");
    assert!(
        text_of(allday).contains("2026-03-05T00:00:00 - 2026-03-06T23:59:59"),
        "{}",
        text_of(allday)
    );

    // The edit form shows the stored ranges; a change is saved.
    let edit = format!("/node/{nid}/edit");
    let page = send(&live, "GET", &edit, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let fields = all_fields(form_html(&page.body, "node-article-edit-form"));
    for (name, value) in [
        ("field_dr_date[0][value][date]", "2026-01-15"),
        ("field_dr_date[0][end_value][date]", "2026-01-20"),
        ("field_dr_time[0][value][date]", "2026-02-01"),
        ("field_dr_time[0][value][time]", "10:30:00"),
        ("field_dr_time[0][end_value][time]", "12:00:00"),
        ("field_dr_allday[0][value][date]", "2026-03-05"),
        ("field_dr_allday[0][end_value][date]", "2026-03-06"),
    ] {
        assert_eq!(value_of(&fields, name).as_deref(), Some(value), "{name}");
    }
    let changed = range_values(&[
        ("dr_date", "2026-04-01", "", "2026-04-01", ""),
        ("dr_allday", "2026-05-01", "", "2026-05-03", ""),
    ]);
    let changes: Vec<(&str, Option<&str>)> = changed
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_deref()))
        .collect();
    let r = post_page(
        &live,
        &admin,
        &edit,
        &page.body,
        "node-article-edit-form",
        &changes,
        ("op", "Save"),
    )
    .await;
    assert_eq!(r.status, 303, "edit save");
    assert_eq!(
        range(&conn, "field_dr_date", nid).await,
        Some(("2026-04-01".into(), "2026-04-01".into()))
    );
    assert_eq!(
        range(&conn, "field_dr_allday", nid).await,
        Some(("2026-05-01T00:00:00".into(), "2026-05-03T23:59:59".into()))
    );
    // Equal start and end: one date (DateTimeRangeTrait::viewElements()).
    let page = send(&live, "GET", &format!("/node/{nid}"), &admin, None).await;
    let date = field_html(&page.body, "field_dr_date");
    assert_eq!(
        times(date),
        [(
            "2026-04-01T12:00:00Z".to_owned(),
            "Wed, 1 Apr 2026 - 12:00".to_owned()
        )]
    );

    send(&live, "GET", "/_rupal/debug/logout", &admin, None).await;
    drop(live);
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}
