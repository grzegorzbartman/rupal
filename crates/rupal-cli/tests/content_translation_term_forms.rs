//! The content translation forms of taxonomy terms on Rupal's demo site: add a Spanish translation of a new
//! tag (`ContentTranslationController::add()` with
//! `TermTranslationHandler::entityFormAlter()`), edit it on the term's own
//! edit form in Spanish, delete it on the term's delete form in Spanish
//! (`ContentEntityDeleteForm` of a translation). The steps of
//! `parity/content_translation/term_journey.py`; the rows, messages and
//! redirects are PHP's (the journey on a PHP `demo_umami` scratch site).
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
fn install(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-ct-{name}-forms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-ct-term-forms-test-salt-0123456789\"\n\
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
    let not_implemented = header_text("x-rupal-not-implemented-reason");
    let location = header_text("location");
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

async fn number(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::new())
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .and_then(|v| v.parse().ok())
        .unwrap()
}

/// The control `name` is a disabled input (a browser does not submit it).
fn disabled(form: &str, name: &str) -> bool {
    regex::Regex::new(r"<input\b[^>]*>")
        .unwrap()
        .find_iter(form)
        .map(|m| m.as_str())
        .any(|tag| tag.contains(&format!("name=\"{name}\"")) && tag.contains(" disabled"))
}

/// Gets `path`, posts its form `form_id` with the successful controls and
/// `changes`; returns the GET page and the POST response.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    form_id: &str,
    changes: &[(&str, &str)],
    op: &str,
) -> (String, Response) {
    let page = send(live, "GET", path, cookie, None).await;
    assert_eq!(page.status, 200, "GET {path}: {:?}", page.not_implemented);
    let form = form_html(&page.body, form_id);
    let mut fields: Vec<(String, String)> = all_fields(form)
        .into_iter()
        .filter(|(n, _)| !disabled(form, n))
        .collect();
    for (k, v) in hidden(form) {
        if !fields.iter().any(|(n, _)| *n == k) {
            fields.push((k, v));
        }
    }
    for (k, v) in changes {
        fields.retain(|(n, _)| n != k);
        fields.push(((*k).to_owned(), (*v).to_owned()));
    }
    fields.push(("op".to_owned(), op.to_owned()));
    let r = send(live, "POST", path, cookie, Some(&fields)).await;
    assert!(
        matches!(r.status, 302 | 303),
        "POST {path}: {} {:?}",
        r.status,
        r.not_implemented
    );
    (page.body, r)
}

type Row = (String, String, String, String, String);

/// The rows of the term in the data table: (langcode, name, source,
/// outdated, uid).
async fn rows(conn: &Connection, tid: i64) -> Vec<Row> {
    conn.fetch_all(
        &format!(
            "SELECT langcode, name, content_translation_source, content_translation_outdated, \
             content_translation_uid FROM taxonomy_term_field_data WHERE tid = {tid} ORDER BY langcode"
        ),
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        let t = |c: &str| r.get(c).and_then(|v| v.to_php_string()).unwrap_or_default();
        (
            t("langcode"),
            t("name"),
            t("content_translation_source"),
            t("content_translation_outdated"),
            t("content_translation_uid"),
        )
    })
    .collect()
}

