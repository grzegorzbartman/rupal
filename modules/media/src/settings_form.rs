//! `MediaSettingsForm` (`media.settings`, `/admin/config/media/media-settings`,
//! a `ConfigFormBase`): the iFrame domain of oEmbed content and the
//! standalone media URL, with `IFrameUrlHelper::isSecure()`'s warning.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_form::{
    self, ConfigFormEnv, ConfigTargetCallback, ConfigTargetFn, ToConfig, config_target,
};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// The `toConfig` of `iframe_domain`: `fn(?string $value) => $value ?: NULL`.
const EMPTY_TO_NULL: &str = "Drupal\\media\\Form\\MediaSettingsForm::iframeDomainToConfig";

fn empty_to_null(v: &Value) -> ToConfig {
    let empty = match v {
        Value::Null | Value::Bool(false) => true,
        Value::String(s) => s.is_empty() || s.as_slice() == b"0",
        _ => false,
    };
    ToConfig::Value(if empty { Value::Null } else { v.clone() })
}

inventory::submit! {
    ConfigTargetCallback { name: EMPTY_TO_NULL, callback: ConfigTargetFn::ToConfig(empty_to_null) }
}

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// `IFrameUrlHelper::isSecure()`: the domain's host is set and is not the
/// host of the site's base URL.
#[must_use]
pub fn is_secure(domain: &str, site_host: &str) -> bool {
    if domain.is_empty() {
        return false;
    }
    let host = |url: &str| -> Option<String> {
        let rest = url.split_once("://").map(|(_, r)| r)?;
        let authority = rest.split(['/', '?', '#']).next()?;
        let authority = authority.rsplit('@').next()?;
        let host = match authority.strip_prefix('[') {
            Some(v6) => v6.split(']').next()?.to_owned(),
            None => authority.split(':').next()?.to_owned(),
        };
        (!host.is_empty()).then_some(host)
    };
    match (host(domain), host(&format!("http://{site_host}"))) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

/// `MediaSettingsForm`.
#[derive(Debug, Clone)]
pub struct MediaSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `Request::getHttpHost()` (the base URL's host).
    pub host: String,
}

#[async_trait]
impl FormInterface for MediaSettingsForm {
    fn form_id(&self) -> String {
        "media_settings_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let settings = self.env.raw("media.settings").await?;
        let domain = settings
            .get("iframe_domain")
            .map(rupal_form::php::to_str)
            .unwrap_or_default();
        if !is_secure(&domain, &self.host) {
            ctx.messenger.add_message(
                t(
                    "It is potentially insecure to display oEmbed content in a frame that is served from the same domain as your main Drupal site, as this may allow execution of third-party code. Refer to <a href=\"https://oembed.com/#section3\">oEmbed Security Considerations</a>.",
                    &[],
                ),
                "warning",
            );
        }
        let description = format!(
            "<p>{}</p><p>{}</p>",
            rupal_form::php::to_str(&t(
                "Displaying media assets from third-party services, such as YouTube or Twitter, can be risky. This is because many of these services return arbitrary HTML to represent those assets, and that HTML may contain executable JavaScript code. If handled improperly, this can increase the risk of your site being compromised.",
                &[],
            )),
            rupal_form::php::to_str(&t(
                "In order to mitigate the risks, third-party assets are displayed in an iFrame, which effectively sandboxes any executable code running inside it. For even more security, the iFrame can be served from an alternate domain (that also points to your Drupal site), which you can configure on this page. This helps safeguard cookies and other sensitive information.",
                &[],
            )),
        );
        let Value::Array(mut security) = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Security", &[])),
            ("#description", Value::str(&description)),
            ("#open", Value::Bool(true)),
        ]) else {
            return Ok(form);
        };
        security.insert(
            "iframe_domain",
            el(&[
                ("#type", Value::str("url")),
                ("#title", t("iFrame domain", &[])),
                ("#size", Value::Int(40)),
                ("#maxlength", Value::Int(255)),
                (
                    "#config_target",
                    config_target("media.settings", "iframe_domain", None, Some(EMPTY_TO_NULL)),
                ),
                (
                    "#description",
                    t(
                        "Enter a different domain from which to serve oEmbed content, including the <em>http://</em> or <em>https://</em> prefix. This domain needs to point back to this site, or existing oEmbed content may not display correctly, or at all.",
                        &[],
                    ),
                ),
            ]),
        );
        security.insert(
            "standalone_url",
            el(&[
                ("#prefix", Value::str("<hr>")),
                ("#type", Value::str("checkbox")),
                ("#title", t("Standalone media URL", &[])),
                (
                    "#config_target",
                    Value::str("media.settings:standalone_url"),
                ),
                (
                    "#description",
                    t(
                        "Allow users to access @media-entities at /media/{id}.",
                        &[("@media-entities", Value::str("media items"))],
                    ),
                ),
            ]),
        );
        form.insert("security", Value::Array(security));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["media.settings"]).await
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::submit(&self.env, form, state, ctx).await
    }
}

#[plugin(Controller, id = "Drupal\\media\\Form\\MediaSettingsForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\media\\Form\\MediaSettingsForm"),
})]
#[derive(Debug)]
pub struct MediaSettingsController;

impl CreatePlugin<Controller> for MediaSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "MediaSettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let env = ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
                .await?
                .with_overrides(request.services.settings.config_overrides.clone());
            let form = MediaSettingsForm {
                env,
                host: rupal_page::form::http_host(ctx).to_owned(),
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iframe_domain_security() {
        assert!(!is_secure("", "example.com"));
        assert!(!is_secure("http://example.com", "example.com"));
        assert!(!is_secure("https://example.com:8080/x", "example.com:8080"));
        assert!(is_secure("https://media.example.com", "example.com"));
        assert!(!is_secure("not a url", "example.com"));
    }

    #[test]
    fn empty_iframe_domain_is_null() {
        assert!(matches!(
            empty_to_null(&Value::str("")),
            ToConfig::Value(Value::Null)
        ));
        assert!(matches!(
            empty_to_null(&Value::str("https://a.example")),
            ToConfig::Value(Value::String(_))
        ));
    }
}
