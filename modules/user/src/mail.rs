//! User mails: `UserHooks::mail()` (`hook_mail()`), the
//! `NotificationHandler` operations, and the token environment of a
//! request.

use std::sync::Arc;

use rupal_database::{Connection, Value as DbValue};
use rupal_hook::HookRegistry;
use rupal_mail::{MailArgs, MailHook, MailManager, MailMessage, MailParams, format::MailBase};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{RouteProvider, UrlContext};
use rupal_token::{
    CacheableMetadata, Replacements, SiteTokenEnvironment, Token, TokenData, TokenDataItem,
    TokenEnvironment, TokenOptions, TokenUser, UrlBuilder, render_from_html,
};

/// The mail operations of `NotificationHandler` (`user.settings:notify.<op>`,
/// `user.mail:<op>.subject|body`).
pub const MAIL_OPERATIONS: &[&str] = &[
    "register_admin_created",
    "register_no_approval_required",
    "register_pending_approval",
    "register_pending_approval_admin",
    "password_reset",
    "status_activated",
    "status_blocked",
    "cancel_confirm",
    "status_canceled",
];

/// The config objects that user mails and core tokens read.
const MAIL_CONFIG: &[&str] = &[
    "system.site",
    "system.mail",
    "system.date",
    "user.settings",
    "user.mail",
    "core.date_format.short",
    "core.date_format.medium",
    "core.date_format.long",
    "core.date_format.fallback",
];

/// `hook_mail()` of the user module (`UserHooks::mail()`): subject and body
/// from `user.mail:<key>`, tokens with the one-time login callback, `clear`.
#[rupal_hook::hook(MailHook)]
pub fn mail(args: &mut MailArgs<'_>) {
    let token = args.token;
    let env = token.env();
    let Some(account) = args.message.params.account.clone() else {
        return;
    };
    let langcode = args.message.langcode.clone();
    let data = TokenData::new().with("user", TokenDataItem::User(account));
    let callback =
        |r: &mut Replacements, d: &TokenData, _o: &TokenOptions<'_>, m: &mut CacheableMetadata| {
            crate::tokens::one_time_tokens(env, r, d, m);
        };
    let options = TokenOptions {
        langcode: Some(&langcode),
        clear: true,
        callback: Some(&callback),
    };
    let subject = env
        .config_string("user.mail", &[args.key, "subject"])
        .unwrap_or_default();
    let body = env
        .config_string("user.mail", &[args.key, "body"])
        .unwrap_or_default();
    let mut meta = CacheableMetadata::new();
    if let Ok(s) = token.replace(&subject, &data, &options, &mut meta) {
        args.message.subject.push_str(&render_from_html(&s));
    }
    if let Ok(b) = token.replace_plain(&body, &data, &options, &mut meta) {
        args.message.body.push(rupal_token::TokenValue::plain(b));
    }
}

