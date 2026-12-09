//! The asset side of an AJAX response in a Drupal theme:
//! `AjaxResponseAttachmentsProcessor::buildAttachmentsCommands()` with
//! Drupal's libraries. A Rupal theme answers
//! htmx requests with HTML (`crate::htmx`) and loads no library.

use std::path::Path;

use rupal_asset::{AssetResolver, AttachedAssets, JsItem, LibraryDiscovery};
use rupal_component::nested_array;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::{AjaxCommand, AjaxResponse};

use crate::context::{PageContext, php_text};
use crate::error::PageError;

/// The asset side of an AJAX response.
#[derive(Debug, Clone, Copy)]
pub struct AjaxAssets<'a> {
    /// The page context of the request.
    pub ctx: &'a PageContext,
    /// Library discovery of the active theme.
    pub discovery: &'a LibraryDiscovery,
    /// The docroot (aggregate hashes read the files).
    pub docroot: &'a Path,
}

impl AjaxAssets<'_> {
    fn preprocess(&self, kind: &str) -> bool {
        self.ctx
            .config
            .value("system.performance", &[kind, "preprocess"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    }

    /// `buildAttachmentsCommands()`: prepends `settings`, `add_css` and
    /// `add_js` (head, body) for the response's attachments and sets its
    /// `library` attachment to the response's libraries. Returns the
    /// libraries of the response (the caller adds them to the loaded ones).
    ///
    /// # Errors
    ///
    /// Asset resolution errors; a theme token (`ajaxPageState.theme_token`
    /// for a theme that is not the default) is not ported.
    pub fn build_attachments_commands(
        &self,
        response: &mut AjaxResponse,
        already_loaded: &[String],
    ) -> Result<Vec<String>, PageError> {
        let attached = &response.attachments;
        let mut libraries: Vec<String> = Vec::new();
        if let Some(Value::Array(l)) = attached.get("library") {
            for (_, v) in l.iter() {
                let v = php_text(v);
                if !libraries.contains(&v) {
                    libraries.push(v);
                }
            }
        }
        let asset_settings = match attached.get("drupalSettings") {
            Some(Value::Array(s)) => s.clone(),
            _ => PhpArray::new(),
        };
        let assets = AttachedAssets {
            libraries: libraries.clone(),
            already_loaded: already_loaded.to_vec(),
            settings: asset_settings.clone(),
        };
        let resolver = AssetResolver::new(self.discovery);
        let aggregate = rupal_asset::AggregateContext {
            docroot: self.docroot.to_path_buf(),
            hash_salt: self.ctx.config.hash_salt.as_bytes().to_vec(),
            theme: self.ctx.theme.clone(),
            language: self.ctx.request.language.interface.clone(),
            assets_url: self.ctx.config.assets_url.clone(),
        };
        let css = if self.preprocess("css") {
            resolver.css_assets_optimized(&assets, &aggregate)?
        } else {
            resolver.css_assets(&assets)?
        };
        let js = if self.preprocess("js") {
            resolver.js_assets_optimized(&assets, &aggregate)?
        } else {
            resolver.js_assets(&assets)?
        };
        let qs = &self.ctx.config.asset_query_string;
        let mut has_settings = false;
        let mut head: Vec<PhpArray> = Vec::new();
        let mut body: Vec<PhpArray> = Vec::new();
        for (list, target) in [(&js.header, &mut head), (&js.footer, &mut body)] {
            for item in list {
                match item {
                    JsItem::Settings(_) => has_settings = true,
                    JsItem::File(asset) => {
                        target.push(super::assets::js_script_attributes(asset, qs)?);
                    }
                }
            }
        }
        let mut resource: Vec<AjaxCommand> = Vec::new();
        if !css.is_empty() {
            resource.push(AjaxCommand::AddCss {
                styles: css
                    .iter()
                    .map(|a| super::assets::css_link_attributes(a, qs))
                    .collect(),
            });
        }
        if !head.is_empty() {
            resource.push(AjaxCommand::AddJs {
                scripts: head,
                selector: "head".into(),
            });
        }
        if !body.is_empty() {
            resource.push(AjaxCommand::AddJs {
                scripts: body,
                selector: "body".into(),
            });
        }
        for c in resource.into_iter().rev() {
            response.add_command(c, true);
        }
        if has_settings {
            let settings = self.settings(&resolver, &assets, &asset_settings)?;
            if !settings.is_empty() {
                response.add_command(
                    AjaxCommand::Settings {
                        settings,
                        merge: true,
                    },
                    true,
                );
            }
        }
        let mut list = PhpArray::new();
        for l in &libraries {
            list.push(Value::str(l));
        }
        response.attachments.insert("library", Value::Array(list));
        Ok(libraries)
    }

    /// The settings of `getJsAssets()` for an AJAX response: the libraries'
    /// settings, `system_js_settings_build()` (`ajaxPageState.theme` when
    /// `core/drupal.ajax` is loaded), the attached settings, the alter hooks
    /// of system and user; without `path` (`buildAttachmentsCommands()`).
    fn settings(
        &self,
        resolver: &AssetResolver<'_>,
        assets: &AttachedAssets,
        asset_settings: &PhpArray,
    ) -> Result<PhpArray, PageError> {
        let mut settings = resolver.library_settings(assets)?;
        let ajax_loaded = resolver
            .libraries_with_dependencies(&assets.already_loaded)?
            .iter()
            .any(|l| l == rupal_template::library_map::core::DRUPAL_AJAX);
        if settings.contains_key("ajaxPageState") || ajax_loaded {
            let state = match settings.get("ajaxPageState") {
                Some(Value::Array(s)) => s.clone(),
                _ => PhpArray::new(),
            };
            let mut state = state;
            state.insert("theme", Value::str(&self.ctx.theme));
            settings.insert("ajaxPageState", Value::Array(state));
        }
        let mut settings =
            nested_array::merge_deep_array(&[settings, asset_settings.clone()], true);
        super::assets::js_settings_alter(self.ctx, &mut settings, resolver, assets, None)?;
        // During AJAX requests the path settings are not sent again.
        settings.remove("path");
        Ok(settings)
    }
}
