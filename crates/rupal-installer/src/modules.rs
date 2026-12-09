//! The install parts of the modules of the minimal profile: `hook_schema()`,
//! `hook_install()`, the installed schema version and the `post_update`
//! functions (from the typed update registrations of `rupal-update`; no PHP file is read).
//!
//! `hook_schema()` and `hook_install()` are here, not in the module crates,
//! until the hook system has an install phase ("Gaps"): most of these
//! modules (dblog, update, path_alias, text, field) have no crate yet.

use rupal_component::crypt::random_bytes_base64;
use rupal_config::ConfigFactory;
use rupal_database::{Connection, Value as DbValue};
use rupal_password::{PasswordInterface, PhpPassword};
use rupal_php_compat::{PhpArray, Value};

use crate::keyvalue::KeyValueWriter;
use crate::{InstallError, InstallOptions, schema};

/// `\Drupal::CORE_MINIMUM_SCHEMA_VERSION`.
const CORE_MINIMUM_SCHEMA_VERSION: i64 = 8000;

/// What `hook_install()` implementations use.
pub(crate) struct InstallContext<'a> {
    pub conn: &'a Connection,
    pub factory: &'a ConfigFactory<'a>,
    pub kv: &'a KeyValueWriter<'a>,
    pub opts: &'a InstallOptions,
}

