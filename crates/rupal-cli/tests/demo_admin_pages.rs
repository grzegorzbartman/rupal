//! The demo_umami admin pages that answered 501 after the phase 13 route
//! crawl (docs/guides/independence.md section 11, "Still 501 on
//! demo_umami"): each answers 200 as admin on Rupal's demo site, without
//! the `X-Rupal-Not-Implemented` header, and shows the text PHP shows
//! (Drupal 12.0.0-rc1 `demo_umami` scratch site, compared page by page; see
//! the cases). The
//! submits compare their messages, redirects and saved config with PHP's.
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
    let dir = std::env::temp_dir().join(format!("rupal-demo-admin-pages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-demo-admin-pages-test-salt-0123456789\"\n\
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

/// The text of the page without tags.
fn text(html: &str) -> String {
    let tags = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let ws = regex::Regex::new(r"\s+").unwrap();
    ws.replace_all(&tags.replace_all(html, " "), " ")
        .replace("&#039;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

async fn config_names(conn: &Connection, like: &str) -> Vec<String> {
    let rows = conn
        .fetch_all(
            "SELECT [name] FROM {config} WHERE [collection] = '' AND [name] LIKE :n ORDER BY [name]",
            &rupal_database::args![":n" => like.to_owned()],
        )
        .await
        .unwrap();
    rows.iter()
        .filter_map(|r| r.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demo_admin_pages_answer_like_php() {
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
    // (URI, texts of the page; the PHP page of the same URI shows them).
    let cases: &[(&str, &[&str])] = &[
        // ContentTranslationController::overview() of the other entity
        // types.
        (
            "/admin/content/block/1/translations",
            &[
                "Translations of",
                "English (Original language)",
                "Spanish",
                "Published",
            ],
        ),
        (
            "/media/1/edit/translations",
            &["Translations of", "English (Original language)", "Spanish"],
        ),
        (
            "/taxonomy/term/1/translations",
            &["Translations of Desserts", "Postres", "Published"],
        ),
        // Field UI of media types.
        (
            "/admin/structure/media/manage/image/fields",
            &["field_media_image", "Image"],
        ),
        (
            "/admin/structure/media/manage/image/form-display",
            &["Name", "field_media_image", "Textfield"],
        ),
        (
            "/admin/structure/media/manage/image/display",
            &["Enabled view modes", "Media library"],
        ),
        // Media revisions.
        ("/media/1/revisions", &["Current revision"]),
        ("/media/1/revisions/1/view", &["Revision of"]),
        // MediaTypeDeleteConfirmForm: refused while items exist.
        (
            "/admin/structure/media/manage/image/delete",
            &[
                "Are you sure you want to delete the media type Image?",
                "You can not remove this media type until you have removed all of the Image media items.",
            ],
        ),
        (
            "/admin/structure/media/manage/audio/delete",
            &["This action cannot be undone."],
        ),
        // NegotiationUrlForm and NegotiationBrowserForm.
        (
            "/admin/config/regional/language/detection/url",
            &[
                "Part of the URL that determines language",
                "Path prefix configuration",
                "path prefix (Default language)",
                "Domain configuration",
            ],
        ),
        (
            "/admin/config/regional/language/detection/browser",
            &[
                "Browser language code",
                "Add a new mapping",
                "Site language",
            ],
        ),
        // ContentModerationConfigureEntityTypesForm.
        (
            "/admin/config/workflow/workflows/manage/editorial/type/node",
            &[
                "Select the content types for the Editorial workflow",
                "All content types",
                "Recipe",
            ],
        ),
        (
            "/admin/config/workflow/workflows/manage/editorial/type/media",
            &["Select the media types for the Editorial workflow", "Image"],
        ),
        // MediaEmbed::settingsForm() on the text format forms.
        (
            "/admin/config/content/formats/manage/basic_html",
            &[
                "Default view mode",
                "Media types selectable in the Media Library",
                "View modes selectable in the 'Edit media' dialog",
            ],
        ),
        (
            "/admin/config/content/formats/add",
            &["Media types selectable in the Media Library"],
        ),
        // LinkWidget::formElement() on the content block form.
        (
            "/admin/content/block/1",
            &[
                "URL",
                "Link text",
                "Start typing the title of a piece of content to select it.",
            ],
        ),
        // The config entity and field mappers of config_translation: the mapper list, the entity lists and the overviews.
        (
            "/admin/config/regional/config-translation",
            &[
                "This page lists all configuration items on your site that have translatable text",
                "Content block fields",
                "Taxonomy vocabulary",
                "System maintenance",
            ],
        ),
        (
            "/admin/config/regional/config-translation/node_fields",
            &[
                "Field",
                "Content type",
                "Cooking time",
                "Recipe",
                "Translate",
            ],
        ),
        (
            "/admin/config/regional/config-translation/taxonomy_term_fields",
            &["There are no fields yet."],
        ),
        (
            "/admin/config/regional/config-translation/block",
            &["Block", "Theme", "Category", "Translate"],
        ),
        (
            "/admin/config/media/image-styles/manage/large/translate",
            &[
                "Translations for Large (480×480) image style",
                "English (original)",
                "Spanish",
            ],
        ),
        (
            "/admin/structure/types/manage/recipe/fields/node.recipe.field_tags/translate",
            &["Translations for Tags", "English (original)"],
        ),
        (
            "/admin/config/people/accounts/fields/user.user.user_picture/translate",
            &["Translations for Picture"],
        ),
        (
            "/admin/config/workflow/workflows/manage/editorial/translate",
            &["Translations for Editorial workflow"],
        ),
        (
            "/admin/config/media/image-styles/manage/large/translate/es/add",
            &[
                "Add Spanish translation for Large (480×480) image style",
                "Label (English)",
                "Spanish",
            ],
        ),
        // NegotiationConfigureForm and LanguageAddForm.
        (
            "/admin/config/regional/language/detection",
            &[
                "Interface text language detection",
                "Content language detection",
                "Customize Content language detection to differ from Interface text language detection settings",
                "Account administration pages",
                "Determines the content language from the request parameter named 'language_content_entity'.",
            ],
        ),
        (
            "/admin/config/regional/language/add",
            &[
                "Add a language to be supported by your site.",
                "Afrikaans",
                "Custom language...",
                "Direction that text in this language is presented.",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (uri, needles) in cases {
        let r = send(&live, "GET", uri, &admin, None).await;
        let page = text(&r.body);
        let missing: Vec<&&str> = needles.iter().filter(|n| !page.contains(**n)).collect();
        if r.status != 200 || r.not_implemented.is_some() || !missing.is_empty() {
            failures.push(format!(
                "{uri}: status {} {:?}, missing {missing:?}",
                r.status, r.not_implemented
            ));
        }
    }
    // Deleting the unused Audio type removes what PHP removes (the type,
    // its field and storage, its displays), says so and goes to the list.
    let page = send(
        &live,
        "GET",
        "/admin/structure/media/manage/audio/delete",
        &admin,
        None,
    )
    .await;
    let mut form = hidden(&page.body);
    form.push(("op".into(), "Delete".into()));
    let r = send(
        &live,
        "POST",
        "/admin/structure/media/manage/audio/delete",
        &admin,
        Some(&form),
    )
    .await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    assert_eq!(
        r.location.as_deref(),
        Some("http://127.0.0.1/en/admin/structure/media")
    );
    let list = send(&live, "GET", "/admin/structure/media", &admin, None).await;
    assert!(
        text(&list.body).contains("The media type Audio has been deleted."),
        "no message"
    );
    assert_eq!(
        config_names(&conn, "%audio%").await,
        Vec::<String>::new(),
        "audio config left"
    );
    // The link widget of the banner block: PHP's message for a path without
    // a slash, then the row PHP writes for `/about` (`internal:/about`,
    // `options` `a:0:{}`); a second save validates the stored options.
    let page = send(&live, "GET", "/admin/content/block/1", &admin, None).await;
    let form = with_values(
        all_fields(form_html(
            &page.body,
            "block-content-banner-block-edit-form",
        )),
        &[
            ("field_content_link[0][uri]", "recipes"),
            ("field_content_link[0][title]", "About"),
            ("op", "Save"),
        ],
    );
    let r = send(&live, "POST", "/admin/content/block/1", &admin, Some(&form)).await;
    assert_eq!(r.status, 200, "{:?}", r.not_implemented);
    assert!(
        text(&r.body).contains(
            "Enter a content title to select it, or enter an internal path starting with /, ? or #."
        ),
        "no link validation message"
    );
    for _ in 0..2 {
        let page = send(&live, "GET", "/admin/content/block/1", &admin, None).await;
        let form = with_values(
            all_fields(form_html(
                &page.body,
                "block-content-banner-block-edit-form",
            )),
            &[
                ("field_content_link[0][uri]", "/about"),
                ("field_content_link[0][title]", "About"),
                ("op", "Save"),
            ],
        );
        let r = send(&live, "POST", "/admin/content/block/1", &admin, Some(&form)).await;
        assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    }
    let rows = conn
        .fetch_all(
            "SELECT [field_content_link_uri], [field_content_link_title], [field_content_link_options] FROM {block_content__field_content_link} WHERE [entity_id] = 1 AND [langcode] = 'en'",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let col = |k: &str| {
        rows.first()
            .and_then(|r| r.get(k))
            .and_then(|v| v.to_php_string())
            .unwrap_or_default()
    };
    assert_eq!(
        (
            col("field_content_link_uri"),
            col("field_content_link_title"),
            col("field_content_link_options")
        ),
        ("internal:/about".into(), "About".into(), "a:0:{}".into())
    );
    // A browser mapping: `setData(['map' => ...])` keeps no `_core` (PHP's
    // row after the same submit).
    let page = send(
        &live,
        "GET",
        "/admin/config/regional/language/detection/browser",
        &admin,
        None,
    )
    .await;
    let mut form = hidden(&page.body);
    form.push(("new_mapping[browser_langcode]".into(), "pt-br".into()));
    form.push(("new_mapping[drupal_langcode]".into(), "es".into()));
    form.push(("op".into(), "Save configuration".into()));
    let r = send(
        &live,
        "POST",
        "/admin/config/regional/language/detection/browser",
        &admin,
        Some(&form),
    )
    .await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    let row = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = 'language.mappings'",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let data = row
        .first()
        .and_then(|r| r.get("data"))
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    assert!(
        data.starts_with("a:1:{s:3:\"map\";") && data.contains("s:5:\"pt-br\";s:2:\"es\";"),
        "language.mappings: {data}"
    );
    // Validation: PHP's message for an invalid code.
    let page = send(
        &live,
        "GET",
        "/admin/config/regional/language/detection/browser",
        &admin,
        None,
    )
    .await;
    let mut form = hidden(&page.body);
    form.push(("new_mapping[browser_langcode]".into(), "PT_br".into()));
    form.push(("new_mapping[drupal_langcode]".into(), "es".into()));
    form.push(("op".into(), "Save configuration".into()));
    let r = send(
        &live,
        "POST",
        "/admin/config/regional/language/detection/browser",
        &admin,
        Some(&form),
    )
    .await;
    assert_eq!(r.status, 200);
    assert!(
        text(&r.body)
            .contains("Browser language codes can only contain lowercase letters and a hyphen(-)."),
        "no validation message"
    );
    // A config entity translation: add, edit back to the source text (the
    // override row goes), add again, delete; statuses, redirects, messages
    // and `language.es` rows of PHP's demo_umami scratch site.
    let base = "/admin/config/media/image-styles/manage/large/translate";
    let label = "translation[config_names][image.style.large][label]";
    let override_row = |conn: Arc<Connection>| async move {
        conn.fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = 'language.es' AND [name] = 'image.style.large'",
            &rupal_database::args![],
        )
        .await
        .unwrap()
        .first()
        .and_then(|r| r.get("data"))
        .and_then(|v| v.to_php_string())
    };
    for (op, form_id, value, message, row) in [
        (
            "add",
            "config-translation-add-form",
            "Grande",
            "Successfully saved Spanish translation.",
            Some("a:1:{s:5:\"label\";s:6:\"Grande\";}"),
        ),
        (
            "edit",
            "config-translation-edit-form",
            "Large (480×480)",
            "Spanish translation was not added. To add a translation, you must modify the configuration.",
            None,
        ),
        (
            "add",
            "config-translation-add-form",
            "Grande",
            "Successfully saved Spanish translation.",
            Some("a:1:{s:5:\"label\";s:6:\"Grande\";}"),
        ),
    ] {
        let uri = format!("{base}/es/{op}");
        let page = send(&live, "GET", &uri, &admin, None).await;
        let form = with_values(
            all_fields(form_html(&page.body, form_id)),
            &[(label, value), ("op", "Save translation")],
        );
        let r = send(&live, "POST", &uri, &admin, Some(&form)).await;
        assert_eq!(r.status, 303, "{uri}: {}", text(&r.body));
        assert_eq!(
            r.location.as_deref(),
            Some(format!("http://127.0.0.1/en{base}").as_str())
        );
        let overview = send(&live, "GET", base, &admin, None).await;
        assert!(text(&overview.body).contains(message), "{uri}: no message");
        assert_eq!(override_row(Arc::clone(&conn)).await.as_deref(), row);
    }
    let uri = format!("{base}/es/delete");
    let page = send(&live, "GET", &uri, &admin, None).await;
    assert!(
        text(&page.body).contains(
            "Are you sure you want to delete the Spanish translation of Large (480×480) image style?"
        ),
        "no delete question"
    );
    let mut form = hidden(&page.body);
    form.push(("op".into(), "Delete".into()));
    let r = send(&live, "POST", &uri, &admin, Some(&form)).await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    let overview = send(&live, "GET", base, &admin, None).await;
    assert!(
        text(&overview.body)
            .contains("Spanish translation of Large (480×480) image style was deleted"),
        "no delete message"
    );
    assert_eq!(override_row(Arc::clone(&conn)).await, None);
    // NegotiationConfigureForm: an unchanged submit keeps `language.types`
    // (PHP's row after the same submit), says so and lands on the form.
    let types_row = |conn: Arc<Connection>, name: &'static str| async move {
        conn.fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :n",
            &rupal_database::args![":n" => name],
        )
        .await
        .unwrap()
        .first()
        .and_then(|r| r.get("data"))
        .and_then(|v| v.to_php_string())
        .unwrap_or_default()
    };
    let before = types_row(Arc::clone(&conn), "language.types").await;
    let uri = "/admin/config/regional/language/detection";
    let page = send(&live, "GET", uri, &admin, None).await;
    let form = with_values(
        all_fields(form_html(&page.body, "language-negotiation-configure-form")),
        &[("op", "Save settings")],
    );
    let r = send(&live, "POST", uri, &admin, Some(&form)).await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    assert_eq!(
        r.location.as_deref(),
        Some("http://127.0.0.1/en/admin/config/regional/language/detection")
    );
    let page = send(&live, "GET", uri, &admin, None).await;
    assert!(text(&page.body).contains("Language detection configuration saved."));
    assert_eq!(types_row(Arc::clone(&conn), "language.types").await, before);
    // LanguageAddForm: the predefined button with "Custom language..."
    // gives PHP's message only (`#limit_validation_errors`); Dutch is added
    // through the translation update batch (302 to `/en/batch`).
    let uri = "/admin/config/regional/language/add";
    let page = send(&live, "GET", uri, &admin, None).await;
    let fields = all_fields(form_html(&page.body, "language-admin-add-form"));
    let mut form = with_values(fields.clone(), &[("predefined_langcode", "custom")]);
    form.push(("add_language".into(), "Add language".into()));
    let r = send(&live, "POST", uri, &admin, Some(&form)).await;
    assert_eq!(r.status, 200);
    let body = text(&r.body);
    assert!(
        body.contains(
            "Fill in the language details and save the language with Add custom language"
        ) && !body.contains("Language code field is required."),
        "{body}"
    );
    let mut form = with_values(fields, &[("predefined_langcode", "nl")]);
    form.push(("add_language".into(), "Add language".into()));
    let r = send(&live, "POST", uri, &admin, Some(&form)).await;
    assert_eq!(r.status, 302, "{}", text(&r.body));
    let mut location = r.location.unwrap_or_default();
    assert!(location.contains("/en/batch?id="), "{location}");
    let mut last = String::new();
    let refresh_re = regex::Regex::new(r#"http-equiv="Refresh" content="0; URL=([^"]+)""#).unwrap();
    for _ in 0..10 {
        let path = location.trim_start_matches("http://127.0.0.1").to_owned();
        let r = send(&live, "GET", &path, &admin, None).await;
        if let Some(next) = r.location {
            location = next;
            continue;
        }
        let refresh = refresh_re.captures(&r.body).map(|c| unescape(&c[1]));
        match refresh {
            Some(next) if path.contains("/batch") => location = next,
            _ => {
                last = text(&r.body);
                break;
            }
        }
    }
    for message in [
        "The language Dutch has been created and can now be used.",
        "Use one of the language switcher blocks to allow site visitors to switch between languages.",
        "No configuration objects have been updated.",
    ] {
        assert!(last.contains(message), "no message {message}: {last}");
    }
    let nl = types_row(Arc::clone(&conn), "language.entity.nl").await;
    assert!(
        nl.ends_with(
            "s:2:\"id\";s:2:\"nl\";s:5:\"label\";s:5:\"Dutch\";s:9:\"direction\";s:3:\"ltr\";s:6:\"weight\";i:2;s:6:\"locked\";b:0;}"
        ),
        "{nl}"
    );
    let negotiation = types_row(Arc::clone(&conn), "language.negotiation").await;
    assert!(
        negotiation.contains(
            "s:8:\"prefixes\";a:3:{s:2:\"en\";s:2:\"en\";s:2:\"es\";s:2:\"es\";s:2:\"nl\";s:2:\"nl\";}s:7:\"domains\";a:3:{s:2:\"en\";s:0:\"\";s:2:\"es\";s:0:\"\";s:2:\"nl\";s:0:\"\";}"
        ),
        "{negotiation}"
    );
    assert!(
        types_row(Arc::clone(&conn), "language.entity.und")
            .await
            .contains("s:6:\"weight\";i:3;"),
        "und weight"
    );
    // LanguageListBuilder::submitForm(): a changed weight,
    // a new default language (the redirect in that language) and back;
    // the rows, statuses and redirects of PHP's `lld-scratch` journey
    // (parity/language/delete_journey.py).
    let uri = "/admin/config/regional/language";
    let overview = |values: Vec<(&'static str, &'static str)>| {
        let live = Arc::clone(&live);
        let admin = admin.clone();
        async move {
            let page = send(&live, "GET", uri, &admin, None).await;
            assert_eq!(page.status, 200, "{:?}", page.not_implemented);
            let mut values = values;
            values.push(("op", "Save configuration"));
            let form = with_values(
                all_fields(form_html(&page.body, "language-admin-overview-form")),
                &values,
            );
            send(&live, "POST", uri, &admin, Some(&form)).await
        }
    };
    let r = overview(vec![("languages[nl][weight]", "-5")]).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    assert_eq!(
        r.location.as_deref(),
        Some("http://127.0.0.1/en/admin/config/regional/language")
    );
    let nl = types_row(Arc::clone(&conn), "language.entity.nl").await;
    assert!(nl.contains("s:6:\"weight\";i:-5;"), "{nl}");
    let page = send(
        &live,
        "GET",
        "/en/admin/config/regional/language",
        &admin,
        None,
    )
    .await;
    assert!(text(&page.body).contains("Configuration saved."));
    let r = overview(vec![("site_default_language", "es")]).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    assert_eq!(
        r.location.as_deref(),
        Some("http://127.0.0.1/es/admin/config/regional/language")
    );
    assert!(
        types_row(Arc::clone(&conn), "system.site")
            .await
            .contains("s:16:\"default_langcode\";s:2:\"es\";")
    );
    let r = overview(vec![("site_default_language", "en")]).await;
    assert_eq!(r.status, 303);
    assert!(
        types_row(Arc::clone(&conn), "system.site")
            .await
            .contains("s:16:\"default_langcode\";s:2:\"en\";")
    );
    // LanguageDeleteForm: the config, its override in another language,
    // locale's translations and the language's override collection, the
    // URL prefix and domain, the message.
    let lid = conn
        .fetch_field(
            "SELECT [lid] FROM {locales_source} ORDER BY [lid]",
            &rupal_database::args![],
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    conn.query(
        "INSERT INTO {locales_target} ([lid], [translation], [language], [customized]) VALUES (:l, 'Thuis', 'nl', 1)",
        &rupal_database::args![":l" => lid.as_str()],
    )
    .await
    .unwrap();
    for (collection, name) in [
        ("language.nl", "system.site"),
        ("language.es", "language.entity.nl"),
    ] {
        conn.query(
            "INSERT INTO {config} ([collection], [name], [data]) VALUES (:c, :n, :d)",
            &rupal_database::args![
                ":c" => collection,
                ":n" => name,
                ":d" => "a:1:{s:4:\"name\";s:3:\"Xyz\";}",
            ],
        )
        .await
        .unwrap();
    }
    let uri = "/admin/config/regional/language/delete/nl";
    let page = send(&live, "GET", uri, &admin, None).await;
    let mut form = hidden(&page.body);
    form.push(("op".into(), "Delete".into()));
    let r = send(&live, "POST", uri, &admin, Some(&form)).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    assert_eq!(
        r.location.as_deref(),
        Some("http://127.0.0.1/en/admin/config/regional/language")
    );
    let page = send(
        &live,
        "GET",
        "/en/admin/config/regional/language",
        &admin,
        None,
    )
    .await;
    assert!(
        page.body.contains(
            "The <em class=\"placeholder\">Dutch</em> (<em class=\"placeholder\">nl</em>) language has been removed."
        ),
        "no delete message: {}",
        text(&page.body)
    );
    let count = |sql: &'static str| {
        let conn = Arc::clone(&conn);
        async move {
            conn.fetch_field(sql, &rupal_database::args![])
                .await
                .unwrap()
                .and_then(|v| v.to_php_string())
                .unwrap_or_default()
        }
    };
    assert_eq!(
        count("SELECT COUNT(*) FROM {config} WHERE [name] = 'language.entity.nl' OR [collection] = 'language.nl'").await,
        "0"
    );
    assert_eq!(
        count("SELECT COUNT(*) FROM {locales_target} WHERE [language] = 'nl'").await,
        "0"
    );
    let negotiation = types_row(Arc::clone(&conn), "language.negotiation").await;
    assert!(
        negotiation.contains(
            "s:8:\"prefixes\";a:2:{s:2:\"en\";s:2:\"en\";s:2:\"es\";s:2:\"es\";}s:7:\"domains\";a:2:{s:2:\"en\";s:0:\"\";s:2:\"es\";s:0:\"\";}"
        ),
        "{negotiation}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
