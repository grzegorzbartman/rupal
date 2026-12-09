//! Image forms.
//!
//! 1. `ImageStyleDeleteForm` on Rupal's demo site for an image style that a
//!    responsive image style maps: the
//!    form lists the displays that are updated and the responsive image style
//!    that is deleted, and the submit leaves the config that PHP leaves
//!    (Drupal 12.0.0-rc1 `demo_umami` scratch site, delete of
//!    `medium_3_2_600x400` with the replacement `medium`,
//!    `parity/journeys/image/style_delete_journey.py`): `3_2_image` deleted,
//!    the `field_media_image` component of `media.image.default` and
//!    `media.image.responsive_3x2` disabled, their `responsive_image`
//!    dependencies gone, PHP's warnings in the `system` log.
//!
//! 2. The `image_image` widget with `max_resolution`/`min_resolution`
//!    (`FileImageDimensions`) on a
//!    `standard` site: PHP's help text, the resize to the maximum with PHP's
//!    status message and the new size in `file_managed`, the error of an
//!    image under the minimum (the messages of
//!    `FileImageDimensionsConstraintValidator` and `file_upload_help`); a
//!    one-sided resolution (`60x`, `x20`).
//!
//! 3. The `file_generic` widget's display checkbox and description on the `document` media type.
//!
//! 4. The default image of an image field:
//!    the preview of the empty widget and the image of a node without one.
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::Value;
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

/// Installs `profile` into a new SQLite site.
fn install(profile: &str) -> PathBuf {
    install_as(profile, "site")
}

