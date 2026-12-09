//! The content language settings page on Rupal's demo site
//! (`language.content_settings_page`): the form with content_translation's settings and the
//! config rows and table columns of its submits, as on PHP's `demo_umami`
//! (compared row by row by `parity/language/content_settings_rows.py`).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use std::path::PathBuf;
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
    rupal_module_demo_umami,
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

/// Installs `demo_umami` (Rupal's demo content) into a new SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-content-language-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-content-language-test-salt-0123456789\"\n\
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
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(["site:install", "demo_umami", "--account-pass", "admin"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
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

/// The hidden fields of a form (`form_build_id`, `form_token`, `form_id`).
fn hidden(html: &str) -> Vec<(String, String)> {
    let re =
        regex::Regex::new(r#"name="(form_build_id|form_token|form_id|confirm)" value="([^"]*)""#)
            .unwrap();
    re.captures_iter(html)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The successful controls of the page's forms, like a browser submit:
/// text and hidden inputs, checked boxes, textareas, the selected option.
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

/// The HTML of the form with the `id` attribute `id`.
fn form_html<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no form {id}"));
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    &html[start..end]
}

/// `all_fields()` with some values replaced (or added).
fn with_values(
    mut fields: Vec<(String, String)>,
    values: &[(&str, &str)],
) -> Vec<(String, String)> {
    for (k, v) in values {
        fields.retain(|(n, _)| n != k);
        fields.push(((*k).to_owned(), (*v).to_owned()));
    }
    fields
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

/// The value at a `/`-separated path of config data, as PHP text
/// (`true` = "1", `false` = "", missing = "<none>").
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

const PAGE: &str = "/admin/config/regional/content-language";

/// Posts the form with its successful controls, some changed (`Some`) or
/// left out (`None`): what a browser submits after the changes.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    changes: &[(&str, Option<&str>)],
) -> Response {
    let page = send(live, "GET", PAGE, cookie, None).await;
    assert_eq!(page.status, 200);
    let form = form_html(&page.body, "language-content-settings-form");
    let mut fields = all_fields(form);
    for (k, v) in hidden(form) {
        if !fields.iter().any(|(n, _)| *n == k) {
            fields.push((k, v));
        }
    }
    for (k, v) in changes {
        fields.retain(|(n, _)| n != k);
        if let Some(v) = v {
            fields.push(((*k).to_owned(), (*v).to_owned()));
        }
    }
    let fields = with_values(fields, &[("op", "Save configuration")]);
    let r = send(live, "POST", PAGE, cookie, Some(&fields)).await;
    if r.status == 303 {
        let target = r.location.clone().unwrap();
        let path = target
            .split_once("127.0.0.1")
            .map_or(target.as_str(), |(_, p)| p);
        let mut next = send(live, "GET", path, cookie, None).await;
        next.location = r.location;
        next.status = 303;
        return next;
    }
    r
}

/// `ContentLanguageSettingsForm` with content_translation's alter on
/// Rupal's demo site: the page, its controls, and the config rows of the submits that
/// `parity/language/content_settings_journey.py` compares with PHP's
/// `demo_umami` (the expected values are PHP's rows).
/// The column names of each table of a `ct_ddl.py dump` golden (PHP's
/// `SHOW CREATE TABLE`), in table order.
fn golden_columns(json: &str) -> Vec<(String, Vec<String>)> {
    let tables: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
    tables
        .iter()
        .map(|(table, ddl)| {
            let cols = ddl
                .as_str()
                .unwrap()
                .lines()
                .filter_map(|l| l.trim().strip_prefix('`'))
                .filter_map(|l| l.split('`').next())
                .map(str::to_owned)
                .collect();
            (table.clone(), cols)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn content_language_settings_like_php() {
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
    // The install: the profile's language.content_settings.* with content
    // translation enabled add the metadata columns of node, media, terms
    // and content blocks (languageContentSettingsInsert(),
    // the columns of PHP's demo_umami in PHP's order
    // (crates/rupal-installer/tests/fixtures/ct_columns.sh).
    let golden = golden_columns(include_str!(
        "../../rupal-installer/tests/fixtures/ct_columns/demo_umami.json"
    ));
    assert_eq!(golden.len(), 8);
    for (table, cols) in &golden {
        assert_eq!(&columns(&conn, table).await, cols, "{table}");
    }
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

    // The page: 200, Rupal's template; PHP's 182 checked or filled controls of
    // the demo (179 successful ones and the 3 disabled moderated boxes).
    let page = send(&live, "GET", PAGE, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(page.not_implemented.is_none());
    assert!(!page.body.contains("no template for"), "missing template");
    for text in [
        "Content language and translation",
        "Custom language settings",
        "Content moderation state (Translation is not supported).",
        "URL alias (Translation is not supported).",
        "Hide non translatable fields on translation forms",
        "Moderated content requires non-translatable fields to be edited in the original language form.",
    ] {
        assert!(page.body.contains(text), "no {text}");
    }
    let form = form_html(&page.body, "language-content-settings-form");
    let fields = all_fields(form);
    let successful = fields
        .iter()
        .filter(|(n, _)| n != "form_build_id" && n != "form_token")
        .count();
    assert_eq!(successful, 182, "checked and filled controls");
    assert!(fields.contains(&(
        "settings[media][audio][columns][thumbnail][alt]".into(),
        "alt".into()
    )));
    assert!(fields.contains(&(
        "settings[path_alias][path_alias][settings][language][langcode]".into(),
        "und".into()
    )));

    // Translation of menu links: Spanish default, only the title translatable.
    let r = submit(
        &live,
        &admin,
        &[
            ("entity_types[menu_link_content]", Some("menu_link_content")),
            ("settings[menu_link_content][menu_link_content][translatable]", Some("1")),
            ("settings[menu_link_content][menu_link_content][settings][language][langcode]", Some("es")),
            ("settings[menu_link_content][menu_link_content][settings][language][language_alterable]", Some("1")),
            ("settings[menu_link_content][menu_link_content][fields][description]", None),
            ("settings[menu_link_content][menu_link_content][fields][changed]", None),
        ],
    )
    .await;
    assert_eq!(r.status, 303);
    assert!(r.body.contains("Settings successfully updated."));
    let menu = config(
        &conn,
        "language.content_settings.menu_link_content.menu_link_content",
    )
    .await;
    assert_eq!(at(&menu, "default_langcode"), "es");
    assert_eq!(at(&menu, "language_alterable"), "1");
    assert_eq!(
        at(&menu, "third_party_settings/content_translation/enabled"),
        "1"
    );
    assert_eq!(
        at(
            &menu,
            "third_party_settings/content_translation/bundle_settings/untranslatable_fields_hide"
        ),
        "0"
    );
    assert_eq!(at(&menu, "dependencies/module/0"), "content_translation");
    assert_eq!(at(&menu, "dependencies/module/1"), "menu_link_content");
    let description = config(
        &conn,
        "core.base_field_override.menu_link_content.menu_link_content.description",
    )
    .await;
    assert_eq!(at(&description, "translatable"), "");
    assert_eq!(at(&description, "label"), "Description");
    assert_eq!(
        at(&description, "dependencies/module/0"),
        "menu_link_content"
    );
    assert!(
        config(
            &conn,
            "core.base_field_override.menu_link_content.menu_link_content.changed"
        )
        .await
        .is_some()
    );
    assert!(
        config(
            &conn,
            "core.base_field_override.menu_link_content.menu_link_content.title"
        )
        .await
        .is_none()
    );
    // installFieldStorageDefinitions(): the metadata columns of menu links.
    for table in ["menu_link_content_data", "menu_link_content_field_revision"] {
        let cols = columns(&conn, table).await;
        for c in [
            "content_translation_source",
            "content_translation_outdated",
            "content_translation_uid",
            "content_translation_status",
            "content_translation_created",
        ] {
            assert!(cols.iter().any(|x| x == c), "{table}.{c}");
        }
    }
    // Every bundle of the listed entity types has its settings now.
    assert!(
        config(&conn, "language.content_settings.user.user")
            .await
            .is_some()
    );
    assert_eq!(
        at(
            &config(&conn, "language.content_settings.user.user").await,
            "third_party_settings/content_translation/enabled"
        ),
        ""
    );

    // Basic page: interface language without selector; audio: translation
    // with the thumbnail's alt only.
    let r = submit(
        &live,
        &admin,
        &[
            (
                "settings[node][page][settings][language][langcode]",
                Some("current_interface"),
            ),
            (
                "settings[node][page][settings][language][language_alterable]",
                None,
            ),
            ("settings[media][audio][translatable]", Some("1")),
            (
                "settings[media][audio][settings][content_translation][untranslatable_fields_hide]",
                Some("1"),
            ),
            ("settings[media][audio][columns][thumbnail][title]", None),
            ("settings[media][audio][fields][created]", None),
        ],
    )
    .await;
    assert_eq!(r.status, 303);
    let page_settings = config(&conn, "language.content_settings.node.page").await;
    assert_eq!(at(&page_settings, "default_langcode"), "current_interface");
    assert_eq!(at(&page_settings, "language_alterable"), "");
    let audio = config(&conn, "language.content_settings.media.audio").await;
    assert_eq!(
        at(&audio, "third_party_settings/content_translation/enabled"),
        "1"
    );
    assert_eq!(
        at(
            &audio,
            "third_party_settings/content_translation/bundle_settings/untranslatable_fields_hide"
        ),
        "1"
    );
    let thumbnail = config(&conn, "core.base_field_override.media.audio.thumbnail").await;
    assert_eq!(
        at(
            &thumbnail,
            "third_party_settings/content_translation/translation_sync/file"
        ),
        "0"
    );
    assert_eq!(
        at(
            &thumbnail,
            "third_party_settings/content_translation/translation_sync/alt"
        ),
        "alt"
    );
    assert_eq!(
        at(
            &thumbnail,
            "third_party_settings/content_translation/translation_sync/title"
        ),
        "0"
    );
    assert_eq!(
        at(&thumbnail, "dependencies/module/0"),
        "content_translation"
    );
    assert_eq!(at(&thumbnail, "dependencies/module/1"), "image");
    assert_eq!(at(&thumbnail, "dependencies/config/0"), "media.type.audio");
    assert_eq!(
        at(
            &config(&conn, "core.base_field_override.media.audio.created").await,
            "translatable"
        ),
        ""
    );

    // Validation: no translatable field; a locked language without selector.
    let r = submit(
        &live,
        &admin,
        &[
            ("entity_types[user]", Some("user")),
            ("settings[user][user][translatable]", Some("1")),
            ("settings[user][user][fields][changed]", None),
            ("settings[user][user][fields][user_picture]", None),
        ],
    )
    .await;
    assert_eq!(r.status, 200);
    assert!(r.body.contains("At least one field needs to be translatable to enable <em class=\"placeholder\">User</em> for translation."), "{}", r.body.len());
    let r = submit(
        &live,
        &admin,
        &[
            (
                "settings[taxonomy_term][tags][settings][language][langcode]",
                Some("zxx"),
            ),
            (
                "settings[taxonomy_term][tags][settings][language][language_alterable]",
                None,
            ),
        ],
    )
    .await;
    assert_eq!(r.status, 200);
    assert!(r.body.contains(
        "Translation is not supported if language is always one of: Not specified, Not applicable"
    ));
    assert_eq!(
        at(
            &config(&conn, "language.content_settings.taxonomy_term.tags").await,
            "default_langcode"
        ),
        "site_default"
    );

    // Media unchecked: no selector, no translation, every field untranslatable.
    let r = submit(&live, &admin, &[("entity_types[media]", None)]).await;
    assert_eq!(r.status, 303);
    let image = config(&conn, "language.content_settings.media.image").await;
    assert_eq!(at(&image, "language_alterable"), "");
    assert_eq!(
        at(&image, "third_party_settings/content_translation/enabled"),
        ""
    );
    let field = config(&conn, "field.field.media.image.field_media_image").await;
    assert_eq!(at(&field, "translatable"), "");
    assert_eq!(
        at(
            &field,
            "third_party_settings/content_translation/translation_sync"
        ),
        "<none>"
    );
    let name = config(&conn, "core.base_field_override.media.image.name").await;
    assert_eq!(at(&name, "translatable"), "");
    assert_eq!(at(&name, "required"), "1");

    // A configuration import: new settings of the user
    // bundle without translation add no column
    // (languageContentSettingsInsert()); the update that enables it adds
    // the metadata columns of users (languageContentSettingsUpdate()).
    let metadata = |cols: Vec<String>| -> Vec<String> {
        cols.into_iter()
            .filter(|c| c.starts_with("content_translation_"))
            .collect()
    };
    for (enabled, expected) in [
        ("false", Vec::<&str>::new()),
        (
            "true",
            vec![
                "content_translation_source",
                "content_translation_outdated",
                "content_translation_uid",
                "content_translation_status",
            ],
        ),
    ] {
        let data = rupal_yaml::decode(
            format!(
                "langcode: en\nstatus: true\ndependencies:\n  module:\n    - content_translation\n\
                 third_party_settings:\n  content_translation:\n    enabled: {enabled}\n\
                 \x20   bundle_settings:\n      untranslatable_fields_hide: '0'\n\
                 id: user.user\ntarget_entity_type_id: user\ntarget_bundle: user\n\
                 default_langcode: site_default\nlanguage_alterable: false\n"
            )
            .as_bytes(),
        )
        .unwrap();
        let mut source = rupal_installer::config_importer::StorageData::active(&conn)
            .await
            .unwrap();
        source.replace("language.content_settings.user.user", data);
        let mut importer = rupal_installer::config_importer::ConfigImporter::new(&conn, source)
            .await
            .unwrap();
        assert!(importer.validate(&conn, true).await.unwrap(), "{enabled}");
        importer
            .run_step(
                &conn,
                &rupal_installer::module_installer::ModuleOptions::new(),
                rupal_installer::config_importer::Step::ProcessConfigurations,
            )
            .await
            .unwrap();
        assert_eq!(
            at(
                &config(&conn, "language.content_settings.user.user").await,
                "third_party_settings/content_translation/enabled"
            ),
            if enabled == "true" { "1" } else { "" }
        );
        assert_eq!(
            metadata(columns(&conn, "users_field_data").await),
            expected,
            "enabled: {enabled}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
