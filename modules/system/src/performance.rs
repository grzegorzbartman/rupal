//! `PerformanceController::build()` (`system.performance_settings`,
//! `/admin/config/development/performance`): the
//! `ClearCacheForm` in a "Clear cache" details element and the
//! `PerformanceForm` (`ConfigFormBase`) on one page.
//!
//! "Clear all caches" is `drupal_flush_all_caches()` as Rupal does it
//! (`rupal cache:rebuild`, [`rupal_update::flush`]); a running server then
//! rebuilds its menu links ([`rupal_page::RequestServices::site_reload`]).
//! Rupal serves CSS/JS aggregates from memory, so the optimized assets
//! path is always writable and the aggregation checkboxes are never
//! disabled; `deleteAll()` of the collection optimizers has no files to
//! delete.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormBuilder, FormContext, FormInterface, FormState};
use rupal_page::config_form::{self, ConfigFormEnv};
use rupal_page::controller::ControllerResponse;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::config_forms::{el, env, form_error};

/// The periods of the max age select (the block cache periods).
pub const PERIODS: [i64; 14] = [
    0, 60, 180, 300, 600, 900, 1800, 2700, 3600, 10800, 21600, 32400, 43200, 86400,
];

/// `ClearCacheForm`.
#[derive(Debug)]
pub struct ClearCacheForm {
    /// The database.
    pub conn: Arc<rupal_database::Connection>,
    /// Set when the caches were cleared (the controller then rebuilds the
    /// site's menu links).
    pub cleared: AtomicBool,
}

#[async_trait]
impl FormInterface for ClearCacheForm {
    fn form_id(&self) -> String {
        "system_clear_cache".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "clear",
            Value::Array(el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Clear all caches", &[])),
            ])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        rupal_update::flush::drupal_flush_all_caches(&self.conn)
            .await
            .map_err(|e| form_error(&e))?;
        self.cleared.store(true, Ordering::SeqCst);
        ctx.messenger
            .add_message(t("Caches cleared.", &[]), "status");
        Ok(())
    }
}

/// `PerformanceForm`.
#[derive(Debug, Clone)]
pub struct PerformanceForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// Whether the `page_cache` module is enabled.
    pub page_cache: bool,
    /// `Url::fromRoute('system.modules_list')->toString()`.
    pub modules_url: String,
}

/// The options of the max age select: `formatInterval()` of each period,
/// `<no caching>` for 0.
#[must_use]
pub fn period_options() -> PhpArray {
    let mut options = PhpArray::new();
    for p in PERIODS {
        let label = if p == 0 {
            format!("<{}>", rupal_form::php::to_str(&t("no caching", &[])))
        } else {
            rupal_token::date::format_interval(p, 2)
        };
        options.insert(p, Value::str(&label));
    }
    options
}

#[async_trait]
impl FormInterface for PerformanceForm {
    fn form_id(&self) -> String {
        "system_performance_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut caching = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Caching", &[])),
            ("#open", Value::Bool(true)),
        ]);
        caching.insert(
            "page_cache_maximum_age",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("Browser and proxy cache maximum age", &[])),
                (
                    "#config_target",
                    Value::str("system.performance:cache.page.max_age"),
                ),
                ("#options", Value::Array(period_options())),
                (
                    "#description",
                    t(
                        "This is used as the value for max-age in Cache-Control headers.",
                        &[],
                    ),
                ),
            ])),
        );
        caching.insert(
            "internal_page_cache",
            Value::Array(el(&[
                (
                    "#markup",
                    t(
                        "Drupal provides an <a href=\":module_enable\">Internal Page Cache module</a> that is recommended for small to medium-sized websites.",
                        &[(":module_enable", Value::str(&self.modules_url))],
                    ),
                ),
                ("#access", Value::Bool(!self.page_cache)),
            ])),
        );
        form.insert("caching", Value::Array(caching));
        let mut bandwidth = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Bandwidth optimization", &[])),
            ("#open", Value::Bool(true)),
            (
                "#description",
                t(
                    "External resources can be optimized automatically, which can reduce both the size and number of requests made to your website.",
                    &[],
                ),
            ),
        ]);
        for (key, title, target) in [
            (
                "preprocess_css",
                "Aggregate CSS files",
                "system.performance:css.preprocess",
            ),
            (
                "preprocess_js",
                "Aggregate JavaScript files",
                "system.performance:js.preprocess",
            ),
        ] {
            bandwidth.insert(
                key,
                Value::Array(el(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t(title, &[])),
                    ("#config_target", Value::str(target)),
                    ("#disabled", Value::Bool(false)),
                ])),
            );
        }
        form.insert("bandwidth_optimization", Value::Array(bandwidth));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &[]).await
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