/// Loads a user as token data (`User::load($uid)`), `None` when missing.
///
/// # Errors
///
/// A database error.
pub async fn load_token_user(
    conn: &Connection,
    uid: u64,
) -> Result<Option<TokenUser>, rupal_database::Error> {
    let rows = conn
        .fetch_all(
            "SELECT u.[uuid], d.[name], d.[mail], d.[created], d.[login], d.[pass], d.[preferred_langcode] \
             FROM {users} u INNER JOIN {users_field_data} d ON d.[uid] = u.[uid] \
             WHERE u.[uid] = :uid AND d.[default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let text = |c: &str| {
        row.get(c)
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    let int = |c: &str| row.get(c).and_then(DbValue::as_i64).unwrap_or(0);
    let mail = row.get("mail").and_then(DbValue::to_php_string);
    let pass = row.get("pass").and_then(DbValue::to_php_string);
    Ok(Some(TokenUser {
        uid,
        uuid: text("uuid"),
        name: text("name"),
        mail,
        created: int("created"),
        login: int("login"),
        pass,
        preferred_langcode: text("preferred_langcode"),
        cache_tags: vec![format!("user:{uid}")],
    }))
}

/// The facts of a request that build its token environment.
#[derive(Debug, Clone)]
pub struct MailRequest {
    /// The routes (`url_generator`); `None`: the core token route table.
    pub routes: Option<Arc<RouteProvider>>,
    /// The request context.
    pub url_context: UrlContext,
    /// `getRequestTime()`.
    pub request_time: i64,
    /// `Settings::getHashSalt()`.
    pub hash_salt: String,
    /// The current user ID.
    pub current_uid: u64,
}

/// The token environment of a request: config from the database, URL
/// generation with the site's routes.
///
/// # Errors
///
/// A database or config error (as text).
pub async fn token_environment(
    conn: &Connection,
    request: &MailRequest,
) -> Result<SiteTokenEnvironment, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names: Vec<String> = MAIL_CONFIG.iter().map(|s| (*s).to_owned()).collect();
    let mut config = std::collections::BTreeMap::new();
    for (name, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if let Value::Array(data) = data {
            config.insert(name, data);
        }
    }
    let current_user = load_token_user(conn, request.current_uid)
        .await
        .map_err(|e| e.to_string())?
        .map(Arc::new);
    let timezone = config
        .get("system.date")
        .and_then(|c: &PhpArray| c.get("timezone"))
        .and_then(Value::as_array)
        .and_then(|t| t.get("default"))
        .and_then(Value::as_str)
        .unwrap_or("UTC")
        .to_owned();
    let ctx = &request.url_context;
    let port = match ctx.scheme.as_str() {
        "http" if ctx.http_port != 80 => format!(":{}", ctx.http_port),
        "https" if ctx.https_port != 443 => format!(":{}", ctx.https_port),
        _ => String::new(),
    };
    Ok(SiteTokenEnvironment {
        config,
        complete_base_url: format!("{}://{}{port}{}", ctx.scheme, ctx.host, ctx.base_url),
        base_path: ctx.base_path.clone(),
        urls: request.routes.as_ref().map_or(UrlBuilder::CoreTable, |r| {
            UrlBuilder::Routes(Arc::clone(r), ctx.clone())
        }),
        request_time: request.request_time,
        server_request_time: request.request_time,
        timezone,
        current_user,
        hash_salt: request.hash_salt.clone(),
    })
}

/// `NotificationHandler::sendToUser($op, $account)`: the mail when
/// `user.settings:notify.<op>` is on and the account has an email address.
///
/// # Errors
///
/// A mail error (unknown backend).
pub async fn send_to_user(
    hooks: &HookRegistry,
    env: &dyn TokenEnvironment,
    mails: &MailManager,
    op: &str,
    account: Arc<TokenUser>,
) -> Result<Option<MailMessage>, rupal_mail::MailError> {
    let notify = env
        .config("user.settings")
        .and_then(|c| c.get("notify"))
        .and_then(Value::as_array)
        .and_then(|n| n.get(op))
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    if !notify {
        return Ok(None);
    }
    let Some(to) = account.mail.clone().filter(|m| !m.is_empty()) else {
        return Ok(None);
    };
    // getReplyToAddress(): mail_notification, else the site mail.
    let reply = env
        .config_string("system.site", &["mail_notification"])
        .filter(|m| !m.is_empty())
        .or_else(|| env.config_string("system.site", &["mail"]))
        .filter(|m| !m.is_empty());
    let token = Token::new(hooks, env);
    let langcode = account.preferred_langcode.clone();
    let params = MailParams {
        account: Some(account),
        ..MailParams::default()
    };
    let message = mails
        .mail(
            hooks,
            &token,
            "user",
            op,
            &to,
            &langcode,
            params,
            reply.as_deref(),
            true,
        )
        .await?;
    Ok(Some(message))
}

/// The base URL and path of `htmlToMailUrls()` for an environment.
pub fn mail_base(env: &dyn TokenEnvironment) -> MailBase {
    MailBase {
        base_url: env.complete_base_url(),
        base_path: format!("{}/", env.base_path()),
    }
}

/// `NotificationHandler::sendPasswordReset()` for the `user_pass` form.
#[derive(Debug, Clone)]
pub struct UserMailer {
    /// The database.
    pub conn: Arc<Connection>,
    /// The request facts.
    pub request: MailRequest,
    /// The enabled modules in module order (the hook registry).
    pub modules: Vec<String>,
    /// The request services and log data (`None`: no log entries).
    pub log: Option<(rupal_page::RequestServices, crate::log::LogRequest)>,
}

