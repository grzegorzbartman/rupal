//! Field default values: the "Default value" part of the field edit form for a
//! text, a list, a boolean, two `datetime` fields (current date, relative
//! date) and a `daterange` field on a SQLite `standard` site with
//! `datetime_range`; the stored `default_value`, the validation errors, the
//! node add form's controls.
//!
//! Needs no Drupal file (the extension definitions are Rust).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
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
    let dir =
        std::env::temp_dir().join(format!("rupal-field-default-values-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-field-default-values-salt-0123456789\"\n\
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

/// The text of a page with the tags removed.
fn plain(html: &str) -> String {
    let no_tags = regex::Regex::new(r"<[^>]+>").unwrap().replace_all(html, "");
    unescape(&no_tags)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

const BUNDLE: &str = "/admin/structure/types/manage/article";

/// The fields: name, label, add-field group, type, storage settings.
/// (field name, field type, label, storage step, extra posted values)
type FieldSpec = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const FIELDS: &[FieldSpec] = &[
    ("dv_text", "DV Text", "plain_text", "string", &[]),
    (
        "dv_list",
        "DV List",
        "selection_list",
        "list_string",
        &[
            (
                "field_storage[subform][settings][allowed_values][table][0][item][label]",
                "Alpha",
            ),
            (
                "field_storage[subform][settings][allowed_values][table][0][item][key]",
                "a",
            ),
        ],
    ),
    ("dv_bool", "DV Bool", "general", "boolean", &[]),
    (
        "dv_now",
        "DV Now",
        "date_time",
        "datetime",
        &[("field_storage[subform][settings][datetime_type]", "date")],
    ),
    (
        "dv_rel",
        "DV Rel",
        "date_time",
        "datetime",
        &[(
            "field_storage[subform][settings][datetime_type]",
            "datetime",
        )],
    ),
    (
        "dv_range",
        "DV Range",
        "date_time",
        "daterange",
        &[(
            "field_storage[subform][settings][datetime_type]",
            "datetime",
        )],
    ),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[allow(clippy::too_many_lines)]
async fn default_values_through_field_ui_and_node_add() {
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

    for (name, label, group, ty, storage) in FIELDS {
        let add_path = format!("{BUNDLE}/fields/add-field/{group}/true?entity_type=node");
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
        let changes: Vec<(&str, Option<&str>)> =
            storage.iter().map(|(k, v)| (*k, Some(*v))).collect();
        let r = submit(
            &live,
            &admin,
            &edit,
            "field-config-edit-form",
            &changes,
            ("op", "Save"),
        )
        .await;
        assert_eq!(r.status, 303, "save {name}: {:?}", r.not_implemented);
    }
    let edit = |name: &str| format!("{BUNDLE}/fields/node.article.field_{name}");

    // The default value element of an existing field.
    let page = send(&live, "GET", &edit("dv_rel"), &admin, None).await;
    assert_eq!(page.status, 200);
    let text = plain(&page.body);
    for s in [
        "Set default value",
        "Default value",
        "The default value for this field, used when creating new content.",
        "Default date",
        "Relative default value",
    ] {
        assert!(text.contains(s), "{s}");
    }

    // An invalid relative date: PHP's message, nothing saved.
    let r = submit(
        &live,
        &admin,
        &edit("dv_rel"),
        "field-config-edit-form",
        &[
            ("set_default_value", Some("1")),
            ("default_value_input[default_date_type]", Some("relative")),
            ("default_value_input[default_date]", Some("not a date")),
        ],
        ("op", "Save settings"),
    )
    .await;
    assert_eq!(r.status, 200, "{:?}", r.not_implemented);
    assert!(
        plain(&r.body).contains("The relative date value entered is invalid."),
        "{}",
        plain(&r.body)
    );
    assert_eq!(
        at(
            &config(&conn, "field.field.node.article.field_dv_rel").await,
            "default_value/0/default_date_type"
        ),
        "<none>"
    );
    let r = submit(
        &live,
        &admin,
        &edit("dv_range"),
        "field-config-edit-form",
        &[
            ("set_default_value", Some("1")),
            ("default_value_input[default_date_type]", Some("now")),
            (
                "default_value_input[default_end_date_type]",
                Some("relative"),
            ),
            ("default_value_input[default_end_date]", Some("")),
        ],
        ("op", "Save settings"),
    )
    .await;
    assert_eq!(r.status, 200, "{:?}", r.not_implemented);
    assert!(plain(&r.body).contains("The relative end date value entered is invalid."));
    assert_eq!(
        at(
            &config(&conn, "field.field.node.article.field_dv_range").await,
            "default_value/0/default_date_type"
        ),
        "<none>"
    );

    // The defaults.
    let sets: &[(&str, &[(&str, &str)])] = &[
        (
            "dv_text",
            &[("default_value_input[field_dv_text][0][value]", "Hello")],
        ),
        ("dv_list", &[("default_value_input[field_dv_list]", "a")]),
        (
            "dv_bool",
            &[("default_value_input[field_dv_bool][value]", "1")],
        ),
        (
            "dv_now",
            &[("default_value_input[default_date_type]", "now")],
        ),
        (
            "dv_rel",
            &[
                ("default_value_input[default_date_type]", "relative"),
                ("default_value_input[default_date]", "+1 day"),
            ],
        ),
        (
            "dv_range",
            &[
                ("default_value_input[default_date_type]", "now"),
                ("default_value_input[default_end_date_type]", "relative"),
                ("default_value_input[default_end_date]", "+1 day"),
            ],
        ),
    ];
    for (name, values) in sets {
        let mut changes: Vec<(&str, Option<&str>)> = vec![("set_default_value", Some("1"))];
        changes.extend(values.iter().map(|(k, v)| (*k, Some(*v))));
        let r = submit(
            &live,
            &admin,
            &edit(name),
            "field-config-edit-form",
            &changes,
            ("op", "Save settings"),
        )
        .await;
        assert_eq!(
            r.status,
            303,
            "default {name}: {:?} {}",
            r.not_implemented,
            plain(&r.body)
        );
    }
    let field = |name: &str| format!("field.field.node.article.field_{name}");
    let text_cfg = config(&conn, &field("dv_text")).await;
    assert_eq!(at(&text_cfg, "default_value/0/value"), "Hello");
    assert_eq!(at(&text_cfg, "default_value_callback"), "");
    assert_eq!(
        at(
            &config(&conn, &field("dv_list")).await,
            "default_value/0/value"
        ),
        "a"
    );
    assert_eq!(
        at(
            &config(&conn, &field("dv_bool")).await,
            "default_value/0/value"
        ),
        "1"
    );
    let now_cfg = config(&conn, &field("dv_now")).await;
    assert_eq!(at(&now_cfg, "default_value/0/default_date_type"), "now");
    assert_eq!(at(&now_cfg, "default_value/0/default_date"), "now");
    let rel_cfg = config(&conn, &field("dv_rel")).await;
    assert_eq!(
        at(&rel_cfg, "default_value/0/default_date_type"),
        "relative"
    );
    assert_eq!(at(&rel_cfg, "default_value/0/default_date"), "+1 day");
    let range_cfg = config(&conn, &field("dv_range")).await;
    assert_eq!(at(&range_cfg, "default_value/0/default_date"), "now");
    assert_eq!(at(&range_cfg, "default_value/0/default_end_date"), "+1 day");
    assert_eq!(
        at(&range_cfg, "default_value/0/default_end_date_type"),
        "relative"
    );

    // The serialized `default_value` of each row: PHP's bytes (Drupal
    // 12.0.0-rc1 after the same form posts, 2026-12-07,
    // `parity/journeys/datetime_range/defaults.py`).
    let php: &[(&str, &str)] = &[
        (
            "dv_text",
            r#"s:13:"default_value";a:1:{i:0;a:1:{s:5:"value";s:5:"Hello";}}s:22:"default_value_callback";s:0:"""#,
        ),
        (
            "dv_list",
            r#"s:13:"default_value";a:1:{i:0;a:1:{s:5:"value";s:1:"a";}}s:22:"default_value_callback";s:0:"""#,
        ),
        (
            "dv_bool",
            r#"s:13:"default_value";a:1:{i:0;a:1:{s:5:"value";i:1;}}s:22:"default_value_callback";s:0:"""#,
        ),
        (
            "dv_now",
            r#"s:13:"default_value";a:1:{i:0;a:2:{s:17:"default_date_type";s:3:"now";s:12:"default_date";s:3:"now";}}s:22:"default_value_callback";s:0:"""#,
        ),
        (
            "dv_rel",
            r#"s:13:"default_value";a:1:{i:0;a:2:{s:17:"default_date_type";s:8:"relative";s:12:"default_date";s:6:"+1 day";}}s:22:"default_value_callback";s:0:"""#,
        ),
        (
            "dv_range",
            r#"s:13:"default_value";a:1:{i:0;a:4:{s:17:"default_date_type";s:3:"now";s:12:"default_date";s:3:"now";s:21:"default_end_date_type";s:8:"relative";s:16:"default_end_date";s:6:"+1 day";}}s:22:"default_value_callback";s:0:"""#,
        ),
    ];
    for (name, bytes) in php {
        let rows = conn
            .fetch_all(
                "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :n",
                &rupal_database::args![":n" => field(name)],
            )
            .await
            .unwrap();
        let raw = rows[0].get("data").unwrap().to_php_string().unwrap();
        assert!(raw.contains(bytes), "{name}: {raw}");
    }

    // The edit form shows the stored defaults.
    let page = send(&live, "GET", &edit("dv_text"), &admin, None).await;
    let fields = all_fields(form_html(&page.body, "field-config-edit-form"));
    assert_eq!(value_of(&fields, "set_default_value").as_deref(), Some("1"));
    assert_eq!(
        value_of(&fields, "default_value_input[field_dv_text][0][value]").as_deref(),
        Some("Hello")
    );

    // The node add form: the defaults applied by `create()`.
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let fields = all_fields(form_html(&page.body, "node-article-form"));
    assert_eq!(
        value_of(&fields, "field_dv_text[0][value]").as_deref(),
        Some("Hello")
    );
    assert_eq!(value_of(&fields, "field_dv_list").as_deref(), Some("a"));
    assert_eq!(
        value_of(&fields, "field_dv_bool[value]").as_deref(),
        Some("1")
    );
    let today = |offset: i64| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        rupal_component::datetime::DateTimePlus::create_from_timestamp(
            i64::try_from(now).unwrap() + offset,
            Some("UTC"),
            &rupal_component::datetime::Settings::default(),
        )
        .unwrap()
        .format("Y-m-d")
        .unwrap()
    };
    // The admin's time zone is UTC here (the site default).
    assert_eq!(
        value_of(&fields, "field_dv_now[0][value][date]"),
        Some(today(0))
    );
    assert_eq!(
        value_of(&fields, "field_dv_rel[0][value][date]"),
        Some(today(86_400))
    );
    assert_eq!(
        value_of(&fields, "field_dv_range[0][value][date]"),
        Some(today(0))
    );
    assert_eq!(
        value_of(&fields, "field_dv_range[0][end_value][date]"),
        Some(today(86_400))
    );

    // "Set default value" unchecked clears the default.
    let r = submit(
        &live,
        &admin,
        &edit("dv_text"),
        "field-config-edit-form",
        &[("set_default_value", None)],
        ("op", "Save settings"),
    )
    .await;
    assert_eq!(r.status, 303);
    assert_eq!(
        at(
            &config(&conn, &field("dv_text")).await,
            "default_value/0/value"
        ),
        "<none>"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
