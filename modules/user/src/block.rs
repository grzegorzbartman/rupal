//! `UserLoginBlock` (`user_login_block`).
//!
//! The block plugin interface is synchronous and the form builder is async:
//! `build()` puts a `#lazy_builder` in place of the form
//! (`content.user_login_form`), and a request-bound callback
//! ([`RequestCallbacks`]) builds it with `FormBuilder::getForm()` when the
//! block template prints it. The user links are
//! built at once: default_admin's `block--user-login-block.html.twig` reads
//! `content.user_links['#items']`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_form::php::{self, t};
use rupal_page::blocks::{Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin};
use rupal_page::hooks::{RequestCallbacks, RequestCallbacksArgs};
use rupal_page::{ControllerRequest, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::{Element, RenderError};

/// The lazy builder of the block's form.
pub const FORM_CALLBACK: &str = "Drupal\\user\\Plugin\\Block\\UserLoginBlock::buildForm";

/// `Crypt::hashBase64('\Drupal\user\Plugin\Block\UserLoginBlock::build')`.
pub const ACTION_PLACEHOLDER: &str = "form_action_p_4r8ITd22yaUvXM6SzwrSe9rnQWe48hz9k1Sxto3pBvE";

/// The lazy builder of the action placeholder.
pub const ACTION_CALLBACK: &str =
    "\\Drupal\\user\\Plugin\\Block\\UserLoginBlock::renderPlaceholderFormAction";

/// `UserLoginBlock`.
#[plugin(Block, id = "user_login_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("User login"),
    provider: Cow::Borrowed("user"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct UserLoginBlock;

impl CreatePlugin<Block> for UserLoginBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn link(title: &str, route: &str, link_title: &str, class: &str) -> Value {
    let mut attrs = PhpArray::new();
    attrs.insert("title", t(link_title, &[]));
    attrs.insert("class", php::list(&[class]));
    let mut options = PhpArray::new();
    options.insert("attributes", Value::Array(attrs));
    let url = rupal_routing::Url::from_route(route, PhpArray::new(), options);
    let mut l = PhpArray::new();
    l.insert("#type", Value::str("link"));
    l.insert("#title", t(title, &[]));
    l.insert("#url", rupal_theme::values::url_value(&url));
    Value::Array(l)
}

impl BlockPlugin for UserLoginBlock {
    fn access(&self, ctx: &PageContext) -> bool {
        // UserLoginBlock::blockAccess().
        !ctx.account.is_authenticated()
            && !matches!(ctx.request.route.as_str(), "user.login" | "user.logout")
    }

    /// `UserLoginBlock::build()`.
    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let mut form = PhpArray::new();
        let mut lb = PhpArray::new();
        lb.push(Value::str(FORM_CALLBACK));
        lb.push(Value::Array(PhpArray::new()));
        form.insert("#lazy_builder", Value::Array(lb));

        let mut items = PhpArray::new();
        let register = ctx
            .page
            .config
            .string("user.settings", &["register"])
            .unwrap_or_default();
        if register != "admin_only" {
            items.insert(
                "create_account",
                link(
                    "Create new account",
                    "user.register",
                    "Create a new user account.",
                    "create-account-link",
                ),
            );
        }
        items.insert(
            "request_password",
            link(
                "Reset your password",
                "user.pass",
                "Send password reset instructions via email.",
                "request-password-link",
            ),
        );
        let mut user_links = PhpArray::new();
        user_links.insert("#theme", Value::str("item_list"));
        user_links.insert("#items", Value::Array(items));
        let mut build = PhpArray::new();
        build.insert("user_login_form", Value::Array(form));
        build.insert("user_links", Value::Array(user_links));
        Ok(Element::from_php(&build)?)
    }

    // UserLoginBlock::blockAccess(): AccessResult::allowed() with these
    // contexts for anonymous users outside user.login/user.logout.
    fn access_cache_contexts(&self, ctx: &PageContext) -> Vec<String> {
        if ctx.account.uid == 0
            && !matches!(ctx.request.route.as_str(), "user.login" | "user.logout")
        {
            vec!["route.name".into(), "user.roles:anonymous".into()]
        } else {
            Vec::new()
        }
    }
}

/// The form of `UserLoginBlock::build()`.
async fn build_form(page: &PageContext, req: &ControllerRequest) -> Result<Element, PageError> {
    let login = crate::controllers::login_form(page, req).await?;
    let mut form = match rupal_page::form::get_form(&login, page, req).await? {
        Ok(form) => form,
        Err(response) => {
            // A login submitted through the block on another page:
            // `FormBuilder::buildForm()` throws `EnforcedResponseException`
            // with the submit's redirect, and the page is not sent.
            let uid = req.services.session.uid();
            let response = if page.account.uid == 0 && uid > 0 {
                crate::controllers::finish_login(page, req, uid, response).await?
            } else {
                response
            };
            req.enforce_response(response);
            return Ok(Element::from_php(&PhpArray::new())?);
        }
    };
    if let Some(Value::Array(name)) = form.get_mut("name") {
        if let Some(Value::Array(attrs)) = name.get_mut("#attributes") {
            attrs.remove("autofocus");
        }
        name.insert("#size", Value::Int(15));
    }
    if let Some(Value::Array(pass)) = form.get_mut("pass") {
        pass.insert("#size", Value::Int(15));
    }
    let mut attached = php::arr(&form, "#attached");
    let mut placeholders = php::arr(&attached, "placeholders");
    let mut lb = PhpArray::new();
    lb.push(Value::str(ACTION_CALLBACK));
    lb.push(Value::Array(PhpArray::new()));
    let mut ph = PhpArray::new();
    ph.insert("#lazy_builder", Value::Array(lb));
    placeholders.insert(ArrayKey::str(ACTION_PLACEHOLDER), Value::Array(ph));
    attached.insert("placeholders", Value::Array(placeholders));
    form.insert("#attached", Value::Array(attached));
    form.insert("#action", Value::str(ACTION_PLACEHOLDER));
    Ok(Element::from_php(&form)?)
}

/// Registers the lazy builder of the block's form for this request.
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    let page = Arc::clone(args.ctx);
    let request = Arc::clone(args.request);
    args.callbacks.lazy_builder(FORM_CALLBACK, move |_| {
        let page = Arc::clone(&page);
        let request = Arc::clone(&request);
        Box::pin(async move {
            build_form(&page, &request).await.map_err(|e| {
                let message = match e.not_implemented() {
                    Some(reason) => format!("rupal not implemented: {reason}"),
                    None => e.to_string(),
                };
                RenderError::Callback {
                    name: FORM_CALLBACK.into(),
                    message,
                }
            })
        })
    });
}
