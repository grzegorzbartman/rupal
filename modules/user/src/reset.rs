//! The one-time login routes: `user.reset`
//! (`UserController::resetPass()`), `user.reset.form`
//! (`UserController::getResetPassForm()` with `UserPasswordResetForm`) and
//! `user.reset.login` (`UserController::resetPassLogin()`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::{Connection, Value as DbValue};
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::{Url, UrlContext, UrlGenerator};
use rupal_session::FloodConfig;
use rupal_session::messenger::{Message, Messenger};
use rupal_token::TokenUser;

use rupal_page::form::{form_page, http_host};

/// The session key of the hash (`pass_reset_hash`).
pub const SESSION_HASH: &str = "pass_reset_hash";
/// The session key of the timestamp (`pass_reset_timeout`).
pub const SESSION_TIMEOUT: &str = "pass_reset_timeout";

/// The session key of the password reset token of a user
/// (`pass_reset_<uid>`): the edit form skips the current password check
/// when the `pass-reset-token` query matches it.
pub fn session_token_key(uid: u64) -> String {
    format!("pass_reset_{uid}")
}

fn db_error(e: &rupal_database::Error) -> PageError {
    PageError::Setup(format!("database: {e}"))
}

/// The user of a one-time link: the `OneTimeAuthentication` data and the
/// status.
#[derive(Debug, Clone)]
pub struct ResetUser {
    /// The token data (uid, name, mail, login, pass).
    pub user: TokenUser,
    /// `status`: active.
    pub status: bool,
}

/// `$this->userStorage->load($uid)`: `None` for a missing user or a raw
/// parameter that is no user ID.
///
/// # Errors
///
/// A database error.
pub async fn load_user(conn: &Connection, raw_uid: &str) -> Result<Option<ResetUser>, PageError> {
    let Ok(uid) = raw_uid.parse::<u64>() else {
        return Ok(None);
    };
    if uid.to_string() != raw_uid {
        return Ok(None);
    }
    let Some(user) = crate::mail::load_token_user(conn, uid)
        .await
        .map_err(|e| db_error(&e))?
    else {
        return Ok(None);
    };
    let rows = conn
        .fetch_all(
            "SELECT [status] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(|e| db_error(&e))?;
    let status = rows
        .first()
        .and_then(|r| r.get("status"))
        .and_then(DbValue::as_i64)
        .unwrap_or(0)
        != 0;
    Ok(Some(ResetUser { user, status }))
}

fn raw(req: &ControllerRequest, name: &str) -> String {
    req.raw_parameters
        .get(name)
        .map(rupal_page::context::php_text)
        .unwrap_or_default()
}

/// A route parameter declared `int` in PHP (`int $timestamp`): a numeric
/// string. PHP throws a `TypeError` for others (500).
fn int_param(req: &ControllerRequest, name: &str) -> Result<i64, PageError> {
    let v = raw(req, name);
    v.trim()
        .parse::<i64>()
        .map_err(|_| PageError::Setup(format!("{name} must be of type int, string given")))
}

/// `ControllerBase::redirect()`: a 302 to the absolute URL of a route.
fn redirect(
    page: &PageContext,
    req: &ControllerRequest,
    route: &str,
    params: PhpArray,
    query: Option<PhpArray>,
) -> Result<ControllerResponse, PageError> {
    let mut options = PhpArray::new();
    if let Some(q) = query {
        options.insert("query", Value::Array(q));
    }
    options.insert("absolute", Value::Bool(true));
    let url = Url::from_route(route, params, options);
    let location = UrlGenerator::new(
        &req.services.routes,
        UrlContext::root("http", http_host(page)),
    )
    .to_string(&url)
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("url {route}: {e}")))?;
    Ok(ControllerResponse::Redirect {
        status: 302,
        location,
    })
}

fn add_message(req: &ControllerRequest, kind: &str, template: &str, args: &[(&str, Value)]) {
    Messenger::new(&req.services.session).add_message(
        Message::Markup(php::format(template, args)),
        kind,
        false,
    );
}

/// `user.settings:password_reset_timeout`.
fn reset_timeout(page: &PageContext) -> i64 {
    page.config
        .value("user.settings", &["password_reset_timeout"])
        .and_then(|v| match v {
            Value::Int(i) => Some(*i),
            other => rupal_render::markup::scalar_to_string(other)?.parse().ok(),
        })
        .unwrap_or(86400)
}

fn reset_params(uid: &str, timestamp: &str, hash: &str) -> PhpArray {
    let mut p = PhpArray::new();
    p.insert("uid", Value::str(uid));
    p.insert("timestamp", Value::str(timestamp));
    p.insert("hash", Value::str(hash));
    p
}