/// `hook_schema()` of `module`: `(table, Schema API array)`.
pub(crate) fn hook_schema(module: &str) -> Result<Vec<(String, PhpArray)>, InstallError> {
    let tables = |data: Option<&Value>| -> Vec<(String, PhpArray)> {
        data.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|(k, v)| {
                        v.as_array()
                            .map(|t| (crate::config::key_text(k), t.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(match module {
        "node" | "user" | "file" | "layout_builder" | "comment" | "locale" | "workspaces" => {
            tables(schema::embedded_schema()?.get(module))
        }
        "dblog" => vec![(
            "watchdog".to_owned(),
            spec_to_php(&rupal_logger::watchdog_schema()),
        )],
        _ => Vec::new(),
    })
}

/// A [`rupal_database::schema::TableSpec`] back in array form, so that all
/// tables go through one path ([`schema::table_spec`]).
fn spec_to_php(spec: &rupal_database::schema::TableSpec) -> PhpArray {
    use rupal_database::schema::DefaultValue;
    let mut out = PhpArray::new();
    if let Some(d) = &spec.description {
        out.insert("description", Value::str(d));
    }
    let mut fields = PhpArray::new();
    for (name, f) in &spec.fields {
        let mut a = PhpArray::new();
        if let Some(t) = f.type_ {
            a.insert("type", Value::str(t.as_str()));
        }
        if let Some(s) = f.size {
            a.insert("size", Value::str(s.as_str()));
        }
        if let Some(v) = f.not_null {
            a.insert("not null", Value::Bool(v));
        }
        if let Some(d) = &f.default {
            a.insert(
                "default",
                match d {
                    DefaultValue::Str(s) => Value::str(s),
                    DefaultValue::Int(i) => Value::Int(*i),
                    DefaultValue::Float(x) => Value::Float(*x),
                    DefaultValue::Null => Value::Null,
                },
            );
        }
        if let Some(l) = f.length {
            a.insert("length", Value::Int(i64::from(l)));
        }
        if let Some(u) = f.unsigned {
            a.insert("unsigned", Value::Bool(u));
        }
        if let Some(b) = f.binary {
            a.insert("binary", Value::Bool(b));
        }
        if let Some(d) = &f.description {
            a.insert("description", Value::str(d));
        }
        fields.insert(name.as_str(), Value::Array(a));
    }
    out.insert("fields", Value::Array(fields));
    let cols = |c: &[rupal_database::schema::KeyColumn]| {
        let mut l = PhpArray::new();
        for k in c {
            match k.length {
                Some(n) => {
                    let mut p = PhpArray::new();
                    p.push(Value::str(&k.name));
                    p.push(Value::Int(i64::from(n)));
                    l.push(Value::Array(p));
                }
                None => {
                    l.push(Value::str(&k.name));
                }
            }
        }
        Value::Array(l)
    };
    out.insert("primary key", cols(&spec.primary_key));
    let mut uk = PhpArray::new();
    for (n, c) in &spec.unique_keys {
        uk.insert(n.as_str(), cols(c));
    }
    out.insert("unique keys", Value::Array(uk));
    let mut ix = PhpArray::new();
    for (n, c) in &spec.indexes {
        ix.insert(n.as_str(), cols(c));
    }
    out.insert("indexes", Value::Array(ix));
    out
}

/// The core extensions (in scope) whose `.install` or `.post_update.php`
/// has update facts: `hook_update_N()`, `hook_update_last_removed()`,
/// post updates or `hook_removed_post_updates()` (Drupal 12.0.0-rc1). An
/// install of one of them fails when no crate registers its facts (the crate
/// is not linked), instead of storing wrong schema versions.
pub const UPDATE_EXTENSIONS: &[&str] = &[
    "announcements_feed",
    "big_pipe",
    "block",
    "block_content",
    "ckeditor5",
    "comment",
    "content_moderation",
    "content_translation",
    "contextual",
    "datetime_range",
    "dblog",
    "editor",
    "field",
    "file",
    "filter",
    "help",
    "image",
    "jsonapi",
    "language",
    "layout_builder",
    "layout_discovery",
    "locale",
    "media",
    "media_library",
    "menu_link_content",
    "migrate",
    "navigation",
    "node",
    "path",
    "path_alias",
    "pgsql",
    "responsive_image",
    "rest",
    "serialization",
    "syslog",
    "system",
    "taxonomy",
    "text",
    "update",
    "user",
    "views",
    "workspaces",
    "default_admin",
];

/// The update facts of the extensions that an install needs, from the
/// typed registrations (`rupal_update::Registry`).
#[derive(Debug)]
pub(crate) struct UpdateFacts(rupal_update::Registry);

impl UpdateFacts {
    /// The registrations of all linked crates.
    pub(crate) fn collect() -> Result<Self, InstallError> {
        rupal_update::Registry::collect()
            .map(Self)
            .map_err(|e| InstallError::Data(format!("update registrations: {e}")))
    }

    /// A known extension without registrations: its crate is not linked.
    fn check(&self, extension: &str) -> Result<(), InstallError> {
        let r = &self.0;
        let registered = !r.available_updates(extension).is_empty()
            || r.last_removed(extension).is_some()
            || !r.removed_post_updates(extension).is_empty()
            || !r.post_update_functions(extension).is_empty();
        if UPDATE_EXTENSIONS.contains(&extension) && !registered {
            return Err(InstallError::Data(format!(
                "the update functions of {extension} are not registered: link its crate"
            )));
        }
        Ok(())
    }

    /// The schema version that `ModuleInstaller` stores in `system.schema`:
    /// the highest `<module>_update_N()`, else
    /// `<module>_update_last_removed()`, else `CORE_MINIMUM_SCHEMA_VERSION`.
    pub(crate) fn installed_schema_version(&self, module: &str) -> Result<i64, InstallError> {
        self.check(module)?;
        let r = &self.0;
        Ok(r.available_updates(module)
            .last()
            .copied()
            .or_else(|| r.last_removed(module))
            .unwrap_or(CORE_MINIMUM_SCHEMA_VERSION))
    }

    /// `UpdateRegistry::onModuleInstall()`: the existing post update
    /// functions (sorted) and the keys of `<module>_removed_post_updates()`
    /// (source order).
    pub(crate) fn post_update_functions(
        &self,
        extension: &str,
    ) -> Result<Vec<String>, InstallError> {
        self.check(extension)?;
        let mut out = self.0.post_update_functions(extension);
        out.extend(
            self.0
                .removed_post_updates(extension)
                .iter()
                .map(|(f, _)| (*f).to_owned()),
        );
        Ok(out)
    }
}

/// PHP `base_convert($n, 10, 36)`.
fn base36(mut n: i64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n <= 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        let d = usize::try_from(n % 36).unwrap_or(0);
        out.push(DIGITS[d]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8_lossy(&out).into_owned()
}

/// `hook_install()` of `module`.
pub(crate) async fn hook_install(
    module: &str,
    ctx: &InstallContext<'_>,
) -> Result<(), InstallError> {
    match module {
        "system" => system_install(ctx).await,
        "user" => user_install(ctx).await,
        "node" => node_install(ctx).await,
        "media" => media_install(ctx).await,
        // syslog_install(): the facility depends on the operating system
        // (`LOG_LOCAL0` where it is defined, else `LOG_USER`).
        "syslog" => {
            let mut settings = ctx.factory.get_editable("syslog.settings").await?;
            settings.set("facility", Value::Int(if cfg!(unix) { 128 } else { 8 }))?;
            settings.save().await?;
            Ok(())
        }
        // comment_install(): maintain the entity statistics.
        "comment" => {
            ctx.kv
                .set(
                    "state",
                    "comment.maintain_entity_statistics",
                    &Value::Bool(true),
                )
                .await
        }
        // standard_install(): fresh Standard installs show the welcome page.
        "standard" => {
            ctx.kv
                .set("state", "standard.show_welcome", &Value::Bool(true))
                .await
        }
        _ => Ok(()),
    }
}

/// `system_install()`.
async fn system_install(ctx: &InstallContext<'_>) -> Result<(), InstallError> {
    ctx.kv
        .set(
            "state",
            "system.cron_key",
            &Value::str(&random_bytes_base64(55)),
        )
        .await?;
    let mut site = ctx.factory.get_editable("system.site").await?;
    site.set("uuid", Value::str(&rupal_component::uuid::generate()))?;
    if site
        .get("name")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        site.set("name", Value::str("Drupal"))?;
    }
    site.save().await?;
    // AssetQueryString::reset()
    ctx.kv
        .set(
            "state",
            "asset.css_js_query_string",
            &Value::str(&base36(ctx.opts.request_time)),
        )
        .await?;
    Ok(())
}

async fn insert_user(
    conn: &Connection,
    uid: i64,
    langcode: &str,
    fields: &[(&str, DbValue)],
) -> Result<(), InstallError> {
    let mut q = conn.insert("users");
    q.set([
        ("uid", DbValue::Int(uid)),
        ("uuid", DbValue::from(rupal_component::uuid::generate())),
        ("langcode", DbValue::from(langcode)),
    ]);
    let inserted = conn.execute_insert(&q).await?;
    // UserStorage::doSaveFieldItems(): MySQL turns an explicit 0 in a serial
    // column into the next ID (no NO_AUTO_VALUE_ON_ZERO); set it back to 0.
    if let Some(id) = inserted.filter(|id| *id != uid) {
        let mut u = conn.update("users");
        u.fields([("uid", DbValue::Int(uid))])
            .condition("uid", id, "=");
        conn.execute_update(&u).await?;
    }
    let mut row: Vec<(&str, DbValue)> = vec![
        ("uid", DbValue::Int(uid)),
        ("langcode", DbValue::from(langcode)),
        ("preferred_langcode", DbValue::from(langcode)),
        ("preferred_admin_langcode", DbValue::Null),
    ];
    row.extend(fields.iter().cloned());
    row.push(("default_langcode", DbValue::Int(1)));
    let mut q = conn.insert("users_field_data");
    q.set(row);
    conn.execute_insert(&q).await?;
    Ok(())
}

/// `user_install()`: the anonymous user (uid 0) and user 1 with
/// placeholder name and mail ([`configure_user_1`] sets the real values).
async fn user_install(ctx: &InstallContext<'_>) -> Result<(), InstallError> {
    let t = DbValue::Int(ctx.opts.request_time);
    let common = |name: &str, mail: DbValue, status: i64| -> Vec<(&'static str, DbValue)> {
        vec![
            ("name", DbValue::from(name)),
            ("pass", DbValue::Null),
            ("mail", mail.clone()),
            ("timezone", DbValue::Null),
            ("status", DbValue::Int(status)),
            ("created", t.clone()),
            ("changed", t.clone()),
            ("access", DbValue::Int(0)),
            ("login", DbValue::Int(0)),
            ("init", mail),
        ]
    };
    insert_user(
        ctx.conn,
        0,
        &ctx.opts.langcode,
        &common("", DbValue::Null, 0),
    )
    .await?;
    let placeholder = "placeholder-for-uid-1";
    insert_user(
        ctx.conn,
        1,
        &ctx.opts.langcode,
        &common(placeholder, DbValue::from(placeholder), 1),
    )
    .await
}

/// `node_install()`: `access content` for the anonymous and authenticated
/// roles (`Role::grantPermissions()`, sorted on save; the permission's
/// provider `system` becomes a module dependency), and the default
/// `node_access` grant.
async fn node_install(ctx: &InstallContext<'_>) -> Result<(), InstallError> {
    grant_default_roles(ctx, "access content", "system").await?;
    node_access_default_grant(ctx).await
}

/// `media_install()`: the icons of `media/images/icons` into
/// `media.settings:icon_base_uri` ([`copy_media_icons`]), and `view media`
/// for the anonymous and authenticated roles.
async fn media_install(ctx: &InstallContext<'_>) -> Result<(), InstallError> {
    copy_media_icons(ctx).await;
    grant_default_roles(ctx, "view media", "media").await
}

/// Rupal's media type icons: the file names of
/// Drupal's `core/modules/media/images/icons`, drawn for Rupal
/// (`scripts/rupal-ui/media-icons.py`).
const MEDIA_ICONS: &[(&str, &[u8])] = &[
    (
        "audio.png",
        include_bytes!("../files/media-icons/audio.png"),
    ),
    (
        "generic.png",
        include_bytes!("../files/media-icons/generic.png"),
    ),
    (
        "no-thumbnail.png",
        include_bytes!("../files/media-icons/no-thumbnail.png"),
    ),
    (
        "video.png",
        include_bytes!("../files/media-icons/video.png"),
    ),
];

/// The icon copy of `media_install()`: the media type icons into
/// `media.settings:icon_base_uri` (`public://media-icons/generic`) when they
/// are not there yet; errors are ignored, as in PHP. Only with a known
/// `public://` folder.
async fn copy_media_icons(ctx: &InstallContext<'_>) {
    let Some(public) = &ctx.opts.public_files else {
        eprintln!(" [warning] media icons not copied: no file_public_path in the settings");
        return;
    };
    let uri = match ctx.factory.get_editable("media.settings").await {
        Ok(c) => c
            .get("icon_base_uri")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_default(),
        Err(_) => return,
    };
    let Some(rel) = uri.strip_prefix("public://") else {
        return;
    };
    let dest = public.join(rel);
    if std::fs::create_dir_all(&dest).is_err() {
        return;
    }
    for (name, bytes) in MEDIA_ICONS {
        if !dest.join(name).exists() {
            let _ = std::fs::write(dest.join(name), bytes);
        }
    }
}

/// `Role::loadOverrideFree($role)?->grantPermissions([$permission])->save()`
/// for the anonymous and authenticated roles: permissions sorted on save,
/// the permission's `provider` becomes a module dependency.
async fn grant_default_roles(
    ctx: &InstallContext<'_>,
    permission: &str,
    provider: &str,
) -> Result<(), InstallError> {
    for role in ["anonymous", "authenticated"] {
        let name = format!("user.role.{role}");
        let mut c = ctx.factory.get_editable(&name).await?;
        if c.is_new() {
            continue;
        }
        let mut perms: Vec<String> = c
            .get("permissions")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if !perms.iter().any(|p| p == permission) {
            perms.push(permission.into());
        }
        perms.sort();
        let mut list = PhpArray::new();
        for p in &perms {
            list.push(Value::str(p));
        }
        c.set("permissions", Value::Array(list))?;
        let mut deps = c
            .get("dependencies")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut modules: Vec<String> = deps
            .get("module")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        if !modules.iter().any(|m| m == provider) {
            modules.push(provider.into());
            modules.sort();
        }
        let mut ml = PhpArray::new();
        for m in &modules {
            ml.push(Value::str(m));
        }
        deps.insert("module", Value::Array(ml));
        c.set("dependencies", Value::Array(deps))?;
        c.save().await?;
    }
    Ok(())
}

/// The default `node_access` grant of `node_install()`.
async fn node_access_default_grant(ctx: &InstallContext<'_>) -> Result<(), InstallError> {
    let mut q = ctx.conn.insert("node_access");
    q.set([
        ("nid", DbValue::Int(0)),
        ("gid", DbValue::Int(0)),
        ("realm", DbValue::from("all")),
        ("grant_view", DbValue::Int(1)),
        ("grant_update", DbValue::Int(0)),
        ("grant_delete", DbValue::Int(0)),
    ]);
    ctx.conn.execute_insert(&q).await?;
    Ok(())
}

/// `SiteConfigureForm::submitForm()`: the real values of user 1.
pub(crate) async fn configure_user_1(
    conn: &Connection,
    opts: &InstallOptions,
) -> Result<(), InstallError> {
    let hash = PhpPassword::default()
        .hash(opts.account_pass.as_bytes())
        .map_err(|e| InstallError::Password(e.to_string()))?;
    let mut q = conn.update("users_field_data");
    q.fields([
        ("name", DbValue::from(opts.account_name.as_str())),
        ("pass", DbValue::from(hash)),
        ("mail", DbValue::from(opts.account_mail.as_str())),
        ("init", DbValue::from(opts.account_mail.as_str())),
        ("timezone", DbValue::from(opts.timezone.as_str())),
        ("status", DbValue::Int(1)),
    ])
    .condition("uid", 1, "=");
    conn.execute_update(&q).await?;
    // Ensure user 1 has an administrator role if one exists
    // (`getAdminRoles()`: the roles with `is_admin`, in load order).
    for (delta, role) in (0_i64..).zip(admin_roles(conn).await?) {
        let mut q = conn.insert("user__roles");
        q.set([
            ("bundle", DbValue::from("user")),
            ("deleted", DbValue::Int(0)),
            ("entity_id", DbValue::Int(1)),
            ("revision_id", DbValue::Int(1)),
            ("langcode", DbValue::from(opts.langcode.as_str())),
            ("delta", DbValue::Int(delta)),
            ("roles_target_id", DbValue::from(role.as_str())),
        ]);
        conn.execute_insert(&q).await?;
    }
    Ok(())
}

/// The IDs of the `user.role.*` config entities with `is_admin: true`, in
/// config name order (`loadByProperties()` loads by name).
async fn admin_roles(conn: &Connection) -> Result<Vec<String>, InstallError> {
    let storage = rupal_config::DatabaseStorage::without_caches(conn);
    let mut out = Vec::new();
    for name in storage.list_all("", "user.role.").await? {
        if let Some(Value::Array(role)) = storage.read("", &name).await?
            && matches!(role.get("is_admin"), Some(Value::Bool(true)))
            && let Some(id) = role.get("id").and_then(Value::as_str)
        {
            out.push(id.to_owned());
        }
    }
    Ok(out)
}
