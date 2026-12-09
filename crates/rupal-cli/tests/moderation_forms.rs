//! content_moderation on the forms of taxonomy terms, content blocks and
//! media on a Rupal site (`standard` on
//! SQLite with `workflows`, `content_moderation` and `media`; the
//! `editorial` workflow moderates `tags`, `basic` and `image`), served in
//! process: for each type add (Draft), publish, a new draft of the
//! published entity (a pending revision, the redirect to the latest version
//! route), publish from the edit form, and the rows of the entity tables,
//! the revision tables and `content_moderation_state_field_data/_revision`.
//!
//! No Drupal file is read. The PHP parity of the same steps is
//! `parity/journeys/content_moderation/entity_forms.py` (scratch site).

// Integration test helpers may unwrap and panic.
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

/// Installs `standard`, then `workflows content_moderation media`.
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-cm-forms-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-cm-forms-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_public_base_url = \"/files\"\n\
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
    rupal(
        &dir,
        &[
            "pm:install",
            "workflows",
            "content_moderation",
            "media",
            "-y",
        ],
    );
    dir
}

async fn boot(dir: &Path) -> (axum::Router, Arc<Connection>) {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

struct Response {
    status: u16,
    cookies: Vec<String>,
    location: String,
    body: String,
    reason: String,
}

enum Part<'a> {
    Field(&'a str, String),
    File(&'a str, &'a str, &'a [u8]),
}

async fn request(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: &str,
    parts: Option<&[Part<'_>]>,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match parts {
        Some(parts) => {
            let boundary = "rupal-cm-boundary-41a7";
            req = req.header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            );
            let mut b: Vec<u8> = Vec::new();
            for p in parts {
                b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                match p {
                    Part::Field(name, value) => b.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                        )
                        .as_bytes(),
                    ),
                    Part::File(name, file, bytes) => {
                        b.extend_from_slice(
                            format!(
                                "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: image/png\r\n\r\n"
                            )
                            .as_bytes(),
                        );
                        b.extend_from_slice(bytes);
                        b.extend_from_slice(b"\r\n");
                    }
                }
            }
            b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Body::from(b)
        }
        None => Body::empty(),
    };
    // Boxed: the request future is large.
    let r = Box::pin(app.clone().oneshot(req.body(body).unwrap()))
        .await
        .unwrap();
    let status = r.status().as_u16();
    let header_text = |name: &str| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let location = header_text("location");
    let reason = header_text("x-rupal-not-implemented-reason");
    let cookies = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .collect();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        cookies,
        location,
        body: String::from_utf8_lossy(&body).into_owned(),
        reason,
    }
}

fn input_value(html: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default().replace("&amp;", "&"))
}

/// The successful controls of the entity form of a page (the form with a
/// `form_id` input): text, hidden and checked inputs, textareas, selected
/// options; no buttons or files.
fn form_fields(page: &str) -> Vec<(String, String)> {
    let forms = regex::Regex::new(r"(?s)<form[^>]*>.*?</form>").unwrap();
    let form = forms
        .find_iter(page)
        .map(|m| m.as_str())
        .find(|f| f.contains("name=\"form_build_id\"") && f.contains("-form\""))
        .unwrap_or(page);
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].replace("&amp;", "&").replace("&quot;", "\""))
    };
    let mut out = Vec::new();
    for m in regex::Regex::new(r"<input[^>]*>").unwrap().find_iter(form) {
        let tag = m.as_str();
        let Some(name) = attr(tag, "name") else {
            continue;
        };
        let kind = attr(tag, "type").unwrap_or_else(|| "text".into());
        match kind.as_str() {
            "submit" | "button" | "file" | "image" | "reset" => continue,
            "checkbox" | "radio" if !tag.contains(" checked") => continue,
            _ => {}
        }
        if tag.contains(" disabled") {
            continue;
        }
        out.push((name, attr(tag, "value").unwrap_or_default()));
    }
    for c in regex::Regex::new(r#"(?s)<textarea[^>]*name="([^"]*)"[^>]*>(.*?)</textarea>"#)
        .unwrap()
        .captures_iter(form)
    {
        out.push((c[1].to_owned(), c[2].replace("&amp;", "&")));
    }
    let option = regex::Regex::new(r"<option[^>]*>").unwrap();
    for c in regex::Regex::new(r#"(?s)<select[^>]*name="([^"]*)"[^>]*>(.*?)</select>"#)
        .unwrap()
        .captures_iter(form)
    {
        let options: Vec<&str> = option.find_iter(&c[2]).map(|m| m.as_str()).collect();
        let chosen = options
            .iter()
            .find(|o| o.contains(" selected"))
            .or(options.first());
        if let Some(o) = chosen {
            out.push((c[1].to_owned(), attr(o, "value").unwrap_or_default()));
        }
    }
    out
}

fn path(location: &str) -> String {
    location
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_owned()))
        .unwrap_or_else(|| location.to_owned())
}