/// `UserController::determineErrorRedirect()`: `Ok(None)` when the link is
/// valid, a redirect to `user.pass` with an error message when it expired
/// or was used, [`PageError::AccessDenied`] for a blocked or missing user.
fn determine_error_redirect(
    page: &PageContext,
    req: &ControllerRequest,
    user: Option<&ResetUser>,
    timestamp: i64,
    hash: &str,
) -> Result<Option<ControllerResponse>, PageError> {
    let current = req.services.time.request_time();
    let Some(user) = user.filter(|u| u.status) else {
        return Err(PageError::AccessDenied);
    };
    let timeout = reset_timeout(page);
    if user.user.login != 0 && current - timestamp > timeout {
        add_message(
            req,
            "error",
            "You have tried to use a one-time login link that has expired. Request a new one using the form below.",
            &[],
        );
        return redirect(page, req, "user.pass", PhpArray::new(), None).map(Some);
    }
    if user.user.uid > 0
        && crate::tokens::verify_hmac(
            &user.user,
            timestamp,
            hash,
            timeout,
            current,
            &page.config.hash_salt,
        )
    {
        return Ok(None);
    }
    add_message(
        req,
        "error",
        "You have tried to use a one-time login link that has either been used or is no longer valid. Request a new one using the form below.",
        &[],
    );
    redirect(page, req, "user.pass", PhpArray::new(), None).map(Some)
}

/// `user.reset`: `UserController::resetPass()`.
#[plugin(Controller, id = "Drupal\\user\\Controller\\UserController.resetPass", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Controller\\UserController::resetPass"),
})]
#[derive(Debug)]
pub struct UserResetController;

impl CreatePlugin<Controller> for UserResetController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserResetController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "user.reset without a request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { reset_pass(ctx, request).await })
    }
}

async fn reset_pass(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let raw_uid = raw(req, "uid");
    let raw_timestamp = raw(req, "timestamp");
    let hash = raw(req, "hash");
    let timestamp = int_param(req, "timestamp")?;
    let conn = &req.services.conn;
    if ctx.account.uid > 0 {
        // `$account->id() == $uid` (loose: "01" == 1).
        if raw_uid.trim().parse::<u64>().ok() == Some(ctx.account.uid) {
            crate::logout::finalize_logout(&req.services, &crate::log::LogRequest::of(ctx, req))
                .await;
            return redirect(
                ctx,
                req,
                "user.reset",
                reset_params(&raw_uid, &raw_timestamp, &hash),
                None,
            );
        }
        let reset_user = load_user(conn, &raw_uid).await?;
        let valid = reset_user.as_ref().is_some_and(|u| {
            crate::tokens::verify_hmac(
                &u.user,
                timestamp,
                &hash,
                0,
                req.services.time.request_time(),
                &ctx.config.hash_salt,
            )
        });
        match reset_user.filter(|_| valid) {
            Some(u) => {
                let other = crate::mail::load_token_user(conn, ctx.account.uid)
                    .await
                    .map_err(|e| db_error(&e))?
                    .map(|a| a.name)
                    .unwrap_or_default();
                let logout = logout_url(ctx, req).await?;
                add_message(
                    req,
                    "warning",
                    "Another user (%other_user) is already logged into the site on this computer, but you tried to use a one-time link for user %resetting_user. <a href=\":logout\">Log out</a> and try using the link again.",
                    &[
                        ("%other_user", Value::str(&other)),
                        ("%resetting_user", Value::str(&u.user.name)),
                        (":logout", Value::str(&logout)),
                    ],
                );
            }
            None => add_message(
                req,
                "error",
                "The one-time login link you clicked is invalid.",
                &[],
            ),
        }
        return redirect(ctx, req, "<front>", PhpArray::new(), None);
    }
    let reset_user = load_user(conn, &raw_uid).await?;
    if let Some(r) = determine_error_redirect(ctx, req, reset_user.as_ref(), timestamp, &hash)? {
        return Ok(r);
    }
    let session = &req.services.session;
    session.set(SESSION_HASH, serde_json::Value::String(hash.clone()));
    session.set(SESSION_TIMEOUT, serde_json::Value::String(raw_timestamp));
    let mut params = PhpArray::new();
    params.insert("uid", Value::str(&raw_uid));
    redirect(ctx, req, "user.reset.form", params, None)
}

