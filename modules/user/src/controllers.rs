//! The controllers of the user routes (plugins of [`Controller`]).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_form::user::{LoginSession, UserLoginForm, UserPasswordForm};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::{Url, UrlContext, UrlGenerator};
use rupal_session::{FloodConfig, UserAuthentication};

use crate::logout::{UserLogoutConfirm, finalize_logout};
use rupal_page::form::form_page;

fn needs_request(name: &str) -> PageError {
    PageError::NotImplemented(format!("{name} without a request"))
}

fn session_error(e: &rupal_session::Error) -> PageError {
    PageError::Setup(format!("session: {e}"))
}

/// `user.auth` of the request.
pub fn user_auth(req: &ControllerRequest) -> UserAuthentication {
    UserAuthentication::new(
        Arc::clone(&req.services.conn),
        Arc::new(rupal_password::PhpPassword::default()),
    )
}

/// The absolute URL of a route (`Url::fromRoute(...)->setAbsolute()`).
fn absolute_url(
    page: &PageContext,
    req: &ControllerRequest,
    route: &str,
    params: PhpArray,
) -> Result<String, PageError> {
    let mut options = PhpArray::new();
    options.insert("absolute", Value::Bool(true));
    let url = Url::from_route(route, params, options);
    UrlGenerator::new(
        &req.services.routes,
        UrlContext::root("http", rupal_page::form::http_host(page)),
    )
    .to_string(&url)
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("url {route}: {e}")))
}

/// `ControllerBase::redirect()`: a 302 to a route.
fn redirect(
    page: &PageContext,
    req: &ControllerRequest,
    route: &str,
    params: PhpArray,
) -> Result<ControllerResponse, PageError> {
    Ok(ControllerResponse::Redirect {
        status: 302,
        location: absolute_url(page, req, route, params)?,
    })
}

fn form_title(content: &ControllerResponse) -> Option<Value> {
    match content {
        ControllerResponse::Page(content) => content.element.get_prop("#title"),
        _ => None,
    }
}

/// `user.login`: `UserLoginForm`.
#[plugin(Controller, id = "Drupal\\user\\Form\\UserLoginForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Form\\UserLoginForm"),
})]
#[derive(Debug)]
pub struct UserLoginController;

impl CreatePlugin<Controller> for UserLoginController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `UserLoginForm` with the services of the request.
///
/// # Errors
///
/// Database errors while reading `user.flood`.
pub async fn login_form(
    page: &PageContext,
    req: &ControllerRequest,
) -> Result<UserLoginForm, PageError> {
    let flood_config = FloodConfig::load(&req.services.conn)
        .await
        .map_err(|e| session_error(&e))?;
    Ok(UserLoginForm {
        auth: user_auth(req),
        flood: rupal_keyvalue::DatabaseFlood::new(
            Arc::clone(&req.services.conn),
            Arc::clone(&req.services.time),
        ),
        flood_config,
        session: Some(LoginSession {
            manager: Arc::clone(&req.services.sessions),
            session: Arc::clone(&req.services.session),
        }),
        logger: Some(Arc::new(crate::log::LoginLog {
            services: req.services.clone(),
            log: crate::log::LogRequest::of(page, req),
        })),
    })
}

/// The parts of `LoginFinalizer::finalizeLogin()` that `user_login_finalize`
/// of rupal-session does not do: the last login time
/// (`UserStorage::updateLastLoginTimestamp()`, with the entity cache entry
/// deleted), and `check_logged_in` (`Cookie::addCheckToUrl()` adds it to the
/// redirect at once, so the session does not keep it).
pub(crate) async fn finalize_login_extras(
    req: &ControllerRequest,
    uid: u64,
    response: ControllerResponse,
) -> Result<ControllerResponse, PageError> {
    let conn = &req.services.conn;
    let uid_i = i64::try_from(uid).unwrap_or(i64::MAX);
    let now = req.services.time.request_time();
    conn.query(
        "UPDATE {users_field_data} SET [login] = :login WHERE [uid] = :uid",
        &rupal_database::args![":login" => now, ":uid" => uid_i],
    )
    .await
    .map_err(|e| PageError::Setup(format!("database: {e}")))?;
    // EntityStorageBase::resetCache(): the memory and persistent entity
    // cache items.
    rupal_entity::memory_cache::reset_cache(conn, "user", &[uid_i]).await;
    Ok(match response {
        ControllerResponse::Redirect { status, location } => {
            let sep = if location.contains('?') { '&' } else { '?' };
            ControllerResponse::Redirect {
                status,
                location: format!("{location}{sep}check_logged_in=1"),
            }
        }
        other => other,
    })
}