async fn last_log(conn: &Connection) -> (String, String, String) {
    let r = conn
        .fetch_all(
            // automated_cron runs after responses on the demo site and may write
            // its own rows (`cron` channel) between a submit and this read.
            "SELECT type, message, link FROM watchdog WHERE type <> 'cron' ORDER BY wid DESC LIMIT 1",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap();
    let t = |c: &str| {
        r[0].get(c)
            .and_then(|v| v.to_php_string())
            .unwrap_or_default()
    };
    (t("type"), t("message"), t("link"))
}

fn row(lc: &str, name: &str, source: &str) -> Row {
    (
        lc.into(),
        name.into(),
        source.into(),
        "0".into(),
        "1".into(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn term_translation_add_edit_delete() {
    let dir = install("term");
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

    submit(
        &live,
        &admin,
        "/admin/structure/taxonomy/manage/tags/add",
        "taxonomy-term-tags-form",
        &[("name[0][value]", "Translated tag")],
        "Save",
    )
    .await;
    let tid = number(&conn, "SELECT MAX(tid) FROM taxonomy_term_field_data").await;
    let new_uid = rows(&conn, tid).await[0].4.clone();
    let row = |lc: &str, name: &str, source: &str| {
        let mut r = row(lc, name, source);
        if lc == "en" {
            r.4.clone_from(&new_uid);
        }
        r
    };
    assert_eq!(
        rows(&conn, tid).await,
        vec![row("en", "Translated tag", "und")]
    );

    // Add: the term form of a new Spanish translation.
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/taxonomy/term/{tid}/translations/add/en/es"),
        "taxonomy-term-tags-form",
        &[("name[0][value]", "Etiqueta traducida")],
        "Save",
    )
    .await;
    assert!(
        page.contains("Create <em class=\"placeholder\">Spanish</em> translation of <em class=\"placeholder\">Translated tag</em>"),
        "add page title"
    );
    assert!(
        page.contains("name=\"content_translation[uid]\""),
        "Translation details"
    );
    assert!(
        !page.contains("name=\"content_translation[status]\""),
        "term status hidden"
    );
    // TermTranslationHandler::entityFormSave(): the translation's edit form.
    assert!(
        r.location
            .as_deref()
            .unwrap()
            .ends_with(&format!("/es/taxonomy/term/{tid}/edit")),
        "{:?}",
        r.location
    );
    assert_eq!(
        rows(&conn, tid).await,
        vec![
            row("en", "Translated tag", "und"),
            row("es", "Etiqueta traducida", "en"),
        ]
    );
    assert_eq!(
        last_log(&conn).await,
        (
            "taxonomy".into(),
            "Updated term %term.".into(),
            format!("<a href=\"/es/taxonomy/term/{tid}/edit\" hreflang=\"es\">Edit</a>"),
        )
    );

    // Edit: the term's own edit form in Spanish (the manage route is for
    // translators without edit access).
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/taxonomy/term/{tid}/edit"),
        "taxonomy-term-tags-form",
        &[("name[0][value]", "Etiqueta editada")],
        "Save",
    )
    .await;
    assert!(
        page.contains(&format!("/es/taxonomy/term/{tid}/delete?destination=")),
        "delete translation link"
    );
    assert!(page.contains("name=\"content_translation[retranslate]\""));
    assert!(
        r.location
            .as_deref()
            .unwrap()
            .ends_with(&format!("/es/taxonomy/term/{tid}")),
        "{:?}",
        r.location
    );
    assert_eq!(
        rows(&conn, tid).await,
        vec![
            row("en", "Translated tag", "und"),
            row("es", "Etiqueta editada", "en"),
        ]
    );
    // The manage edit route: forbidden for an editor of the term.
    let forbidden = send(
        &live,
        "GET",
        &format!("/es/taxonomy/term/{tid}/translations/edit/es"),
        &admin,
        None,
    )
    .await;
    assert_eq!(forbidden.status, 403);

    // Delete: the term's delete form in Spanish.
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/taxonomy/term/{tid}/delete"),
        "taxonomy-term-tags-delete-form",
        &[],
        "Delete Spanish translation",
    )
    .await;
    assert!(
        page.contains(
            "Are you sure you want to delete the Spanish translation of the taxonomy term"
        )
    );
    let location = r.location.unwrap();
    assert!(
        location.ends_with(&format!("/taxonomy/term/{tid}")) && !location.contains("/es/"),
        "{location}"
    );
    assert_eq!(
        rows(&conn, tid).await,
        vec![row("en", "Translated tag", "und")]
    );
    assert_eq!(
        last_log(&conn).await,
        (
            "taxonomy".into(),
            "The @entity-type %label @language translation has been deleted.".into(),
            String::new(),
        )
    );
    // The term itself stays.
    let page = send(&live, "GET", &format!("/taxonomy/term/{tid}"), &admin, None).await;
    assert_eq!(page.status, 200);
    let _ = std::fs::remove_dir_all(&dir);
}

/// (langcode, label, source) of the rows of an entity's data table.
async fn label_rows(
    conn: &Connection,
    table: &str,
    id: &str,
    eid: i64,
    label: &str,
) -> Vec<(String, String, String)> {
    conn.fetch_all(
        &format!(
            "SELECT langcode, {label}, content_translation_source FROM {table} \
             WHERE {id} = {eid} ORDER BY langcode"
        ),
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        let t = |c: &str| r.get(c).and_then(|v| v.to_php_string()).unwrap_or_default();
        (t("langcode"), t(label), t("content_translation_source"))
    })
    .collect()
}

fn lr(lc: &str, label: &str, source: &str) -> (String, String, String) {
    (lc.into(), label.into(), source.into())
}

