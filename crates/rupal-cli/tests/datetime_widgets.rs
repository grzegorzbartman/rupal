//! The `datetime` widgets:
//! `datetime_default` and `datetime_datelist` of `datetime` fields and
//! `daterange_datelist` of `daterange` fields on a SQLite `standard` site
//! with `datetime_range`. Five fields added to `article` through the Field
//! UI, the widgets chosen on Manage form display (one with its cog
//! settings), the node add form's controls and options, the validation
//! errors of the `datetime` and `datelist` elements, a node saved and
//! edited by an admin in Europe/Berlin, the `node__field_*` rows (UTC).
//!
//! The expected rows and messages are PHP's (`parity/journeys/datetime_range`
//! runs the same steps over HTTP on a PHP scratch site).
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
    let dir = std::env::temp_dir().join(format!("rupal-datetime-widgets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-datetime-widgets-test-salt-0123456789\"\n\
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

/// The value of delta 0 of a datetime field of a node (`None`: no row).
async fn date_value(conn: &Connection, field: &str, nid: i64) -> Option<String> {
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [{field}_value] FROM {{node__{field}}} \
                 WHERE [entity_id] = :nid AND [delta] = 0"
            ),
            &rupal_database::args![":nid" => nid],
        )
        .await
        .unwrap();
    rows.first()?
        .get(&format!("{field}_value"))
        .and_then(DbValue::to_php_string)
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

const BUNDLE: &str = "/admin/structure/types/manage/article";

/// The fields: name, label, type, `datetime_type`, widget.
const FIELDS: &[(&str, &str, &str, &str, &str)] = &[
    ("dt_date", "DT Date", "datetime", "date", "datetime_default"),
    (
        "dt_time",
        "DT Time",
        "datetime",
        "datetime",
        "datetime_default",
    ),
    (
        "dt_list",
        "DT List",
        "datetime",
        "datetime",
        "datetime_datelist",
    ),
    (
        "dt_listdate",
        "DT Listdate",
        "datetime",
        "date",
        "datetime_datelist",
    ),
    (
        "dr_list",
        "DR List",
        "daterange",
        "datetime",
        "daterange_datelist",
    ),
];

fn text_of(html: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>")
        .unwrap()
        .replace_all(html, " ");
    unescape(&no_tags)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text of a page with the tags removed (inline placeholders kept in
/// the sentence).
fn plain(html: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(html, "");
    unescape(&no_tags)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The options of the select `name`: `(value, label)`.
fn select_options(html: &str, name: &str) -> Vec<(String, String)> {
    let re = regex::Regex::new(&format!(
        r#"(?s)<select\b[^>]*\sname="{}"[^>]*>(.*?)</select>"#,
        regex::escape(name)
    ))
    .unwrap();
    let Some(c) = re.captures(html) else {
        return Vec::new();
    };
    regex::Regex::new(r#"(?s)<option\b[^>]*\svalue="([^"]*)"[^>]*>(.*?)</option>"#)
        .unwrap()
        .captures_iter(&c[1])
        .map(|o| (unescape(&o[1]), text_of(&o[2])))
        .collect()
}

/// Node form changes from `(control, value)` pairs.
fn changes<'a>(pairs: &'a [(&'a str, &'a str)]) -> Vec<(&'a str, Option<&'a str>)> {
    pairs.iter().map(|(k, v)| (*k, Some(*v))).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)]
async fn datetime_widgets_through_field_ui_and_node_forms() {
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
    // The admin's time zone: the widgets convert between it and UTC
    // (`date_default_timezone_get()`).
    conn.query(
        "UPDATE {users_field_data} SET [timezone] = 'Europe/Berlin' WHERE [uid] = 1",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap();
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

    // Field UI: add the fields, then choose the widgets.
    let add_path = format!("{BUNDLE}/fields/add-field/date_time/true?entity_type=node");
    for (name, label, ty, kind, _) in FIELDS {
        let r = submit(
            &live,
            &admin,
            &add_path,
            "field-ui-field-storage-add-form",
            &[
                ("label", Some(label)),
                ("field_name", Some(name)),
                ("field_options_wrapper", Some(ty)),
            ],
            ("op", "Continue"),
        )
        .await;
        assert_eq!(r.status, 303, "add {name}: {:?}", r.not_implemented);
        let edit = local(&r.location.unwrap());
        let r = submit(
            &live,
            &admin,
            &edit,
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
        assert_eq!(at(&storage, "type"), *ty);
        assert_eq!(at(&storage, "settings/datetime_type"), *kind);
    }
    let form_display = format!("{BUNDLE}/form-display");
    let widget_changes: Vec<(String, Option<&str>)> = FIELDS
        .iter()
        .map(|(name, _, _, _, widget)| (format!("fields[field_{name}][type]"), Some(*widget)))
        .collect();
    let r = submit(
        &live,
        &admin,
        &form_display,
        "entity-form-display-edit-form",
        &widget_changes
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect::<Vec<_>>(),
        ("op", "Save"),
    )
    .await;
    assert!(
        matches!(r.status, 200 | 303),
        "form display: {} {:?}",
        r.status,
        r.not_implemented
    );
    // The cog of `dt_list`: 12 hour time, 5 minutes, day/month/year.
    let page = send(&live, "GET", &form_display, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    // DateTimeDatelistWidget::settingsSummary().
    assert!(
        page.body.contains("Date part order: YMD"),
        "datelist summary"
    );
    let r = post_page(
        &live,
        &admin,
        &form_display,
        &page.body,
        "entity-form-display-edit-form",
        &[
            ("field_dt_list_settings_edit.x", Some("5")),
            ("field_dt_list_settings_edit.y", Some("5")),
        ],
        ("_rupal_noop", ""),
    )
    .await;
    assert_eq!(r.status, 200, "cog: {:?}", r.not_implemented);
    let prefix = "fields[field_dt_list][settings_edit_form][settings]";
    let (order, time_type, increment) = (
        format!("{prefix}[date_order]"),
        format!("{prefix}[time_type]"),
        format!("{prefix}[increment]"),
    );
    let r = post_page(
        &live,
        &admin,
        &form_display,
        &r.body,
        "entity-form-display-edit-form",
        &[
            (order.as_str(), Some("DMY")),
            (time_type.as_str(), Some("12")),
            (increment.as_str(), Some("5")),
        ],
        ("field_dt_list_plugin_settings_update", "Update"),
    )
    .await;
    assert_eq!(r.status, 200, "update: {:?}", r.not_implemented);
    let r = post_page(
        &live,
        &admin,
        &form_display,
        &r.body,
        "entity-form-display-edit-form",
        &[],
        ("op", "Save"),
    )
    .await;
    assert!(matches!(r.status, 200 | 303), "save display: {}", r.status);
    let display = config(&conn, "core.entity_form_display.node.article.default").await;
    for (name, _, _, _, widget) in FIELDS {
        assert_eq!(at(&display, &format!("content/field_{name}/type")), *widget);
    }
    assert_eq!(
        at(&display, "content/field_dt_list/settings/date_order"),
        "DMY"
    );
    assert_eq!(
        at(&display, "content/field_dt_list/settings/time_type"),
        "12"
    );
    assert_eq!(
        at(&display, "content/field_dt_list/settings/increment"),
        "5"
    );
    assert_eq!(
        at(&display, "content/field_dr_list/settings/increment"),
        "15"
    );

    // The node add form: the controls of each widget.
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "add form: {:?}", page.not_implemented);
    let form = form_html(&page.body, "node-article-form");
    let fields = all_fields(form);
    let names: Vec<&str> = fields
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| n.starts_with("field_dt_") || n.starts_with("field_dr_"))
        .collect();
    assert_eq!(
        names,
        [
            "field_dt_date[0][value][date]",
            "field_dt_time[0][value][date]",
            "field_dt_time[0][value][time]",
            "field_dt_list[0][value][day]",
            "field_dt_list[0][value][month]",
            "field_dt_list[0][value][year]",
            "field_dt_list[0][value][hour]",
            "field_dt_list[0][value][minute]",
            "field_dt_list[0][value][ampm]",
            "field_dt_listdate[0][value][year]",
            "field_dt_listdate[0][value][month]",
            "field_dt_listdate[0][value][day]",
            "field_dr_list[0][value][year]",
            "field_dr_list[0][value][month]",
            "field_dr_list[0][value][day]",
            "field_dr_list[0][value][hour]",
            "field_dr_list[0][value][minute]",
            "field_dr_list[0][end_value][year]",
            "field_dr_list[0][end_value][month]",
            "field_dr_list[0][end_value][day]",
            "field_dr_list[0][end_value][hour]",
            "field_dr_list[0][end_value][minute]",
        ],
        "node form controls"
    );
    // DateHelper's options: an empty option, 12 hours, minutes by 5, the
    // abbreviated month names.
    let hours = select_options(form, "field_dt_list[0][value][hour]");
    assert_eq!(hours.len(), 13, "{hours:?}");
    assert_eq!(hours[1], ("1".into(), "1".into()));
    let minutes = select_options(form, "field_dt_list[0][value][minute]");
    assert_eq!(minutes.len(), 13, "{minutes:?}");
    assert_eq!(minutes[2], ("5".into(), "05".into()));
    let months = select_options(form, "field_dt_list[0][value][month]");
    assert_eq!(months[3], ("3".into(), "Mar".into()));
    let ampm = select_options(form, "field_dt_list[0][value][ampm]");
    assert_eq!(
        ampm,
        [
            (String::new(), "AM/PM".into()),
            ("am".into(), "am".into()),
            ("pm".into(), "pm".into())
        ]
    );
    let years = select_options(form, "field_dr_list[0][value][year]");
    assert_eq!(years.get(1), Some(&("1900".into(), "1900".into())));
    assert_eq!(years.last(), Some(&("2050".into(), "2050".into())));
    assert_eq!(
        select_options(form, "field_dr_list[0][value][minute]").len(),
        5
    );

    // Errors.
    let base = [
        ("title[0][value]", Some("Dates")),
        ("field_category", Some("guide")),
    ];
    let errors = [
        (
            vec![("field_dt_date[0][value][date]", "2026-02-30")],
            "The DT Date date is invalid. Enter a date in the correct format.",
        ),
        (
            vec![("field_dt_date[0][value][date]", "1800-01-01")],
            "The DT Date date is invalid. Date should be in the 1900-2050 year range.",
        ),
        (
            vec![("field_dt_time[0][value][date]", "2026-01-15")],
            "The DT Time date is invalid. Enter a date in the correct format.",
        ),
        (
            vec![
                ("field_dt_listdate[0][value][year]", "2026"),
                ("field_dt_listdate[0][value][month]", "2"),
            ],
            "The DT Listdate date is incomplete.",
        ),
        (
            vec![
                ("field_dt_listdate[0][value][year]", "2026"),
                ("field_dt_listdate[0][value][month]", "2"),
                ("field_dt_listdate[0][value][day]", "30"),
            ],
            "Selected combination of day and month is not valid.",
        ),
    ];
    let message_area = regex::Regex::new(r"(?s)r-message__text.{0,600}").unwrap();
    for (values, message) in &errors {
        let mut c: Vec<(&str, Option<&str>)> = base.to_vec();
        c.extend(changes(values));
        let r = post_page(
            &live,
            &admin,
            "/node/add/article",
            &page.body,
            "node-article-form",
            &c,
            ("op", "Save"),
        )
        .await;
        assert_eq!(r.status, 200, "{message}: must not save");
        assert!(
            plain(&r.body).contains(message),
            "no error {message:?} in {}",
            message_area.find(&r.body).map_or("", |m| m.as_str())
        );
    }
    let r = post_page(
        &live,
        &admin,
        "/node/add/article",
        &page.body,
        "node-article-form",
        &[
            base[0],
            base[1],
            ("field_dt_listdate[0][value][year]", Some("2026")),
        ],
        ("op", "Save"),
    )
    .await;
    assert!(
        plain(&r.body).contains("A value must be selected for month."),
        "per part error"
    );

    // Save: Europe/Berlin to UTC; the selects of 12 hour time.
    let good = [
        ("field_dt_date[0][value][date]", "2026-01-15"),
        ("field_dt_time[0][value][date]", "2026-02-01"),
        ("field_dt_time[0][value][time]", "10:30:00"),
        ("field_dt_list[0][value][day]", "5"),
        ("field_dt_list[0][value][month]", "3"),
        ("field_dt_list[0][value][year]", "2026"),
        ("field_dt_list[0][value][hour]", "2"),
        ("field_dt_list[0][value][minute]", "35"),
        ("field_dt_list[0][value][ampm]", "pm"),
        ("field_dt_listdate[0][value][year]", "2026"),
        ("field_dt_listdate[0][value][month]", "4"),
        ("field_dt_listdate[0][value][day]", "7"),
        ("field_dr_list[0][value][year]", "2026"),
        ("field_dr_list[0][value][month]", "6"),
        ("field_dr_list[0][value][day]", "1"),
        ("field_dr_list[0][value][hour]", "10"),
        ("field_dr_list[0][value][minute]", "0"),
        ("field_dr_list[0][end_value][year]", "2026"),
        ("field_dr_list[0][end_value][month]", "6"),
        ("field_dr_list[0][end_value][day]", "1"),
        ("field_dr_list[0][end_value][hour]", "11"),
        ("field_dr_list[0][end_value][minute]", "15"),
    ];
    let mut c: Vec<(&str, Option<&str>)> = base.to_vec();
    c.extend(changes(&good));
    let r = post_page(
        &live,
        &admin,
        "/node/add/article",
        &page.body,
        "node-article-form",
        &c,
        ("op", "Save"),
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "save: {:?} {}",
        r.not_implemented,
        text_of(&r.body).chars().take(600).collect::<String>()
    );
    let nid: i64 = r
        .location
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        date_value(&conn, "field_dt_date", nid).await.as_deref(),
        Some("2026-01-15")
    );
    assert_eq!(
        date_value(&conn, "field_dt_time", nid).await.as_deref(),
        Some("2026-02-01T09:30:00")
    );
    assert_eq!(
        date_value(&conn, "field_dt_list", nid).await.as_deref(),
        Some("2026-03-05T13:35:00")
    );
    assert_eq!(
        date_value(&conn, "field_dt_listdate", nid).await.as_deref(),
        Some("2026-04-07")
    );
    assert_eq!(
        range(&conn, "field_dr_list", nid).await,
        Some(("2026-06-01T08:00:00".into(), "2026-06-01T09:15:00".into()))
    );

    // The edit form shows the stored values in the user's time zone.
    let edit = format!("/node/{nid}/edit");
    let page = send(&live, "GET", &edit, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let fields = all_fields(form_html(&page.body, "node-article-edit-form"));
    for (name, value) in [
        ("field_dt_date[0][value][date]", "2026-01-15"),
        ("field_dt_time[0][value][date]", "2026-02-01"),
        ("field_dt_time[0][value][time]", "10:30:00"),
        ("field_dt_list[0][value][day]", "5"),
        ("field_dt_list[0][value][month]", "3"),
        ("field_dt_list[0][value][year]", "2026"),
        ("field_dt_list[0][value][hour]", "2"),
        ("field_dt_list[0][value][minute]", "35"),
        ("field_dt_list[0][value][ampm]", "pm"),
        ("field_dt_listdate[0][value][day]", "7"),
        ("field_dr_list[0][value][hour]", "10"),
        ("field_dr_list[0][value][minute]", "0"),
        ("field_dr_list[0][end_value][minute]", "15"),
    ] {
        assert_eq!(value_of(&fields, name).as_deref(), Some(value), "{name}");
    }
    // A change and an emptied date.
    let r = post_page(
        &live,
        &admin,
        &edit,
        &page.body,
        "node-article-edit-form",
        &[
            ("field_dt_date[0][value][date]", Some("")),
            ("field_dt_time[0][value][time]", Some("23:15:00")),
            ("field_dt_list[0][value][ampm]", Some("am")),
            ("field_dt_list[0][value][hour]", Some("12")),
        ],
        ("op", "Save"),
    )
    .await;
    assert_eq!(r.status, 303, "edit save: {:?}", r.not_implemented);
    assert_eq!(date_value(&conn, "field_dt_date", nid).await, None);
    assert_eq!(
        date_value(&conn, "field_dt_time", nid).await.as_deref(),
        Some("2026-02-01T22:15:00")
    );
    assert_eq!(
        date_value(&conn, "field_dt_list", nid).await.as_deref(),
        Some("2026-03-04T23:35:00")
    );

    send(&live, "GET", "/_rupal/debug/logout", &admin, None).await;
    drop(live);
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}