/// Installs `profile` into a new SQLite site of its own (`tag`: tests that
/// run at the same time use different directories).
fn install_as(profile: &str, tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rupal-image-forms-{profile}-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-image-style-delete-test-salt-0123456789\"\n\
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
        .args(["site:install", profile, "--account-pass", "admin"])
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

/// The hidden fields of the form.
fn hidden(html: &str) -> Vec<(String, String)> {
    let re =
        regex::Regex::new(r#"name="(form_build_id|form_token|form_id)" value="([^"]*)""#).unwrap();
    re.captures_iter(html)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect()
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

fn bytes(v: &rupal_database::Value) -> Vec<u8> {
    match v {
        rupal_database::Value::Bytes(b) => b.clone(),
        rupal_database::Value::Str(s) => s.clone().into_bytes(),
        other => panic!("not bytes: {other:?}"),
    }
}

async fn config(conn: &Connection, name: &str) -> Option<Value> {
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :n",
            &rupal_database::args![":n" => name.to_owned()],
        )
        .await
        .unwrap();
    let row = rows.first()?;
    let data = bytes(row.get("data").unwrap());
    Some(rupal_php_compat::unserialize(&data).unwrap())
}

/// `print_r`-like keys of a PHP array.
fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn values(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(_, v)| v.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

async fn warnings(conn: &Connection, after: i64) -> Vec<String> {
    let rows = conn
        .fetch_all(
            "SELECT [type], [variables] FROM {watchdog} WHERE [wid] > :w ORDER BY [wid]",
            &rupal_database::args![":w" => after],
        )
        .await
        .unwrap();
    rows.iter()
        .filter(|r| r.get("type").and_then(|v| v.as_str()) == Some("system"))
        .map(|r| {
            let vars = bytes(r.get("variables").unwrap());
            let v = rupal_php_compat::unserialize(&vars).unwrap();
            format!(
                "{} {}",
                v.get("@id").and_then(Value::as_str).unwrap(),
                v.get("@name").and_then(Value::as_str).unwrap()
            )
        })
        .collect()
}

async fn max_wid(conn: &Connection) -> i64 {
    let rows = conn
        .fetch_all(
            "SELECT MAX([wid]) AS m FROM {watchdog}",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    rows.first()
        .and_then(|r| r.get("m"))
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or(0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_style_that_a_responsive_style_maps_matches_php() {
    let dir = install("demo_umami");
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
    let url = "/admin/config/media/image-styles/manage/medium_3_2_600x400/delete";
    let wid = max_wid(&conn).await;
    let page = send(&live, "GET", url, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let shown = text(&page.body);
    for expected in [
        "Optionally select a style before deleting Medium 3:2 (600x400)",
        "Configuration updates",
        "The listed configuration will be updated.",
        "Entity view display",
        "Configuration deletions",
        "The listed configuration will be deleted.",
        "Responsive image style",
        "3:2 Image",
    ] {
        assert!(shown.contains(expected), "{expected}: {shown}");
    }
    // PHP's dry run at every build: the most dependent display first.
    let build = warnings(&conn, wid).await;
    assert_eq!(
        build,
        [
            "media.image.responsive_3x2 field_media_image",
            "media.image.default field_media_image"
        ]
    );
    let wid = max_wid(&conn).await;
    let mut form = hidden(&page.body);
    form.push(("replacement".into(), "medium".into()));
    form.push(("op".into(), "Delete".into()));
    let r = send(&live, "POST", url, &admin, Some(&form)).await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    assert!(
        r.location
            .as_deref()
            .unwrap()
            .ends_with("/admin/config/media/image-styles")
    );
    // The POST's build (dry run), then the removal: PHP's four rows.
    assert_eq!(
        warnings(&conn, wid).await,
        [
            "media.image.responsive_3x2 field_media_image",
            "media.image.default field_media_image",
            "media.image.responsive_3x2 field_media_image",
            "media.image.default field_media_image"
        ]
    );
    let list = send(
        &live,
        "GET",
        "/admin/config/media/image-styles",
        &admin,
        None,
    )
    .await;
    assert!(
        text(&list.body).contains("The image style Medium 3:2 (600x400) has been deleted."),
        "{}",
        text(&list.body)
    );
    assert!(
        config(&conn, "image.style.medium_3_2_600x400")
            .await
            .is_none()
    );
    assert!(
        config(&conn, "responsive_image.styles.3_2_image")
            .await
            .is_none()
    );
    // PHP's rows of both displays: no content, the component hidden, no
    // module dependency, the responsive style dependency gone.
    for (name, deps) in [
        (
            "core.entity_view_display.media.image.default",
            vec![
                "field.field.media.image.field_media_image",
                "media.type.image",
            ],
        ),
        (
            "core.entity_view_display.media.image.responsive_3x2",
            vec![
                "core.entity_view_mode.media.responsive_3x2",
                "field.field.media.image.field_media_image",
                "media.type.image",
            ],
        ),
    ] {
        let data = config(&conn, name).await.unwrap();
        assert!(keys(data.get("content")).is_empty(), "{name}");
        assert_eq!(
            keys(data.get("hidden")),
            [
                "created",
                "field_media_image",
                "langcode",
                "name",
                "thumbnail",
                "uid"
            ],
            "{name}"
        );
        let d = data.get("dependencies").unwrap();
        assert_eq!(keys(Some(d)), ["config"], "{name}");
        assert_eq!(values(d.get("config")), deps, "{name}");
    }
    // The other responsive image styles stay.
    assert!(
        config(&conn, "responsive_image.styles.hero")
            .await
            .is_some()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `thumbnail` is used by the `media` view: PHP's `View::onDependencyRemoval()` removes the `thumbnail__target_id`
/// field, disables the view and drops the `image` dependencies; the form
/// lists the view under "View". `media_library` cannot be deleted
/// (media_library's `hook_image_style_access()`: 403, no Delete operation).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_style_that_a_view_uses_fixes_the_view_like_php() {
    let dir = install_as("demo_umami", "views");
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
    // media_library: 403 and no Delete operation in the list.
    let ml = "/admin/config/media/image-styles/manage/media_library/delete";
    assert_eq!(send(&live, "GET", ml, &admin, None).await.status, 403);
    let list = send(
        &live,
        "GET",
        "/admin/config/media/image-styles",
        &admin,
        None,
    )
    .await;
    assert!(
        list.body
            .contains("/admin/config/media/image-styles/manage/thumbnail/delete")
    );
    assert!(!list.body.contains(ml));
    let url = "/admin/config/media/image-styles/manage/thumbnail/delete";
    let page = send(&live, "GET", url, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let shown = text(&page.body);
    assert!(shown.contains("View Media"), "{shown}");
    let mut form = hidden(&page.body);
    form.push(("replacement".into(), "medium".into()));
    form.push(("op".into(), "Delete".into()));
    let r = send(&live, "POST", url, &admin, Some(&form)).await;
    assert_eq!(r.status, 303, "{}", text(&r.body));
    assert!(config(&conn, "image.style.thumbnail").await.is_none());
    let view = config(&conn, "views.view.media").await.unwrap();
    assert_eq!(view.get("status"), Some(&Value::Bool(false)));
    let deps = view.get("dependencies").unwrap();
    assert_eq!(keys(Some(deps)), ["module"]);
    assert_eq!(values(deps.get("module")), ["media", "user"]);
    let fields = view
        .get("display")
        .and_then(|d| d.get("default"))
        .and_then(|d| d.get("display_options"))
        .and_then(|d| d.get("fields"));
    assert!(!keys(fields).contains(&"thumbnail__target_id".to_owned()));
    assert!(keys(fields).contains(&"name".to_owned()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An RGB PNG of `w`x`h` (stored deflate blocks).
fn png(w: u32, h: u32) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for b in data {
            c ^= u32::from(*b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(0u8);
        for x in 0..w {
            raw.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 128]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = u16::try_from(b.len()).unwrap();
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for x in &raw {
        a = (a + u32::from(*x)) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A multipart POST with one file.
async fn send_file(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    fields: &[(String, String)],
    file: (&str, &str, &[u8]),
) -> Response {
    let boundary = "rupal-image-forms-boundary-7f3";
    let mut b: Vec<u8> = Vec::new();
    for (name, value) in fields {
        b.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    b.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: image/png\r\n\r\n",
            file.0, file.1
        )
        .as_bytes(),
    );
    b.extend_from_slice(file.2);
    b.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let req = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::COOKIE, cookie)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(b))
        .unwrap();
    let r = Box::pin(Arc::clone(live).router().oneshot(req))
        .await
        .unwrap();
    let status = r.status().as_u16();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        location: None,
        cookie: None,
        not_implemented: None,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

async fn set_resolution(conn: &Connection, max: &str, min: &str) {
    let name = "field.field.node.article.field_image";
    let mut data = config(conn, name).await.unwrap();
    let Value::Array(ref mut a) = data else {
        panic!("{name}")
    };
    let mut settings = a.get("settings").and_then(Value::as_array).unwrap().clone();
    settings.insert("max_resolution", Value::str(max));
    settings.insert("min_resolution", Value::str(min));
    a.insert("settings", Value::Array(settings));
    conn.query(
        "UPDATE {config} SET [data] = :d WHERE [collection] = '' AND [name] = :n",
        &rupal_database::args![
            ":d" => rupal_database::Value::Bytes(rupal_php_compat::serialize(&data)),
            ":n" => name.to_owned()
        ],
    )
    .await
    .unwrap();
    for bin in [
        "cache_config",
        "cache_discovery",
        "cache_entity",
        "cache_render",
        "cache_data",
    ] {
        let _ = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &rupal_database::args![])
            .await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn image_widget_resolution_resizes_and_refuses_like_php() {
    let dir = install("standard");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    set_resolution(&conn, "50x50", "20x20").await;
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
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    // file_upload_help with min and max.
    assert!(
        page.body.contains(
            "Images must be larger than <strong>20x20</strong> pixels. Images larger than <strong>50x50</strong> pixels will be resized."
        ),
        "{}",
        text(&page.body)
    );
    // Upload without JavaScript: 100x80 is scaled to 50x40.
    let mut fields = hidden(&page.body);
    fields.push(("title[0][value]".into(), "Resolution".into()));
    fields.push(("field_image_0_upload_button".into(), "Upload".into()));
    let big = png(100, 80);
    let r = send_file(
        &live,
        "/node/add/article",
        &admin,
        &fields,
        ("files[field_image_0]", "big.png", &big),
    )
    .await;
    assert_eq!(r.status, 200);
    assert!(
        r.body.contains(
            "The image was resized to fit within the maximum allowed dimensions of <em class=\"placeholder\">50x50</em> pixels. The new dimensions of the resized image are <em class=\"placeholder\">50</em>x<em class=\"placeholder\">40</em> pixels."
        ),
        "{}",
        text(&r.body)
    );
    let rows = conn
        .fetch_all(
            "SELECT [uri], [filesize] FROM {file_managed} WHERE [filename] = 'big.png'",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let row = rows.first().expect("file_managed row");
    let uri = row.get("uri").and_then(|v| v.as_str()).unwrap().to_owned();
    let path = dir.join("files").join(uri.trim_start_matches("public://"));
    let bytes = std::fs::read(&path).unwrap();
    let info = rupal_module_file::toolkit::image_info(&bytes).unwrap();
    assert_eq!((info.width, info.height), (50, 40));
    assert_eq!(
        row.get("filesize").and_then(rupal_database::Value::as_i64),
        Some(i64::try_from(bytes.len()).unwrap())
    );
    // Under the minimum: refused with the validator's message.
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    let mut fields = hidden(&page.body);
    fields.push(("title[0][value]".into(), "Small".into()));
    fields.push(("field_image_0_upload_button".into(), "Upload".into()));
    let small = png(10, 30);
    let r = send_file(
        &live,
        "/node/add/article",
        &admin,
        &fields,
        ("files[field_image_0]", "small.png", &small),
    )
    .await;
    assert!(
        r.body.contains(
            "The image is too small. The minimum dimensions are <em class=\"placeholder\">20x20</em> pixels and the image size is <em class=\"placeholder\">10</em>x<em class=\"placeholder\">30</em> pixels."
        ),
        "{}",
        text(&r.body)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Sets `settings.<key>` of a config object (a field or a field storage)
/// and empties the caches.
async fn set_config_setting(conn: &Connection, name: &str, key: &str, value: Value) {
    let mut data = config(conn, name).await.unwrap();
    let Value::Array(ref mut a) = data else {
        panic!("{name}")
    };
    let mut settings = a.get("settings").and_then(Value::as_array).unwrap().clone();
    settings.insert(key, value);
    a.insert("settings", Value::Array(settings));
    conn.query(
        "UPDATE {config} SET [data] = :d WHERE [collection] = '' AND [name] = :n",
        &rupal_database::args![
            ":d" => rupal_database::Value::Bytes(rupal_php_compat::serialize(&data)),
            ":n" => name.to_owned()
        ],
    )
    .await
    .unwrap();
    for bin in [
        "cache_config",
        "cache_discovery",
        "cache_entity",
        "cache_render",
        "cache_data",
    ] {
        let _ = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &rupal_database::args![])
            .await;
    }
}

/// The values a browser posts for the form `form_id` (no buttons, no
/// unchecked boxes).
fn form_fields(html: &str, form_id: &str) -> Vec<(String, String)> {
    let start = html.find(&format!("value=\"{form_id}\"")).expect(form_id);
    let from = html[..start].rfind("<form").unwrap();
    let to = start + html[start..].find("</form>").unwrap();
    let form = &html[from..to];
    let input = regex::Regex::new(r"<input\b[^>]*>").unwrap();
    let attr = regex::Regex::new(r#"([\w:-]+)="([^"]*)""#).unwrap();
    let mut out = Vec::new();
    for m in input.find_iter(form) {
        let tag = m.as_str();
        let get = |k: &str| {
            attr.captures_iter(tag)
                .find(|c| &c[1] == k)
                .map(|c| c[2].replace("&amp;", "&").replace("&quot;", "\""))
        };
        let Some(name) = get("name") else {
            continue;
        };
        let kind = get("type").unwrap_or_else(|| "text".into());
        if matches!(kind.as_str(), "submit" | "button" | "file" | "image")
            || (matches!(kind.as_str(), "checkbox" | "radio") && !tag.contains("checked"))
        {
            continue;
        }
        out.push((name, get("value").unwrap_or_default()));
    }
    out
}

/// The `<input>` tags of a field input name.
fn inputs<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let input = regex::Regex::new(r"<input\b[^>]*>").unwrap();
    input
        .find_iter(html)
        .map(|m| m.as_str())
        .filter(|t| t.contains(&format!("name=\"{name}\"")))
        .collect()
}

async fn document_item(conn: &Connection) -> (i64, Vec<(i64, String)>) {
    let rows = conn
        .fetch_all(
            "SELECT MAX([mid]) AS m FROM {media}",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let mid = rows
        .first()
        .and_then(|r| r.get("m"))
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or(0);
    let rows = conn
        .fetch_all(
            "SELECT [field_media_document_display] AS d, [field_media_document_description] AS t \
             FROM {media__field_media_document} WHERE [entity_id] = :m",
            &rupal_database::args![":m" => mid],
        )
        .await
        .unwrap();
    let items = rows
        .iter()
        .map(|r| {
            (
                r.get("d").and_then(rupal_database::Value::as_i64).unwrap(),
                r.get("t")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect();
    (mid, items)
}

/// `FileWidget::process()`'s display checkbox and description textfield
/// on the `document` media type of
/// `standard` + `media` with `description_field` and `display_field` on and
/// `display_default` off: the facts of
/// `parity/journeys/file/description_journey.py` on a PHP `standard` scratch
/// site (2026-12-07): no display input before a file; after the Upload an
/// unchecked checkbox and an empty description (maxlength 128); Save stores
/// display 0 with the description; the edit form shows them; Save with the
/// box checked stores 1; a Save with the file in the same POST stores
/// display 0 and an empty description.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_generic_display_and_description_like_php() {
    let dir = install_as("standard", "describe");
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml", "pm:install", "media", "-y"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    set_config_setting(
        &conn,
        "field.field.media.document.field_media_document",
        "description_field",
        Value::Bool(true),
    )
    .await;
    set_config_setting(
        &conn,
        "field.storage.media.field_media_document",
        "display_field",
        Value::Bool(true),
    )
    .await;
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
    let display = "field_media_document[0][display]";
    let description = "field_media_document[0][description]";
    let add = "/media/add/document";
    let page = send(&live, "GET", add, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(inputs(&page.body, display).is_empty());
    assert!(inputs(&page.body, description).is_empty());
    // Upload without JavaScript.
    let mut fields = form_fields(&page.body, "media_document_add_form");
    fields.push((
        "field_media_document_0_upload_button".into(),
        "Upload".into(),
    ));
    let r = send_file(
        &live,
        add,
        &admin,
        &fields,
        (
            "files[field_media_document_0]",
            "doc-a.txt",
            b"Document A\n",
        ),
    )
    .await;
    assert_eq!(r.status, 200);
    let boxes = inputs(&r.body, display);
    assert_eq!(boxes.len(), 1, "{}", text(&r.body));
    assert!(boxes[0].contains("type=\"checkbox\"") && !boxes[0].contains("checked"));
    let texts = inputs(&r.body, description);
    assert_eq!(texts.len(), 1);
    assert!(texts[0].contains("maxlength=\"128\""), "{}", texts[0]);
    // Save with a description, the box unchecked.
    let mut fields: Vec<_> = form_fields(&r.body, "media_document_add_form")
        .into_iter()
        .filter(|(k, _)| k != display && k != description)
        .collect();
    fields.push((description.into(), "The first description".into()));
    fields.push(("op".into(), "Save".into()));
    let r = send(&live, "POST", add, &admin, Some(&fields)).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    let (mid, items) = document_item(&conn).await;
    assert_eq!(items, [(0, "The first description".to_owned())]);
    // The edit form.
    let edit = format!("/media/{mid}/edit");
    let page = send(&live, "GET", &edit, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let boxes = inputs(&page.body, display);
    assert!(boxes.len() == 1 && !boxes[0].contains("checked"));
    let texts = inputs(&page.body, description);
    assert!(texts[0].contains("value=\"The first description\""));
    // Save with the box checked and a new description.
    let mut fields: Vec<_> = form_fields(&page.body, "media_document_edit_form")
        .into_iter()
        .filter(|(k, _)| k != display && k != description)
        .collect();
    fields.push((display.into(), "1".into()));
    fields.push((description.into(), "The second one".into()));
    fields.push(("op".into(), "Save".into()));
    let r = send(&live, "POST", &edit, &admin, Some(&fields)).await;
    assert_eq!(r.status, 303, "{:?}", r.not_implemented);
    assert_eq!(
        document_item(&conn).await.1,
        [(1, "The second one".to_owned())]
    );
    // The file and Save in one POST: the default (display_default off).
    let page = send(&live, "GET", add, &admin, None).await;
    let mut fields = form_fields(&page.body, "media_document_add_form");
    fields.push(("op".into(), "Save".into()));
    let r = send_file(
        &live,
        add,
        &admin,
        &fields,
        (
            "files[field_media_document_0]",
            "doc-b.txt",
            b"Document B\n",
        ),
    )
    .await;
    assert_ne!(r.status, 501);
    let (mid2, items) = document_item(&conn).await;
    assert!(mid2 > mid);
    assert_eq!(items, [(0, String::new())]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A one-sided resolution (`60x` maximum, `x20` minimum): the facts of `parity/journeys/file/resolution_journey.py`
/// on a PHP `standard` scratch site (2026-12-07). PHP compares the empty
/// side as a string, so even the 10x30 image is "resized" (no upscale,
/// saved again) with the width message; the minimum checks the height only.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn image_widget_one_sided_resolution_like_php() {
    let dir = install_as("standard", "one-side");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    set_resolution(&conn, "60x", "x20").await;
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
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(
        page.body.contains(
            "Images must be larger than <strong>x20</strong> pixels. Images larger than <strong>60x</strong> pixels will be resized."
        ),
        "{}",
        text(&page.body)
    );
    for (name, (w, h), (nw, nh)) in [("big", (100, 80), (60, 48)), ("small", (10, 30), (10, 30))] {
        let page = send(&live, "GET", "/node/add/article", &admin, None).await;
        let mut fields = hidden(&page.body);
        fields.push(("title[0][value]".into(), name.into()));
        fields.push(("field_image_0_upload_button".into(), "Upload".into()));
        let r = send_file(
            &live,
            "/node/add/article",
            &admin,
            &fields,
            ("files[field_image_0]", &format!("{name}.png"), &png(w, h)),
        )
        .await;
        assert_eq!(r.status, 200);
        let message = format!(
            "The image was resized to fit within the maximum allowed width of <em class=\"placeholder\">60</em> pixels. The new dimensions of the resized image are <em class=\"placeholder\">{nw}</em>x<em class=\"placeholder\">{nh}</em> pixels."
        );
        assert!(r.body.contains(&message), "{name}: {}", text(&r.body));
        assert!(!r.body.contains("too small"), "{name}");
        let rows = conn
            .fetch_all(
                "SELECT [uri] FROM {file_managed} WHERE [filename] = :f",
                &rupal_database::args![":f" => format!("{name}.png")],
            )
            .await
            .unwrap();
        let uri = rows[0]
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap()
            .to_owned();
        let bytes =
            std::fs::read(dir.join("files").join(uri.trim_start_matches("public://"))).unwrap();
        let info = rupal_module_file::toolkit::image_info(&bytes).unwrap();
        assert_eq!((info.width, info.height), (nw, nh), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The default image of an image field:
/// `ImageWidget::process()` shows it as the preview of the empty widget
/// (the preview style with the setting's `width` and `height`), and
/// `ImageFormatterBase::getEntitiesToView()` renders it for a node without
/// an image, with the setting's alt text and size (the `image` formatter
/// without a style). The field's setting wins over the storage's. The facts
/// of `parity/journeys/file/default_image_journey.py` on the PHP `standard`
/// scratch site `fdi-php` (`default-image-setup.php`, 2026-12-07): preview
/// `styles/thumbnail/public/default_images/fallback.png.avif` 40x30; Save
/// 303 without a `node__field_image` row; the node page's image
/// `default_images/fallback.png`, alt "Field default", 40x30, no title, no
/// `storage.png`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn image_field_default_image_like_php() {
    let dir = install_as("standard", "default-image");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    std::fs::create_dir_all(dir.join("files/default_images")).unwrap();
    std::fs::write(dir.join("files/default_images/fallback.png"), png(40, 30)).unwrap();
    for (fid, uuid, name) in [
        (90, "3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a01", "fallback.png"),
        (91, "3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a02", "storage.png"),
    ] {
        conn.query(
            "INSERT INTO {file_managed} ([fid], [uuid], [langcode], [uid], [filename], [uri], [filemime], [filesize], [status], [created], [changed]) \
             VALUES (:fid, :uuid, 'en', 1, :name, :uri, 'image/png', 100, 1, 1, 1)",
            &rupal_database::args![
                ":fid" => fid,
                ":uuid" => uuid.to_owned(),
                ":name" => name.to_owned(),
                ":uri" => format!("public://default_images/{name}")
            ],
        )
        .await
        .unwrap();
    }
    let default = |uuid: &str, alt: &str| {
        let mut d = rupal_php_compat::PhpArray::new();
        d.insert("uuid", Value::str(uuid));
        d.insert("alt", Value::str(alt));
        d.insert("title", Value::str(""));
        d.insert("width", Value::Int(40));
        d.insert("height", Value::Int(30));
        Value::Array(d)
    };
    set_config_setting(
        &conn,
        "field.storage.node.field_image",
        "default_image",
        default("3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a02", "Storage default"),
    )
    .await;
    set_config_setting(
        &conn,
        "field.field.node.article.field_image",
        "default_image",
        default("3f1c3d1e-0d8a-4b8e-9d0b-5c3e2a1f0a01", "Field default"),
    )
    .await;
    // The `image` formatter without a style (default-image-setup.php).
    let name = "core.entity_view_display.node.article.default";
    let mut data = config(&conn, name).await.unwrap();
    let Value::Array(ref mut a) = data else {
        panic!("{name}")
    };
    let mut content = a.get("content").and_then(Value::as_array).unwrap().clone();
    let mut component = content
        .get("field_image")
        .and_then(Value::as_array)
        .unwrap()
        .clone();
    component.insert("type", Value::str("image"));
    let mut fs = rupal_php_compat::PhpArray::new();
    fs.insert("image_style", Value::str(""));
    fs.insert("image_link", Value::str(""));
    let mut loading = rupal_php_compat::PhpArray::new();
    loading.insert("attribute", Value::str("lazy"));
    fs.insert("image_loading", Value::Array(loading));
    component.insert("settings", Value::Array(fs));
    content.insert("field_image", Value::Array(component));
    a.insert("content", Value::Array(content));
    conn.query(
        "UPDATE {config} SET [data] = :d WHERE [collection] = '' AND [name] = :n",
        &rupal_database::args![
            ":d" => rupal_database::Value::Bytes(rupal_php_compat::serialize(&data)),
            ":n" => name.to_owned()
        ],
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
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    // The preview of the empty widget: the thumbnail style (no upscale).
    let preview = regex::Regex::new(
        r#"<div class="r-image-widget__preview"><img src="([^"]*)" width="40" height="30""#,
    )
    .unwrap();
    let src = &preview.captures(&page.body).expect("default preview")[1];
    assert!(
        src.contains("/styles/thumbnail/public/default_images/fallback.png.avif?itok="),
        "{src}"
    );
    // A node without an image shows the field's default image.
    let mut fields = form_fields(&page.body, "node_article_form");
    fields.retain(|(k, _)| k != "title[0][value]");
    fields.push(("title[0][value]".into(), "No picture".into()));
    fields.push(("field_category".into(), "news".into()));
    fields.push(("op".into(), "Save".into()));
    let r = send(&live, "POST", "/node/add/article", &admin, Some(&fields)).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    let location = r.location.unwrap();
    let path = location.trim_start_matches("http://127.0.0.1");
    let rows = conn
        .fetch_all(
            "SELECT COUNT(*) AS c FROM {node__field_image}",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    assert_eq!(
        rows[0].get("c").and_then(rupal_database::Value::as_i64),
        Some(0)
    );
    let node = send(&live, "GET", path, &admin, None).await;
    assert_eq!(node.status, 200, "{:?}", node.not_implemented);
    let img = regex::Regex::new(r#"<img\b[^>]*default_images/[^>]*>"#).unwrap();
    let tag = img.find(&node.body).expect("default image").as_str();
    assert!(tag.contains("/default_images/fallback.png\""), "{tag}");
    assert!(tag.contains("alt=\"Field default\""), "{tag}");
    assert!(tag.contains("width=\"40\""), "{tag}");
    assert!(tag.contains("height=\"30\""), "{tag}");
    assert!(!tag.contains("title="), "{tag}");
    assert!(!node.body.contains("storage.png"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// An image field with `uri_scheme: private`: the no-JS Upload writes the file below the private path
/// (`private://<file_directory>/`), the preview is the private style URL
/// (`/system/files/styles/...`), Save stores the item, and the file is
/// served at `/system/files/...` (`file_file_download()`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn image_widget_private_scheme_like_php() {
    let dir = install_as("standard", "private");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    set_config_setting(
        &conn,
        "field.storage.node.field_image",
        "uri_scheme",
        Value::str("private"),
    )
    .await;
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
    let page = send(&live, "GET", "/node/add/article", &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let mut fields = hidden(&page.body);
    fields.push(("title[0][value]".into(), "Private".into()));
    fields.push(("field_image_0_upload_button".into(), "Upload".into()));
    let r = send_file(
        &live,
        "/node/add/article",
        &admin,
        &fields,
        ("files[field_image_0]", "secret.png", &png(30, 20)),
    )
    .await;
    assert_eq!(r.status, 200, "{}", text(&r.body));
    let rows = conn
        .fetch_all(
            "SELECT [uri] FROM {file_managed} WHERE [filename] = 'secret.png'",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let uri = rows[0]
        .get("uri")
        .and_then(|v| v.as_str())
        .unwrap()
        .to_owned();
    assert!(uri.starts_with("private://"), "{uri}");
    let target = uri.trim_start_matches("private://").to_owned();
    assert!(dir.join("private").join(&target).is_file(), "{target}");
    assert!(
        r.body.contains(&format!(
            "/system/files/styles/thumbnail/private/{target}.avif?itok="
        )),
        "{}",
        r.body
    );
    // Save with the required alt text.
    let mut fields = form_fields(&r.body, "node_article_form");
    fields.retain(|(k, _)| k != "field_image[0][alt]");
    fields.push(("field_image[0][alt]".into(), "A secret".into()));
    fields.push(("field_category".into(), "news".into()));
    fields.push(("op".into(), "Save".into()));
    let saved = send(&live, "POST", "/node/add/article", &admin, Some(&fields)).await;
    assert_eq!(
        saved.status,
        303,
        "{:?} {}",
        saved.not_implemented,
        text(&saved.body)
    );
    let rows = conn
        .fetch_all(
            "SELECT [field_image_alt] AS a FROM {node__field_image}",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("a").and_then(|v| v.as_str()), Some("A secret"));
    let download = send(
        &live,
        "GET",
        &format!("/system/files/{target}"),
        &admin,
        None,
    )
    .await;
    assert_eq!(download.status, 200, "{:?}", download.not_implemented);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Creates a `page` node through the form; returns its path.
async fn add_page(live: &Arc<rupal_http::LiveSite>, admin: &str, title: &str) -> String {
    let page = send(live, "GET", "/node/add/page", admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let mut fields = form_fields(&page.body, "node_page_form");
    fields.retain(|(k, _)| k != "title[0][value]");
    fields.push(("title[0][value]".into(), title.into()));
    fields.push(("op".into(), "Save".into()));
    let r = send(live, "POST", "/node/add/page", admin, Some(&fields)).await;
    assert_eq!(r.status, 303, "{:?} {}", r.not_implemented, text(&r.body));
    r.location
        .unwrap()
        .trim_start_matches("http://127.0.0.1")
        .to_owned()
}

/// `entity_reference_entity_view` of a node reference field: the referenced node through
/// `NodeViewBuilder::view()` in the formatter's view mode (`teaser`) on the
/// host node's page, without the media module; an unpublished target is
/// left out for the anonymous user (`NodeAccessControlHandler`), and a node
/// that references itself renders (`RECURSIVE_RENDER_LIMIT`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn entity_reference_entity_view_of_a_node_target() {
    let dir = install_as("standard", "node-target");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let mut storage_settings = rupal_php_compat::PhpArray::new();
    storage_settings.insert("target_type", Value::str("node"));
    let storage = rupal_field::crud::new_field_storage(
        "node",
        "field_related",
        "entity_reference",
        &storage_settings,
        1,
    )
    .unwrap();
    rupal_field::crud::create_field_storage(&conn, storage, "en")
        .await
        .unwrap();
    let field = rupal_field::crud::new_field(
        "node",
        "page",
        "field_related",
        "entity_reference",
        "Related",
        &rupal_field::crud::BundleDependency::Config("node.type.page".into()),
    )
    .unwrap();
    rupal_field::crud::create_field(&conn, field, "en")
        .await
        .unwrap();
    let name = "core.entity_view_display.node.page.default";
    let mut data = config(&conn, name).await.unwrap();
    let Value::Array(ref mut a) = data else {
        panic!("{name}")
    };
    let mut content = a.get("content").and_then(Value::as_array).unwrap().clone();
    let mut component = rupal_php_compat::PhpArray::new();
    component.insert("type", Value::str("entity_reference_entity_view"));
    component.insert("label", Value::str("above"));
    let mut fs = rupal_php_compat::PhpArray::new();
    fs.insert("view_mode", Value::str("teaser"));
    fs.insert("link", Value::Bool(false));
    component.insert("settings", Value::Array(fs));
    component.insert(
        "third_party_settings",
        Value::Array(rupal_php_compat::PhpArray::new()),
    );
    component.insert("weight", Value::Int(102));
    component.insert("region", Value::str("content"));
    content.insert("field_related", Value::Array(component));
    a.insert("content", Value::Array(content));
    conn.query(
        "UPDATE {config} SET [data] = :d WHERE [collection] = '' AND [name] = :n",
        &rupal_database::args![
            ":d" => rupal_database::Value::Bytes(rupal_php_compat::serialize(&data)),
            ":n" => name.to_owned()
        ],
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
    let target = add_page(&live, &admin, "Target page").await;
    let host = add_page(&live, &admin, "Host page").await;
    let nid = |p: &str| p.trim_start_matches("/node/").parse::<i64>().unwrap();
    let (target_nid, host_nid) = (nid(&target), nid(&host));
    let reference = |to: i64, from: i64| {
        let conn = Arc::clone(&conn);
        async move {
            for table in ["node__field_related", "node_revision__field_related"] {
                conn.query(
                    &format!(
                        "INSERT INTO {{{table}}} ([bundle], [deleted], [entity_id], [revision_id], [langcode], [delta], [field_related_target_id]) \
                         SELECT 'page', 0, [nid], [vid], 'en', 0, :to FROM {{node}} WHERE [nid] = :from"
                    ),
                    &rupal_database::args![":to" => to, ":from" => from],
                )
                .await
                .unwrap();
            }
        }
    };
    reference(target_nid, host_nid).await;
    for bin in [
        "cache_entity",
        "cache_render",
        "cache_page",
        "cache_dynamic_page_cache",
    ] {
        let _ = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &rupal_database::args![])
            .await;
    }
    // The facts of parity/journeys/media/node_target_check.py (PHP
    // `standard` scratch site `fdi-php`, node_target_setup.php, 2026-12-07):
    // the field's text has the label and the target's title, not the
    // host's; the target is rendered in the teaser view mode and its title
    // links to it.
    let page = send(&live, "GET", &host, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let start =
        regex::Regex::new(r#"<div[^>]*(?:field--name-field-related|r-field--field-related)[^>]*>"#)
            .unwrap()
            .find(&page.body)
            .expect("field_related wrapper")
            .start();
    let rest = &page.body[start..];
    let end = [rest.find("</main>"), rest.find("node__links")]
        .into_iter()
        .flatten()
        .filter(|i| *i > 0)
        .min()
        .unwrap_or(rest.len());
    let field = &rest[..end];
    let words = text(field);
    assert!(words.contains("Related"), "{words}");
    assert!(words.contains("Target page"), "{words}");
    assert!(!words.contains("Host page"), "{words}");
    assert!(field.contains("teaser"), "{field}");
    assert!(
        regex::Regex::new(&format!(r#"href="[^"]*/node/{target_nid}""#))
            .unwrap()
            .is_match(field),
        "{field}"
    );
    let page = send(&live, "GET", &host, "", None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(page.body.contains("Target page"), "{}", text(&page.body));
    // Unpublished: left out for the anonymous user, shown to the admin.
    conn.query(
        "UPDATE {node_field_data} SET [status] = 0 WHERE [nid] = :n",
        &rupal_database::args![":n" => target_nid],
    )
    .await
    .unwrap();
    for bin in [
        "cache_entity",
        "cache_render",
        "cache_page",
        "cache_dynamic_page_cache",
    ] {
        let _ = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &rupal_database::args![])
            .await;
    }
    let page = send(&live, "GET", &host, "", None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(!page.body.contains("Target page"), "{}", text(&page.body));
    let page = send(&live, "GET", &host, &admin, None).await;
    assert!(page.body.contains("Target page"), "{}", text(&page.body));
    // A node that references itself.
    reference(target_nid, target_nid).await;
    let page = send(&live, "GET", &target, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Sets top-level keys of a config object and clears the caches.
async fn set_config_keys(conn: &Connection, name: &str, keys: &[(&str, Value)]) {
    let mut data = config(conn, name).await.unwrap();
    let Value::Array(ref mut a) = data else {
        panic!("{name}")
    };
    for (k, v) in keys {
        a.insert(*k, v.clone());
    }
    conn.query(
        "UPDATE {config} SET [data] = :d WHERE [collection] = '' AND [name] = :n",
        &rupal_database::args![
            ":d" => rupal_database::Value::Bytes(rupal_php_compat::serialize(&data)),
            ":n" => name.to_owned()
        ],
    )
    .await
    .unwrap();
    for bin in [
        "cache_config",
        "cache_discovery",
        "cache_entity",
        "cache_render",
        "cache_data",
    ] {
        let _ = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &rupal_database::args![])
            .await;
    }
}

/// `FileWidget::formMultipleElements()`:
/// `article`'s `field_image` with cardinality 3 and an unlimited
/// `file_generic` field. One widget per item and an empty upload slot until
/// the cardinality is reached (unlimited keeps one), the `_weight` select of
/// each item, the per-item Remove that renumbers the deltas, and the Save in
/// the order of the weights: the `node__field_*` rows by delta and the
/// `file_usage` rows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_and_image_widgets_with_several_values_like_php() {
    let dir = install_as("standard", "multi");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    set_config_keys(
        &conn,
        "field.storage.node.field_image",
        &[("cardinality", Value::Int(3))],
    )
    .await;
    let storage = rupal_field::crud::new_field_storage(
        "node",
        "field_files",
        "file",
        &rupal_php_compat::PhpArray::new(),
        -1,
    )
    .unwrap();
    rupal_field::crud::create_field_storage(&conn, storage, "en")
        .await
        .unwrap();
    let field = rupal_field::crud::new_field(
        "node",
        "article",
        "field_files",
        "file",
        "Files",
        &rupal_field::crud::BundleDependency::Config("node.type.article".into()),
    )
    .unwrap();
    rupal_field::crud::create_field(&conn, field, "en")
        .await
        .unwrap();
    let name = "core.entity_form_display.node.article.default";
    let mut content = config(&conn, name)
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .get("content")
        .and_then(Value::as_array)
        .unwrap()
        .clone();
    let mut component = rupal_php_compat::PhpArray::new();
    component.insert("type", Value::str("file_generic"));
    component.insert("weight", Value::Int(5));
    component.insert("region", Value::str("content"));
    let mut ws = rupal_php_compat::PhpArray::new();
    ws.insert("progress_indicator", Value::str("throbber"));
    component.insert("settings", Value::Array(ws));
    component.insert(
        "third_party_settings",
        Value::Array(rupal_php_compat::PhpArray::new()),
    );
    content.insert("field_files", Value::Array(component));
    set_config_keys(&conn, name, &[("content", Value::Array(content))]).await;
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
    let add = "/node/add/article";
    let form_id = "node_article_form";
    let mut report = serde_json::Map::new();
    let page = send(&live, "GET", add, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    report.insert(
        "1_add_form".into(),
        multi_facts(&conn, form_html(&page.body, form_id), None).await,
    );
    // Upload one file at a time, without JavaScript, into the empty slot.
    let mut body = page.body;
    let uploads: [(&str, usize, &str, Vec<u8>); 5] = [
        ("field_image", 0, "a.png", png(20, 10)),
        ("field_image", 1, "b.png", png(21, 10)),
        ("field_image", 2, "c.png", png(22, 10)),
        ("field_files", 0, "x.txt", b"x\n".to_vec()),
        ("field_files", 1, "y.txt", b"y\n".to_vec()),
    ];
    for (i, (field, delta, file, bytes)) in uploads.iter().enumerate() {
        let mut fields: Vec<_> = form_fields(&body, form_id)
            .into_iter()
            .filter(|(k, _)| k != "title[0][value]")
            .collect();
        fields.push(("title[0][value]".into(), "Several".into()));
        fields.push((format!("{field}_{delta}_upload_button"), "Upload".into()));
        let r = send_file(
            &live,
            add,
            &admin,
            &fields,
            (&format!("files[{field}_{delta}]"), file, bytes),
        )
        .await;
        report.insert(
            format!("{}_upload_{file}", i + 2),
            multi_facts(&conn, form_html(&r.body, form_id), Some(r.status)).await,
        );
        body = r.body;
    }
    // 7. Remove a.png: b.png and c.png move to deltas 0 and 1.
    let mut fields = form_fields(&body, form_id);
    fields.push(("field_image_0_remove_button".into(), "Remove".into()));
    let r = send(&live, "POST", add, &admin, Some(&fields)).await;
    assert_eq!(r.status, 200, "{:?}", r.not_implemented);
    report.insert(
        "7_remove_image_0".into(),
        multi_facts(&conn, form_html(&r.body, form_id), Some(r.status)).await,
    );
    // 8. Save with the alt texts and the file order swapped by the weights.
    let mut fields: Vec<_> = form_fields(&r.body, form_id)
        .into_iter()
        .filter(|(k, _)| !k.ends_with("[_weight]") && !k.ends_with("][alt]"))
        .collect();
    for (k, v) in [
        ("field_image[0][alt]", "Bee"),
        ("field_image[1][alt]", "Sea"),
        ("field_image[0][_weight]", "0"),
        ("field_image[1][_weight]", "1"),
        ("field_image[2][_weight]", "2"),
        ("field_files[0][_weight]", "1"),
        ("field_files[1][_weight]", "0"),
        ("field_files[2][_weight]", "2"),
        // The article of Rupal's `standard` has a required list field.
        ("field_category", "news"),
        ("op", "Save"),
    ] {
        fields.push((k.into(), v.into()));
    }
    let before = max_nid(&conn).await;
    let r = send(&live, "POST", add, &admin, Some(&fields)).await;
    let nid = max_nid(&conn).await;
    let names = file_names(&conn).await;
    let mut rows = serde_json::Map::new();
    for field in ["field_image", "field_files"] {
        let extra = if field == "field_image" {
            ", [field_image_alt] AS alt"
        } else {
            ""
        };
        let list: Vec<serde_json::Value> = conn
            .fetch_all(
                &format!(
                    "SELECT [delta], [{field}_target_id] AS t{extra} FROM {{node__{field}}} WHERE [entity_id] = :n ORDER BY [delta]"
                ),
                &rupal_database::args![":n" => nid],
            )
            .await
            .unwrap()
            .iter()
            .map(|row| {
                let fid = row.get("t").and_then(rupal_database::Value::as_i64).unwrap();
                let mut v = vec![
                    serde_json::json!(row.get("delta").and_then(rupal_database::Value::as_i64)),
                    serde_json::json!(names.get(&fid).cloned().unwrap_or_default()),
                ];
                if let Some(alt) = row.get("alt").and_then(|a| a.as_str()) {
                    v.push(serde_json::json!(alt));
                }
                serde_json::Value::Array(v)
            })
            .collect();
        rows.insert(field.into(), serde_json::Value::Array(list));
    }
    let mut usage: Vec<Vec<String>> = conn
        .fetch_all(
            "SELECT [fid], [type], [count] FROM {file_usage} WHERE [id] = :n AND [type] = 'node'",
            &rupal_database::args![":n" => nid.to_string()],
        )
        .await
        .unwrap()
        .iter()
        .map(|row| {
            let fid = row
                .get("fid")
                .and_then(rupal_database::Value::as_i64)
                .unwrap();
            vec![
                names.get(&fid).cloned().unwrap_or_default(),
                row.get("type").and_then(|v| v.as_str()).unwrap().to_owned(),
                row.get("count")
                    .and_then(rupal_database::Value::as_i64)
                    .unwrap()
                    .to_string(),
            ]
        })
        .collect();
    usage.sort();
    report.insert(
        "8_save".into(),
        serde_json::json!({
            "status": r.status,
            "created": nid > before,
            "rows": rows,
            "file_usage": usage,
        }),
    );
    // 9. The edit form.
    let page = send(&live, "GET", &format!("/node/{nid}/edit"), &admin, None).await;
    assert_eq!(
        page.status,
        200,
        "{:?} {} {}",
        page.not_implemented,
        serde_json::to_string(&report).unwrap(),
        text(&r.body)
    );
    report.insert(
        "9_edit_form".into(),
        multi_facts(&conn, form_html(&page.body, "node_article_edit_form"), None).await,
    );
    // The facts of parity/journeys/file/multiple_journey.py on the PHP
    // scratch site `fmv-php` (2026-12-07).
    let golden: serde_json::Map<String, serde_json::Value> = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/file_multiple_widgets.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let differ: Vec<String> = golden
        .iter()
        .filter(|(k, v)| report.get(k.as_str()) != Some(v))
        .map(|(k, v)| format!("{k}:\n  PHP   {v}\n  Rupal {:?}", report.get(k.as_str())))
        .collect();
    assert!(
        differ.is_empty(),
        "{}/{} steps equal\n{}",
        golden.len() - differ.len(),
        golden.len(),
        differ.join("\n")
    );
    // The AJAX Remove of a multi-value widget (no PHP comparison): the
    // response replaces the whole widget, whose items are renumbered.
    let edit = format!("/node/{nid}/edit");
    let mut fields = form_fields(&page.body, "node_article_edit_form");
    for (k, v) in [
        ("_drupal_ajax", "1"),
        ("_triggering_element_name", "field_files_0_remove_button"),
        ("_triggering_element_value", "Remove"),
    ] {
        fields.push((k.into(), v.into()));
    }
    let r = send(
        &live,
        "POST",
        &format!("{edit}?ajax_form=1&_wrapper_format=drupal_ajax"),
        &admin,
        Some(&fields),
    )
    .await;
    assert_eq!(r.status, 200, "{:?} {}", r.not_implemented, r.body);
    let commands: Vec<serde_json::Value> = serde_json::from_str(&r.body).unwrap();
    let body: String = commands
        .iter()
        .filter_map(|c| c.get("data").and_then(serde_json::Value::as_str))
        .collect();
    let x = file_names(&conn)
        .await
        .into_iter()
        .find(|(_, n)| n == "x.txt")
        .unwrap()
        .0;
    assert!(body.contains("-ajax-wrapper\""), "{body}");
    assert!(
        body.contains(&format!("name=\"field_files[0][fids]\" value=\"{x}\"")),
        "{body}"
    );
    assert!(
        !body.contains("name=\"field_files[1][fids]\" value=\""),
        "{body}"
    );
    assert!(body.contains("name=\"files[field_files_1]\""), "{body}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The `<form>` of `form_id`.
fn form_html<'a>(html: &'a str, form_id: &str) -> &'a str {
    let Some(start) = html.find(&format!("value=\"{form_id}\"")) else {
        return "";
    };
    let from = html[..start].rfind("<form").unwrap();
    let to = start + html[start..].find("</form>").unwrap();
    &html[from..to]
}

async fn max_nid(conn: &Connection) -> i64 {
    conn.fetch_all(
        "SELECT MAX([nid]) AS n FROM {node}",
        &rupal_database::args![],
    )
    .await
    .unwrap()[0]
        .get("n")
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or(0)
}

async fn file_names(conn: &Connection) -> std::collections::HashMap<i64, String> {
    conn.fetch_all(
        "SELECT [fid], [filename] FROM {file_managed}",
        &rupal_database::args![],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("fid")
                .and_then(rupal_database::Value::as_i64)
                .unwrap(),
            r.get("filename")
                .and_then(|v| v.as_str())
                .unwrap()
                .to_owned(),
        )
    })
    .collect()
}

/// The facts of `multiple_journey.py`'s `widget()`: per field the upload
/// slots, the `fids` inputs by delta (file names), the `_weight` inputs by
/// delta (`select` or the input type) and the Remove buttons.
async fn multi_facts(conn: &Connection, form: &str, status: Option<u16>) -> serde_json::Value {
    let names = file_names(conn).await;
    let input = regex::Regex::new(r"<input\b[^>]*>").unwrap();
    let attr = regex::Regex::new(r#"([\w:-]+)="([^"]*)""#).unwrap();
    let get = |tag: &str, k: &str| {
        attr.captures_iter(tag)
            .find(|c| &c[1] == k)
            .map(|c| c[2].to_owned())
    };
    let mut out = serde_json::Map::new();
    for field in ["field_image", "field_files"] {
        let sorted = |re: &str| {
            let mut v: Vec<String> = regex::Regex::new(re)
                .unwrap()
                .captures_iter(form)
                .map(|c| c[1].to_owned())
                .collect();
            v.sort();
            v
        };
        let uploads = sorted(&format!(r#"name="files\[{field}_(\d+)\]"#));
        let removes = sorted(&format!(r#"name="{field}_(\d+)_remove_button""#));
        let fids_re = regex::Regex::new(&format!(r"^{field}\[(\d+)\]\[fids\]$")).unwrap();
        let mut fids = serde_json::Map::new();
        for m in input.find_iter(form) {
            let tag = m.as_str();
            let (Some(name), Some(value)) = (get(tag, "name"), get(tag, "value")) else {
                continue;
            };
            if let Some(c) = fids_re.captures(&name)
                && !value.is_empty()
            {
                let fid: i64 = value.parse().unwrap();
                fids.insert(c[1].to_owned(), serde_json::json!(names[&fid]));
            }
        }
        let mut weights = serde_json::Map::new();
        let weight_re = regex::Regex::new(&format!(
            r#"<(input|select)\b[^>]*name="{field}\[(\d+)\]\[_weight\]"[^>]*>"#
        ))
        .unwrap();
        for c in weight_re.captures_iter(form) {
            let kind = if &c[1] == "select" {
                "select".to_owned()
            } else {
                get(&c[0], "type").unwrap_or_default()
            };
            weights.insert(c[2].to_owned(), serde_json::json!(kind));
        }
        out.insert(
            field.into(),
            serde_json::json!({
                "upload_slots": uploads,
                "fids": fids,
                "weights": weights,
                "remove_buttons": removes,
            }),
        );
    }
    if let Some(s) = status {
        out.insert("status".into(), serde_json::json!(s));
    }
    serde_json::Value::Object(out)
}