/// `Url::fromRoute('user.logout')->toString()`: without bubbleable
/// metadata the CSRF token is in the URL (`RouteProcessorCsrf`).
async fn logout_url(ctx: &PageContext, req: &ControllerRequest) -> Result<String, PageError> {
    let token = req
        .services
        .csrf
        .get(req.services.session.as_ref(), "user/logout")
        .await
        .map_err(|e| PageError::Setup(format!("csrf: {e}")))?;
    let mut query = PhpArray::new();
    query.insert("token", Value::str(&token));
    let mut options = PhpArray::new();
    options.insert("query", Value::Array(query));
    let url = Url::from_route("user.logout", PhpArray::new(), options);
    UrlGenerator::new(
        &req.services.routes,
        UrlContext::root("http", http_host(ctx)),
    )
    .to_string(&url)
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("url user.logout: {e}")))
}

/// `UserPasswordResetForm` (`user_pass_reset`).
#[derive(Debug, Clone)]
pub struct UserPasswordResetForm {
    /// The account name.
    pub name: String,
    /// The user ID.
    pub uid: u64,
    /// The formatted expiration date (`None`: the first login, no expiry).
    pub expiration_date: Option<String>,
    /// The timestamp of the link (as given).
    pub timestamp: String,
    /// The hash of the link.
    pub hash: String,
    /// `#action`: the `user.reset.login` URL.
    pub action: String,
}

#[async_trait]
impl FormInterface for UserPasswordResetForm {
    fn form_id(&self) -> String {
        "user_pass_reset".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut message = PhpArray::new();
        let title = if let Some(date) = &self.expiration_date {
            message.insert(
                "#markup",
                t(
                    "<p>This is a one-time login for %user_name and will expire on %expiration_date.</p><p>Click on this button to log in to the site and change your password.</p>",
                    &[
                        ("%user_name", Value::str(&self.name)),
                        ("%expiration_date", Value::str(date)),
                    ],
                ),
            );
            set(&mut form, "message", Value::Array(message));
            t("Reset password", &[])
        } else {
            message.insert(
                "#markup",
                t(
                    "<p>This is a one-time login for %user_name.</p><p>Click on this button to log in to the site and change your password.</p>",
                    &[("%user_name", Value::str(&self.name))],
                ),
            );
            set(&mut form, "message", Value::Array(message));
            t("Set password", &[])
        };
        set(&mut form, "#title", title);
        let mut help = PhpArray::new();
        help.insert(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                php::format("This login can be used only once.", &[])
            )),
        );
        set(&mut form, "help", Value::Array(help));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", t("Log in", &[]));
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert("submit", Value::Array(submit));
        set(&mut form, "actions", Value::Array(actions));
        set(&mut form, "#action", Value::str(&self.action));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // The form posts to user.reset.login.
        Ok(())
    }
}

/// `user.reset.form`: `UserController::getResetPassForm()`.
#[plugin(Controller, id = "Drupal\\user\\Controller\\UserController.getResetPassForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Controller\\UserController::getResetPassForm"),
})]
#[derive(Debug)]
pub struct UserResetFormController;

impl CreatePlugin<Controller> for UserResetFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserResetFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "user.reset.form without a request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { reset_pass_form(ctx, request).await })
    }
}

/// PHP `empty()` of a session value.
fn json_empty(v: Option<&serde_json::Value>) -> bool {
    match v {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(s)) => s.is_empty() || s == "0",
        Some(serde_json::Value::Bool(b)) => !b,
        Some(serde_json::Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(serde_json::Value::Array(a)) => a.is_empty(),
        Some(serde_json::Value::Object(o)) => o.is_empty(),
    }
}

fn json_text(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

async fn reset_pass_form(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let session = &req.services.session;
    let timestamp = session.get(SESSION_TIMEOUT);
    let hash = session.get(SESSION_HASH);
    // Removed as soon as they are read (not leaked when the button is not
    // clicked).
    session.remove(SESSION_TIMEOUT);
    session.remove(SESSION_HASH);
    if json_empty(hash.as_ref()) || json_empty(timestamp.as_ref()) {
        return Err(PageError::AccessDenied);
    }
    let timestamp = json_text(timestamp.as_ref());
    let hash = json_text(hash.as_ref());
    let raw_uid = raw(req, "uid");
    let Some(user) = load_user(&req.services.conn, &raw_uid)
        .await?
        .filter(|u| u.status)
    else {
        return Err(PageError::AccessDenied);
    };
    let timeout = reset_timeout(ctx);
    let expiration_date = if user.user.login != 0 {
        // `$timestamp + $timeout` (a numeric string plus an int).
        let ts = rupal_form::php::num(&timestamp).unwrap_or(0.0) as i64;
        Some(format_medium(ctx, req, ts + timeout).await?)
    } else {
        None
    };
    let action = UrlGenerator::new(
        &req.services.routes,
        UrlContext::root("http", http_host(ctx)),
    )
    .to_string(&Url::from_route(
        "user.reset.login",
        reset_params(&user.user.uid.to_string(), &timestamp, &hash),
        PhpArray::new(),
    ))
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("url user.reset.login: {e}")))?;
    let form = UserPasswordResetForm {
        name: user.user.name.clone(),
        uid: user.user.uid,
        expiration_date,
        timestamp,
        hash,
        action,
    };
    let mut response = form_page(&form, ctx, req, None).await?;
    if let ControllerResponse::Page(content) = &mut response {
        content.title = content.element.get_prop("#title");
    }
    Ok(response)
}