/// The rest of `LoginFinalizer::finalizeLogin()` after `UserLoginForm`
/// logged user `uid` in (the login page and the login block): the "Session
/// opened" log entry, `hook_user_login()`, the last login time and
/// `check_logged_in` on the redirect.
///
/// # Errors
///
/// Database errors.
pub(crate) async fn finish_login(
    ctx: &PageContext,
    request: &ControllerRequest,
    uid: u64,
    response: ControllerResponse,
) -> Result<ControllerResponse, PageError> {
    let name = request
        .post
        .get("name")
        .map(rupal_page::context::php_text)
        .unwrap_or_default();
    let name = match crate::mail::load_token_user(&request.services.conn, uid).await {
        Ok(Some(u)) => u.name,
        _ => name,
    };
    crate::log::info(
        &request.services,
        &crate::log::LogRequest::of(ctx, request),
        uid,
        "Session opened for %name.",
        &[("%name", name)],
    )
    .await;
    user_login_hook(ctx, request, uid).await?;
    finalize_login_extras(request, uid, response).await
}

/// `UserHooks::userLogin()` (`hook_user_login()` of the user module): a
/// user without a time zone is asked to set one when `system.date` makes
/// the time zone configurable and asks for the warning. (The theme reset
/// has no Rupal state.)
///
/// # Errors
///
/// Database errors while reading the account's time zone.
pub(crate) async fn user_login_hook(
    ctx: &PageContext,
    request: &ControllerRequest,
    uid: u64,
) -> Result<(), PageError> {
    let on = |key: &str| {
        ctx.config
            .value("system.date", &["timezone", "user", key])
            .is_some_and(rupal_component::nested_array::php_truthy)
    };
    if !on("configurable") || !on("warn") {
        return Ok(());
    }
    let uid_i = i64::try_from(uid).unwrap_or(i64::MAX);
    let timezone = request
        .services
        .conn
        .fetch_all(
            "SELECT [timezone] FROM {users_field_data} WHERE [uid] = :uid",
            &rupal_database::args![":uid" => uid_i],
        )
        .await
        .map_err(|e| PageError::Setup(format!("database: {e}")))?
        .first()
        .and_then(|r| r.get_str("timezone").map(str::to_owned))
        .unwrap_or_default();
    if !timezone.is_empty() {
        return Ok(());
    }
    let mut query = PhpArray::new();
    query.insert("destination", Value::str(&ctx.request.destination));
    let mut options = PhpArray::new();
    options.insert("query", Value::Array(query));
    options.insert("fragment", Value::str("edit-timezone"));
    let mut params = PhpArray::new();
    params.insert("user", Value::Int(uid_i));
    let url = Url::from_route("entity.user.edit_form", params, options);
    let href = UrlGenerator::new(
        &request.services.routes,
        UrlContext::root("http", rupal_page::form::http_host(ctx)),
    )
    .to_string(&url)
    .map(|g| g.url)
    .map_err(|e| PageError::Setup(format!("url entity.user.edit_form: {e}")))?;
    let text = rupal_form::php::t(
        "Configure your <a href=\":user-edit\">account time zone setting</a>.",
        &[(":user-edit", Value::str(&href))],
    );
    rupal_session::messenger::Messenger::new(&request.services.session).add_status(
        rupal_session::messenger::Message::Markup(rupal_page::context::php_text(&text)),
    );
    Ok(())
}

impl HtmlController for UserLoginController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("user.login"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = login_form(ctx, request).await?;
            let response = form_page(&form, ctx, request, None).await?;
            let uid = request.services.session.uid();
            if ctx.account.uid == 0 && uid > 0 {
                return finish_login(ctx, request, uid, response).await;
            }
            Ok(response)
        })
    }
}

/// `user.pass`: `UserPasswordForm`.
#[plugin(Controller, id = "Drupal\\user\\Form\\UserPasswordForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Form\\UserPasswordForm"),
})]
#[derive(Debug)]
pub struct UserPasswordController;

impl CreatePlugin<Controller> for UserPasswordController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserPasswordController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("user.pass"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let auth = user_auth(request);
            let current_user_mail = if ctx.account.uid > 0 {
                auth.load(ctx.account.uid)
                    .await
                    .map_err(|e| session_error(&e))?
                    .map(|a| a.mail)
            } else {
                None
            };
            let form = UserPasswordForm {
                conn: Arc::clone(&request.services.conn),
                auth,
                flood: rupal_keyvalue::DatabaseFlood::new(
                    Arc::clone(&request.services.conn),
                    Arc::clone(&request.services.time),
                ),
                flood_config: FloodConfig::load(&request.services.conn)
                    .await
                    .map_err(|e| session_error(&e))?,
                current_user_mail,
                mailer: Some(Arc::new(crate::mail::UserMailer {
                    conn: Arc::clone(&request.services.conn),
                    request: crate::mail::MailRequest {
                        routes: Some(Arc::clone(&request.services.routes)),
                        url_context: UrlContext::root("http", rupal_page::form::http_host(ctx)),
                        request_time: request.services.time.request_time(),
                        hash_salt: ctx.config.hash_salt.clone(),
                        current_uid: ctx.account.uid,
                    },
                    modules: ctx.modules.clone(),
                    log: Some((
                        request.services.clone(),
                        crate::log::LogRequest::of(ctx, request),
                    )),
                })),
            };
            form_page(&form, ctx, request, None).await
        })
    }
}