/// Runs one form of the page: the processed form, or the response its
/// submit handler set (the redirect back to the page).
async fn run(
    form: &dyn FormInterface,
    fctx: FormContext,
) -> Result<Result<PhpArray, ControllerResponse>, PageError> {
    let mut builder = FormBuilder::new(fctx);
    match builder
        .get_form(form, Vec::new())
        .await
        .map_err(|e| PageError::Setup(format!("form: {e}")))?
    {
        rupal_form::BuildResult::Form(f) => Ok(Ok(f)),
        rupal_form::BuildResult::Response(r) => Ok(Err(match r.location {
            Some(location) => ControllerResponse::Redirect {
                status: r.status,
                location,
            },
            None => ControllerResponse::Response {
                status: r.status,
                body: r.content,
            },
        })),
    }
}

/// `PerformanceController::build()`.
async fn build(
    ctx: &PageContext,
    request: &Arc<rupal_page::controller::ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let clear = ClearCacheForm {
        conn: Arc::clone(&request.services.conn),
        cleared: AtomicBool::new(false),
    };
    let mut cache_clear = match run(&clear, rupal_page::form::form_context(ctx, request)).await? {
        Ok(f) => f,
        Err(response) => {
            if clear.cleared.load(Ordering::SeqCst)
                && let Some(reload) = &request.services.site_reload
            {
                reload().await;
            }
            return Ok(response);
        }
    };
    let performance = PerformanceForm {
        env: env(ctx, request).await?,
        page_cache: ctx.module_exists("page_cache"),
        modules_url: config_form::route_path(ctx, &request.services.routes, "system.modules_list")?,
    };
    let mut fctx = rupal_page::form::form_context(ctx, request);
    fctx.services = Arc::new(performance.env.clone());
    let performance = match run(&performance, fctx).await? {
        Ok(f) => f,
        Err(response) => return Ok(response),
    };
    let button = cache_clear.remove("clear").unwrap_or(Value::Null);
    let mut details = el(&[
        ("#type", Value::str("details")),
        ("#title", t("Clear cache", &[])),
        ("#open", Value::Bool(true)),
    ]);
    details.insert("clear", button);
    // An element added after the form was built gets its `#type` defaults
    // here (`details` theme wrapper): the renderer does not process it.
    rupal_form::admin_elements::with_element_info(&mut details, "details", &ctx.theme);
    cache_clear.insert("clear_cache", Value::Array(details));
    let mut build = PhpArray::new();
    build.insert("cache_clear", Value::Array(cache_clear));
    build.insert("performance", Value::Array(performance));
    rupal_page::admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `PerformanceController::build()` (`system.performance_settings`).
    PerformanceController,
    "Drupal\\system\\Controller\\PerformanceController.build",
    |ctx, request| { build(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_labels_follow_format_interval() {
        let o = period_options();
        assert_eq!(o.get(0).and_then(Value::as_str), Some("<no caching>"));
        assert_eq!(o.get(60).and_then(Value::as_str), Some("1 min"));
        assert_eq!(o.get(2700).and_then(Value::as_str), Some("45 min"));
        assert_eq!(o.get(10800).and_then(Value::as_str), Some("3 hours"));
        assert_eq!(o.get(86400).and_then(Value::as_str), Some("1 day"));
        assert_eq!(o.len(), 14);
    }
}