/// The translation forms of content blocks and media: the block and media steps of
/// `parity/content_translation/term_journey.py` on Rupal's demo site.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn block_content_and_media_translation_forms() {
    let dir = install("block-media");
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

    // Content block: add, translation add, edit, delete.
    submit(
        &live,
        &admin,
        "/block/add/basic",
        "block-content-basic-form",
        &[("info[0][value]", "Journey block")],
        "Save",
    )
    .await;
    let bid = number(&conn, "SELECT MAX(id) FROM block_content").await;
    let blocks = async || label_rows(&conn, "block_content_field_data", "id", bid, "info").await;
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/admin/content/block/{bid}/translations/add/en/es"),
        "block-content-basic-add-form",
        &[("info[0][value]", "Bloque del viaje")],
        "Save",
    )
    .await;
    assert!(
        page.contains("name=\"content_translation[status]\""),
        "Translation details"
    );
    assert!(
        r.location
            .as_deref()
            .unwrap()
            .ends_with("/es/admin/content/block"),
        "{:?}",
        r.location
    );
    assert_eq!(
        blocks().await,
        vec![
            lr("en", "Journey block", "und"),
            lr("es", "Bloque del viaje", "en")
        ]
    );
    assert_eq!(last_log(&conn).await.1, "@type: updated %info.");
    let (page, _) = submit(
        &live,
        &admin,
        &format!("/es/admin/content/block/{bid}"),
        "block-content-basic-edit-form",
        &[("info[0][value]", "Bloque editado")],
        "Save",
    )
    .await;
    assert!(
        page.contains(&format!(
            "/es/admin/content/block/{bid}/delete?destination="
        )),
        "delete translation link"
    );
    assert_eq!(
        blocks().await,
        vec![
            lr("en", "Journey block", "und"),
            lr("es", "Bloque editado", "en")
        ]
    );
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/admin/content/block/{bid}/delete"),
        "block-content-basic-delete-form",
        &[],
        "Delete Spanish translation",
    )
    .await;
    assert!(
        page.contains(
            "Are you sure you want to delete the Spanish translation of the content block"
        )
    );
    let location = r.location.unwrap();
    assert!(
        location.ends_with(&format!("/admin/content/block/{bid}")) && !location.contains("/es/"),
        "{location}"
    );
    assert_eq!(blocks().await, vec![lr("en", "Journey block", "und")]);
    assert_eq!(
        last_log(&conn).await.1,
        "The @entity-type %label @language translation has been deleted."
    );

    // Media: the first image item; its Spanish translation is deleted first
    // when the demo has one, then added and edited.
    let mid = number(
        &conn,
        "SELECT MIN(mid) FROM media_field_data WHERE bundle = 'image'",
    )
    .await;
    let media = async || label_rows(&conn, "media_field_data", "mid", mid, "name").await;
    let english = media().await[0].1.clone();
    if media().await.len() > 1 {
        let (_, r) = submit(
            &live,
            &admin,
            &format!("/es/media/{mid}/delete"),
            "media-image-delete-form",
            &[],
            "Delete Spanish translation",
        )
        .await;
        assert!(r.location.unwrap().ends_with(&format!("/media/{mid}/edit")));
        assert_eq!(media().await.len(), 1);
    }
    let (page, r) = submit(
        &live,
        &admin,
        &format!("/es/media/{mid}/edit/translations/add/en/es"),
        "media-image-add-form",
        &[("name[0][value]", "Medio del viaje")],
        "Save",
    )
    .await;
    assert!(
        page.contains("name=\"content_translation[uid]\""),
        "Translation details"
    );
    assert!(
        r.location
            .as_deref()
            .unwrap()
            .ends_with("/es/admin/content/media"),
        "{:?}",
        r.location
    );
    assert_eq!(
        media().await,
        vec![lr("en", &english, "und"), lr("es", "Medio del viaje", "en")]
    );
    assert_eq!(
        last_log(&conn).await,
        (
            "media".into(),
            "@type: updated %label.".into(),
            format!("<a href=\"/es/media/{mid}/edit\" hreflang=\"es\">View</a>"),
        )
    );
    submit(
        &live,
        &admin,
        &format!("/es/media/{mid}/edit"),
        "media-image-edit-form",
        &[("name[0][value]", "Medio editado")],
        "Save",
    )
    .await;
    assert_eq!(
        media().await,
        vec![lr("en", &english, "und"), lr("es", "Medio editado", "en")]
    );
    let _ = std::fs::remove_dir_all(&dir);
}