/// `DateFormatter::format($timestamp)` (type `medium`, the current user's
/// time zone: the site default for the anonymous user).
async fn format_medium(
    ctx: &PageContext,
    req: &ControllerRequest,
    timestamp: i64,
) -> Result<String, PageError> {
    let env = crate::mail::token_environment(&req.services.conn, &mail_request(ctx, req))
        .await
        .map_err(PageError::Setup)?;
    Ok(rupal_token::date::format(
        &env, timestamp, "medium", "", None,
    ))
}

fn mail_request(ctx: &PageContext, req: &ControllerRequest) -> crate::mail::MailRequest {
    crate::mail::MailRequest {
        routes: Some(Arc::clone(&req.services.routes)),
        url_context: UrlContext::root("http", http_host(ctx)),
        request_time: req.services.time.request_time(),
        hash_salt: ctx.config.hash_salt.clone(),
        current_uid: ctx.account.uid,
    }
}

/// `user.reset.login`: `UserController::resetPassLogin()`.
#[plugin(Controller, id = "Drupal\\user\\Controller\\UserController.resetPassLogin", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Controller\\UserController::resetPassLogin"),
})]
#[derive(Debug)]
pub struct UserResetLoginController;

impl CreatePlugin<Controller> for UserResetLoginController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserResetLoginController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "user.reset.login without a request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { reset_pass_login(ctx, request).await })
    }
}

async fn reset_pass_login(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let raw_uid = raw(req, "uid");
    let raw_timestamp = raw(req, "timestamp");
    let hash = raw(req, "hash");
    let timestamp = int_param(req, "timestamp")?;
    let conn = &req.services.conn;
    let user = load_user(conn, &raw_uid).await?;
    if let Some(r) = determine_error_redirect(ctx, req, user.as_ref(), timestamp, &hash)? {
        return Ok(r);
    }
    let Some(user) = user else {
        return Err(PageError::AccessDenied);
    };
    let uid = user.user.uid;
    let flood_config = FloodConfig::load(conn)
        .await
        .map_err(|e| PageError::Setup(format!("session: {e}")))?;
    let identifier = if flood_config.uid_only {
        uid.to_string()
    } else {
        format!("{uid}-{}", req.client_ip)
    };
    let flood =
        rupal_keyvalue::DatabaseFlood::new(Arc::clone(conn), Arc::clone(&req.services.time));
    let flood_err = |e: rupal_keyvalue::Error| PageError::Setup(format!("flood: {e}"));
    flood
        .clear("user.failed_login_user", &identifier)
        .await
        .map_err(flood_err)?;
    flood
        .clear("user.http_login", &identifier)
        .await
        .map_err(flood_err)?;
    // LoginFinalizer::finalizeLogin().
    let account = crate::controllers::user_auth(req)
        .load(uid)
        .await
        .map_err(|e| PageError::Setup(format!("session: {e}")))?
        .ok_or(PageError::AccessDenied)?;
    let log = crate::log::LogRequest::of(ctx, req);
    crate::log::info(
        &req.services,
        &log,
        uid,
        "Session opened for %name.",
        &[("%name", user.user.name.clone())],
    )
    .await;
    rupal_session::auth::finalize_login(&req.services.sessions, &req.services.session, &account)
        .await;
    crate::controllers::user_login_hook(ctx, req, uid).await?;
    crate::log::info(
        &req.services,
        &log,
        uid,
        "User %name used one-time login link at time %timestamp.",
        &[
            ("%name", user.user.name.clone()),
            ("%timestamp", raw_timestamp.clone()),
        ],
    )
    .await;
    add_message(req, "status", "You have used a one-time login link.", &[]);
    let token = rupal_component::crypt::random_bytes_base64(55);
    req.services.session.set(
        &session_token_key(uid),
        serde_json::Value::String(token.clone()),
    );
    flood
        .clear("user.password_request_user", &raw_uid)
        .await
        .map_err(flood_err)?;
    let mut params = PhpArray::new();
    params.insert("user", Value::Int(i64::try_from(uid).unwrap_or(i64::MAX)));
    let mut query = PhpArray::new();
    query.insert("pass-reset-token", Value::str(&token));
    let response = redirect(ctx, req, "entity.user.edit_form", params, Some(query))?;
    crate::controllers::finalize_login_extras(req, uid, response).await
}