impl UserMailer {
    /// Sends the mail of `op` to user `uid` (`None`: not sent).
    ///
    /// # Errors
    ///
    /// A database, config or mail error (as text).
    pub async fn send(&self, op: &str, uid: u64) -> Result<Option<MailMessage>, String> {
        let (env, hooks, mails) = self.services().await?;
        let Some(account) = load_token_user(&self.conn, uid)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        send_to_user(&hooks, &env, &mails, op, Arc::new(account))
            .await
            .map_err(|e| e.to_string())
    }

    /// `NotificationHandler::sendRegisterPendingApproval()`: the
    /// `register_pending_approval` mail to user `uid`, then
    /// `sendRegisterPendingApprovalAdmin()`: `register_pending_approval_admin`
    /// to the site's notification address (`mail_notification`, else the
    /// site mail) in the site's default language, without a reply-to, when
    /// `user.settings:notify.register_pending_approval` is on. Returns the
    /// user's mail (`None`: not sent).
    ///
    /// # Errors
    ///
    /// A database, config or mail error (as text).
    pub async fn send_register_pending_approval(
        &self,
        uid: u64,
    ) -> Result<Option<MailMessage>, String> {
        let (env, hooks, mails) = self.services().await?;
        let Some(account) = load_token_user(&self.conn, uid)
            .await
            .map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        let account = Arc::new(account);
        let op = "register_pending_approval";
        let sent = send_to_user(&hooks, &env, &mails, op, Arc::clone(&account))
            .await
            .map_err(|e| e.to_string())?;
        let notify = env
            .config("user.settings")
            .and_then(|c| c.get("notify"))
            .and_then(Value::as_array)
            .and_then(|n| n.get(op))
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        // getAdminAddress().
        let admin = env
            .config_string("system.site", &["mail_notification"])
            .filter(|m| !m.is_empty())
            .or_else(|| env.config_string("system.site", &["mail"]))
            .filter(|m| !m.is_empty());
        if notify && let Some(admin) = admin {
            let langcode = env
                .config_string("system.site", &["default_langcode"])
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| "en".to_owned());
            let token = Token::new(&hooks, &env);
            let params = MailParams {
                account: Some(account),
                ..MailParams::default()
            };
            mails
                .mail(
                    &hooks,
                    &token,
                    "user",
                    "register_pending_approval_admin",
                    &admin,
                    &langcode,
                    params,
                    None,
                    true,
                )
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(sent)
    }

    /// The token environment, the hook registry and the mail manager of the
    /// request.
    async fn services(&self) -> Result<(SiteTokenEnvironment, HookRegistry, MailManager), String> {
        let env = token_environment(&self.conn, &self.request).await?;
        let modules: Vec<rupal_hook::ModuleName> = self
            .modules
            .iter()
            .filter_map(|m| rupal_hook::find_module(m).map(|i| i.name))
            .collect();
        let hooks = HookRegistry::build(&modules).map_err(|e| e.to_string())?;
        let state = Arc::new(rupal_keyvalue::State::new(Arc::new(
            rupal_keyvalue::DatabaseStorage::new(Arc::clone(&self.conn), "state"),
        )));
        let mails = MailManager::with_core_backends(state, mail_base(&env));
        Ok((env, hooks, mails))
    }
}

/// `true` when the mail was sent (`$message['result']`).
#[must_use]
pub fn was_sent(sent: &Result<Option<MailMessage>, String>) -> bool {
    matches!(
        sent,
        Ok(Some(MailMessage {
            result: Some(true),
            ..
        }))
    )
}

#[async_trait::async_trait]
impl rupal_form::user::PasswordResetMailer for UserMailer {
    async fn send_password_reset(&self, uid: u64) -> bool {
        let sent = self.send("password_reset", uid).await;
        let ok = was_sent(&sent);
        if ok
            && let Some((services, log)) = &self.log
            && let Ok(Some(account)) = load_token_user(&self.conn, uid).await
        {
            crate::log::info(
                services,
                log,
                self.request.current_uid,
                "Password reset instructions mailed to %name at %email.",
                &[
                    ("%name", account.name),
                    ("%email", account.mail.unwrap_or_default()),
                ],
            )
            .await;
        }
        ok
    }

    async fn unknown_account(&self, name: &str) {
        if let Some((services, log)) = &self.log {
            crate::log::info(
                services,
                log,
                self.request.current_uid,
                "Password reset form was submitted with an unknown or inactive account: %name.",
                &[("%name", name.to_owned())],
            )
            .await;
        }
    }
}