/// The smallest valid PNG (1x1, transparent).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

/// GETs `uri`, then POSTs its form `form_id` with the hidden fields of the
/// page and `values`; `files` are file parts. Returns the POST response.
async fn submit(
    app: &axum::Router,
    cookie: &str,
    uri: &str,
    page: Option<&str>,
    values: &[(&str, &str)],
    files: &[Part<'_>],
) -> Response {
    let fetched;
    let page = match page {
        Some(p) => p,
        None => {
            let r = request(app, "GET", uri, cookie, None).await;
            assert_eq!(r.status, 200, "GET {uri}: {} {}", r.reason, r.body);
            fetched = r.body;
            &fetched
        }
    };
    let mut fields = form_fields(page);
    for (k, v) in values {
        match fields.iter_mut().find(|(n, _)| n == k) {
            Some(f) => f.1 = (*v).to_owned(),
            None => fields.push(((*k).to_owned(), (*v).to_owned())),
        }
    }
    let mut parts: Vec<Part<'_>> = fields
        .iter()
        .map(|(k, v)| Part::Field(k.as_str(), v.clone()))
        .collect();
    for f in files {
        if let Part::File(n, name, bytes) = f {
            parts.push(Part::File(n, name, bytes));
        }
    }
    request(app, "POST", uri, cookie, Some(&parts)).await
}

async fn rows(conn: &Connection, sql: &str) -> Vec<Vec<String>> {
    conn.fetch_all(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .iter()
        .map(|r| {
            r.columns()
                .iter()
                .map(|(_, v)| v.to_php_string().unwrap_or_else(|| "NULL".into()))
                .collect()
        })
        .collect()
}

/// The moderation state revisions of an entity: (revision of the entity,
/// state), and the state of the data table.
async fn states(conn: &Connection, entity_type: &str, id: &str) -> (Vec<Vec<String>>, String) {
    let revisions = rows(
        conn,
        &format!(
            "SELECT content_entity_revision_id, moderation_state FROM content_moderation_state_field_revision \
             WHERE content_entity_type_id = '{entity_type}' AND content_entity_id = {id} ORDER BY revision_id"
        ),
    )
    .await;
    let current = rows(
        conn,
        &format!(
            "SELECT moderation_state FROM content_moderation_state_field_data \
             WHERE content_entity_type_id = '{entity_type}' AND content_entity_id = {id}"
        ),
    )
    .await;
    (revisions, current[0][0].clone())
}

struct Type {
    entity_type: &'static str,
    id_key: &'static str,
    rev_key: &'static str,
    label_key: &'static str,
    data: &'static str,
    revision_data: &'static str,
    edit: &'static str,
    latest: &'static str,
    /// The redirect of a save without a pending revision (with `{id}`).
    saved: &'static str,
    /// The canonical route (with `{id}`).
    canonical: &'static str,
}

const TERM: Type = Type {
    entity_type: "taxonomy_term",
    id_key: "tid",
    rev_key: "revision_id",
    label_key: "name",
    data: "taxonomy_term_field_data",
    revision_data: "taxonomy_term_field_revision",
    edit: "/taxonomy/term/{id}/edit",
    latest: "/taxonomy/term/{id}/latest",
    saved: "/taxonomy/term/{id}",
    canonical: "/taxonomy/term/{id}",
};

const BLOCK: Type = Type {
    entity_type: "block_content",
    id_key: "id",
    rev_key: "revision_id",
    label_key: "info",
    data: "block_content_field_data",
    revision_data: "block_content_field_revision",
    edit: "/admin/content/block/{id}",
    latest: "/admin/content/block/{id}/latest",
    saved: "/admin/content/block",
    canonical: "/admin/content/block/{id}",
};

const MEDIA: Type = Type {
    entity_type: "media",
    id_key: "mid",
    rev_key: "vid",
    label_key: "name",
    data: "media_field_data",
    revision_data: "media_field_revision",
    edit: "/media/{id}/edit",
    latest: "/media/{id}/edit/latest",
    saved: "/admin/content/media",
    canonical: "/media/{id}/edit",
};

/// The data row (revision, status, label) and the revision rows
/// (revision, status, label, revision_default) of the entity.
async fn entity_rows(conn: &Connection, t: &Type, id: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let data = rows(
        conn,
        &format!(
            "SELECT {rev}, status, {label} FROM {table} WHERE {idk} = {id}",
            rev = t.rev_key,
            label = t.label_key,
            table = t.data,
            idk = t.id_key
        ),
    )
    .await;
    let revisions = rows(
        conn,
        &format!(
            "SELECT r.{rev}, r.status, r.{label}, b.revision_default FROM {table} r \
             JOIN {base}_revision b ON b.{rev} = r.{rev} WHERE r.{idk} = {id} ORDER BY r.{rev}",
            rev = t.rev_key,
            label = t.label_key,
            table = t.revision_data,
            base = t.entity_type,
            idk = t.id_key
        ),
    )
    .await;
    (data[0].clone(), revisions)
}

/// The steps after the add form: publish, new draft (pending revision),
/// the latest version page, publish from the edit form.
async fn moderate(
    app: &axum::Router,
    conn: &Connection,
    cookie: &str,
    t: &Type,
    id: &str,
    label: &str,
    changed: Option<(&str, &str)>,
) {
    let edit = t.edit.replace("{id}", id);
    let latest = t.latest.replace("{id}", id);
    let saved = t.saved.replace("{id}", id);
    let label_field = format!("{}[0][value]", t.label_key);
    let ty = t.entity_type;
    // The value the new draft changes: the label, or (media: the image form
    // display has no `name` widget) another field.
    let v2 = format!("{label} v2");
    let (change_field, change_value) = changed.unwrap_or((label_field.as_str(), v2.as_str()));
    let label_v2 = if changed.is_some() {
        label
    } else {
        v2.as_str()
    };

    // The edit form: the widget and the enforced revision.
    let page = request(app, "GET", &edit, cookie, None).await;
    assert_eq!(page.status, 200, "{ty} edit: {} {}", page.reason, page.body);
    assert!(
        page.body.contains("name=\"moderation_state[0][state]\""),
        "{ty}: no moderation state widget"
    );

    // 2: publish (a default revision, published).
    let values = [("moderation_state[0][state]", "published"), ("op", "Save")];
    let r = submit(app, cookie, &edit, None, &values, &[]).await;
    assert_eq!(r.status, 303, "{ty} publish: {} {}", r.reason, r.body);
    assert_eq!(path(&r.location), saved, "{ty} publish redirect");
    let (data, revisions) = entity_rows(conn, t, id).await;
    assert_eq!(revisions.len(), 2, "{ty} publish revisions: {revisions:?}");
    assert_eq!(
        data[0], revisions[1][0],
        "{ty}: the new revision is default"
    );
    assert_eq!(data[1], "1", "{ty} published");
    let (cms, current) = states(conn, ty, id).await;
    assert_eq!(current, "published", "{ty}: {cms:?}");
    assert_eq!(cms.len(), 2, "{ty}: {cms:?}");

    // 3: a new draft of the published entity: a pending revision, the
    // latest version page.
    let values = [
        (change_field, change_value),
        ("moderation_state[0][state]", "draft"),
        ("op", "Save"),
    ];
    let r = submit(app, cookie, &edit, None, &values, &[]).await;
    assert_eq!(r.status, 303, "{ty} new draft: {} {}", r.reason, r.body);
    assert_eq!(path(&r.location), latest, "{ty}: bundleFormRedirect()");
    let (data, revisions) = entity_rows(conn, t, id).await;
    assert_eq!(revisions.len(), 3, "{ty} draft revisions: {revisions:?}");
    // The default revision stays the published one with the old label.
    assert_eq!(data[0], revisions[1][0], "{ty}: {data:?} {revisions:?}");
    assert_eq!(data[1], "1");
    assert_eq!(data[2], label);
    assert_eq!(
        revisions[2][1..],
        ["0".to_owned(), label_v2.to_owned(), "0".to_owned()],
        "{ty}: the pending revision"
    );
    let (cms, current) = states(conn, ty, id).await;
    assert_eq!(current, "published", "{ty}: the default revision's state");
    assert_eq!(cms.last().unwrap()[1], "draft", "{ty}: {cms:?}");

    // The edit form loads the latest revision (ContentModerationRouteSubscriber).
    let page = request(app, "GET", &edit, cookie, None).await;
    assert_eq!(page.status, 200);
    assert_eq!(
        input_value(&page.body, change_field).as_deref(),
        Some(change_value),
        "{ty}: the edit form shows the pending revision"
    );

    // 4: publish the pending revision with the moderation control of the
    // latest version page (EntityModerationForm): to the canonical page.
    let page = request(app, "GET", &latest, cookie, None).await;
    assert_eq!(
        page.status, 200,
        "{ty} latest: {} {}",
        page.reason, page.body
    );
    assert!(
        page.body.contains("name=\"new_state\""),
        "{ty}: no moderation control on the latest version page"
    );
    let values = [("new_state", "published"), ("op", "Apply")];
    let r = submit(app, cookie, &latest, Some(&page.body), &values, &[]).await;
    assert_eq!(
        r.status, 303,
        "{ty} publish latest: {} {}",
        r.reason, r.body
    );
    assert_eq!(path(&r.location), t.canonical.replace("{id}", id));
    let (data, revisions) = entity_rows(conn, t, id).await;
    assert_eq!(revisions.len(), 4, "{ty}: {revisions:?}");
    assert_eq!(data[0], revisions[3][0]);
    assert_eq!(data[2], label_v2);
    let (cms, current) = states(conn, ty, id).await;
    assert_eq!(current, "published");
    assert_eq!(cms.len(), 4, "{ty}: {cms:?}");
    // Each moderation state revision points at its entity revision.
    let ids: Vec<&str> = revisions.iter().map(|r| r[0].as_str()).collect();
    let cms_ids: Vec<&str> = cms.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(ids, cms_ids, "{ty}");

    // The delete form removes the moderation state entity
    // (EntityOperations::entityDelete()).
    let delete = format!("{edit}/delete").replace("/edit/delete", "/delete");
    let r = submit(app, cookie, &delete, None, &[("op", "Delete")], &[]).await;
    assert_eq!(r.status, 303, "{ty} delete: {} {}", r.reason, r.body);
    let left = rows(
        conn,
        &format!(
            "SELECT COUNT(*) FROM content_moderation_state_field_revision \
             WHERE content_entity_type_id = '{ty}' AND content_entity_id = {id}"
        ),
    )
    .await;
    assert_eq!(left[0][0], "0", "{ty}: moderation state rows left");
}

/// Adds the `editorial` workflow to the bundle through the workflow's
/// entity types form.
async fn moderate_bundle(app: &axum::Router, cookie: &str, entity_type: &str, bundle: &str) {
    let uri = format!("/admin/config/workflow/workflows/manage/editorial/type/{entity_type}");
    let field = format!("bundles[{bundle}]");
    let r = submit(
        app,
        cookie,
        &uri,
        None,
        &[(field.as_str(), bundle), ("op", "Save")],
        &[],
    )
    .await;
    assert_eq!(r.status, 303, "{entity_type}: {} {}", r.reason, r.body);
}

/// The server's workers have 16 MiB stacks (`WORKER_STACK_SIZE` in
/// `src/main.rs`); the default 2 MiB test thread overflows on these forms in
/// the `drupal-themes` build.
#[test]
fn term_block_and_media_forms_of_moderated_bundles() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(forms_of_moderated_bundles());
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn forms_of_moderated_bundles() {
    let dir = install("forms");
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();
    // Before the workflow: the forms have no widget.
    let page = request(
        &app,
        "GET",
        "/admin/structure/taxonomy/manage/tags/add",
        &cookie,
        None,
    )
    .await;
    assert_eq!(page.status, 200);
    assert!(!page.body.contains("moderation_state[0][state]"));
    moderate_bundle(&app, &cookie, "taxonomy_term", "tags").await;
    moderate_bundle(&app, &cookie, "block_content", "basic").await;
    moderate_bundle(&app, &cookie, "media", "image").await;

    // Taxonomy term: 1 add as Draft (an unpublished default revision).
    let r = submit(
        &app,
        &cookie,
        "/admin/structure/taxonomy/manage/tags/add",
        None,
        &[
            ("name[0][value]", "cm term"),
            ("moderation_state[0][state]", "draft"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(r.status, 303, "term add: {} {}", r.reason, r.body);
    let tid = rows(
        &conn,
        "SELECT tid FROM taxonomy_term_field_data WHERE name = 'cm term'",
    )
    .await[0][0]
        .clone();
    let (data, revisions) = entity_rows(&conn, &TERM, &tid).await;
    assert_eq!(data[1], "0", "a draft is unpublished");
    assert_eq!(revisions.len(), 1);
    assert_eq!(states(&conn, "taxonomy_term", &tid).await.1, "draft");
    Box::pin(moderate(&app, &conn, &cookie, &TERM, &tid, "cm term", None)).await;
    // TermForm::save() logs the saves of the form that return SAVED_NEW or
    // SAVED_UPDATED: not the pending revision (FALSE), not the moderation
    // control's save; then the delete form's row.
    let log = rows(
        &conn,
        "SELECT message, link FROM watchdog WHERE type = 'taxonomy' ORDER BY wid",
    )
    .await;
    let edit_link = format!("<a href=\"/taxonomy/term/{tid}/edit\" hreflang=\"en\">Edit</a>");
    assert_eq!(
        log,
        [
            ["Created new term %term.".to_owned(), edit_link.clone()],
            ["Updated term %term.".to_owned(), edit_link],
            [
                "The @entity-type %label has been deleted.".to_owned(),
                String::new()
            ],
        ]
    );

    // Content block: 1 add as Draft.
    let r = submit(
        &app,
        &cookie,
        "/block/add/basic",
        None,
        &[
            ("info[0][value]", "cm block"),
            ("moderation_state[0][state]", "draft"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(r.status, 303, "block add: {} {}", r.reason, r.body);
    assert_eq!(path(&r.location), "/admin/content/block");
    let id = rows(
        &conn,
        "SELECT id FROM block_content_field_data WHERE info = 'cm block'",
    )
    .await[0][0]
        .clone();
    let (data, _) = entity_rows(&conn, &BLOCK, &id).await;
    assert_eq!(data[1], "0");
    assert_eq!(states(&conn, "block_content", &id).await.1, "draft");
    Box::pin(moderate(
        &app, &conn, &cookie, &BLOCK, &id, "cm block", None,
    ))
    .await;

    // Media: upload the image (no-JS Upload button), then Save as Draft.
    let add = "/media/add/image";
    let page = request(&app, "GET", add, &cookie, None).await;
    assert_eq!(page.status, 200, "{} {}", page.reason, page.body);
    assert!(page.body.contains("moderation_state[0][state]"));
    let r = submit(
        &app,
        &cookie,
        add,
        Some(&page.body),
        &[("field_media_image_0_upload_button", "Upload")],
        &[Part::File("files[field_media_image_0]", "cm.png", PNG)],
    )
    .await;
    assert_eq!(r.status, 200, "upload: {} {}", r.reason, r.body);
    let fid = input_value(&r.body, "field_media_image[0][fids]").unwrap();
    let r = submit(
        &app,
        &cookie,
        add,
        Some(&r.body),
        &[
            ("field_media_image[0][fids]", &fid),
            ("field_media_image[0][alt]", "cm alt"),
            ("moderation_state[0][state]", "draft"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(r.status, 303, "media add: {} {}", r.reason, r.body);
    // The name comes from the file (no `name` widget).
    let mid = rows(
        &conn,
        "SELECT mid FROM media_field_data WHERE name = 'cm.png'",
    )
    .await[0][0]
        .clone();
    let (data, _) = entity_rows(&conn, &MEDIA, &mid).await;
    assert_eq!(data[1], "0");
    assert_eq!(states(&conn, "media", &mid).await.1, "draft");
    Box::pin(moderate(
        &app,
        &conn,
        &cookie,
        &MEDIA,
        &mid,
        "cm.png",
        Some(("field_media_image[0][alt]", "cm alt v2")),
    ))
    .await;

    let _ = std::fs::remove_dir_all(&dir);
}