/// `user.logout.confirm`: `UserLogoutConfirm`.
#[plugin(Controller, id = "Drupal\\user\\Form\\UserLogoutConfirm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Form\\UserLogoutConfirm"),
})]
#[derive(Debug)]
pub struct UserLogoutConfirmController;

impl CreatePlugin<Controller> for UserLogoutConfirmController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserLogoutConfirmController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("user.logout.confirm"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = UserLogoutConfirm {
                services: request.services.clone(),
                log: crate::log::LogRequest::of(ctx, request),
            };
            let mut response = form_page(&form, ctx, request, None).await?;
            // HtmlFormController: the form's #title is the page title.
            let title = form_title(&response);
            if let ControllerResponse::Page(content) = &mut response {
                content.title = title;
            }
            Ok(response)
        })
    }
}

/// `user.logout`: `UserController::logout()` (the CSRF token was checked
/// by the route's `_csrf_token` requirement).
#[plugin(Controller, id = "Drupal\\user\\Controller\\UserController.logout", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Controller\\UserController::logout"),
})]
#[derive(Debug)]
pub struct UserLogoutController;

impl CreatePlugin<Controller> for UserLogoutController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserLogoutController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("user.logout"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            finalize_logout(&request.services, &crate::log::LogRequest::of(ctx, request)).await;
            redirect(ctx, request, "<front>", PhpArray::new())
        })
    }
}

/// `user.page`: `UserController::userPage()`: the current user's page.
#[plugin(Controller, id = "Drupal\\user\\Controller\\UserController.userPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\user\\Controller\\UserController::userPage"),
})]
#[derive(Debug)]
pub struct UserPageController;

impl CreatePlugin<Controller> for UserPageController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserPageController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("user.page"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut params = PhpArray::new();
            params.insert(
                "user",
                Value::Int(i64::try_from(ctx.account.uid).unwrap_or(i64::MAX)),
            );
            redirect(ctx, request, "entity.user.canonical", params)
        })
    }
}

/// `entity.user.canonical`: `EntityViewController::view()` with
/// `_entity_view: user.full` and the title callback
/// `UserController::userTitle()` (the display name).
#[plugin(Controller, id = "entity_view.user", definition = ControllerDefinition {
    callable: Cow::Borrowed("_entity_view: user.*"),
})]
#[derive(Debug)]
pub struct UserViewController;

impl CreatePlugin<Controller> for UserViewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserViewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request("entity.user.canonical"))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let uid = request
                .raw_parameters
                .get("user")
                .map(rupal_page::context::php_text)
                .and_then(|u| u.parse::<u64>().ok())
                .ok_or_else(|| PageError::Setup("no user parameter".into()))?;
            let conn = &request.services.conn;
            let user = crate::view::load(conn, uid)
                .await?
                .ok_or_else(|| PageError::Setup(format!("user {uid} vanished")))?;
            let view_mode = ctx
                .request
                .route_default("_entity_view")
                .and_then(|v| v.split_once('.'))
                .map_or("full", |(_, m)| m);
            let mut element =
                crate::view::view_user(conn, &user, view_mode, ctx.module_exists("layout_builder"))
                    .await?;
            // The canonical and shortlink head links (absolute URLs).
            let mut params = PhpArray::new();
            params.insert("user", Value::Int(i64::try_from(uid).unwrap_or(i64::MAX)));
            let href = absolute_url(ctx, request, "entity.user.canonical", params)?;
            let mut links = PhpArray::new();
            for rel in ["canonical", "shortlink"] {
                let mut attrs = PhpArray::new();
                attrs.insert("rel", Value::str(rel));
                attrs.insert("href", Value::str(&href));
                let mut item = PhpArray::new();
                item.push(Value::Array(attrs));
                links.push(Value::Array(item));
            }
            let mut attached = element.attached.take().unwrap_or_default();
            attached.insert("html_head_link", Value::Array(links));
            element.attached = Some(attached);
            let cache = element.cache_mut();
            let contexts = cache.contexts.get_or_insert_with(Vec::new);
            contexts.push("url.site".into());
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element,
                title: Some(Value::str(&user.name)),
                parameters: Vec::new(),
            })))
        })
    }
}
