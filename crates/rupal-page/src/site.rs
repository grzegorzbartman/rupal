//! What page assembly builds once per site: the theme registry of the
//! active theme, the library discovery of a Drupal theme (the legacy path,
//! `crate::legacy_theme`, only with the `drupal-themes` feature), the route provider for URLs.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rupal_routing::RouteProvider;
use rupal_template::Templates;
use rupal_theme::hook_theme::{ExtensionPath, RegistrySources, ThemeSource};
use rupal_theme::{ActiveTheme, Registry};

use crate::error::PageError;

/// `\Drupal::VERSION`.
pub const DRUPAL_VERSION: &str = rupal_kernel::version::DRUPAL_CORE_VERSION;

/// One enabled module.
#[derive(Debug, Clone)]
pub struct ModuleInfo {
    /// Machine name.
    pub name: String,
    /// Path relative to the site_root (`core/modules/system`).
    pub path: String,
    /// `core.extension` weight.
    pub weight: i64,
}

/// The inputs of [`PageSite::boot`].
#[derive(Debug, Clone)]
pub struct PageSiteInput {
    /// The site root: the folder that the relative file paths of the
    /// settings start from (`sites/default/files`). With the `drupal-themes`
    /// feature and a Drupal theme, the Drupal docroot (templates, libraries).
    pub site_root: PathBuf,
    /// The enabled modules in module order.
    pub modules: Vec<ModuleInfo>,
    /// The default theme (`system.theme:default`).
    pub theme: String,
    /// The installed themes (`core.extension` `theme` keys).
    pub installed_themes: Vec<String>,
    /// The routes (URL generation).
    pub routes: Arc<RouteProvider>,
}

/// The per-site part of page assembly. Share it with `Arc`.
#[derive(Debug)]
pub struct PageSite {
    pub(crate) site_root: PathBuf,
    pub(crate) theme: ActiveTheme,
    pub(crate) registry: Registry,
    pub(crate) extension_paths: HashMap<String, String>,
    pub(crate) modules: Vec<String>,
    pub(crate) installed_themes: Vec<String>,
    /// Drupal's libraries of a Drupal theme; `None` in a Rupal theme.
    /// Only with the `drupal-themes` feature.
    #[cfg(feature = "drupal-themes")]
    pub(crate) legacy: Option<Arc<crate::legacy_theme::LegacyAssets>>,
    pub(crate) routes: Arc<RouteProvider>,
    /// Single-directory components of the enabled modules and installed
    /// themes, negotiated for this theme.
    pub(crate) components: Arc<rupal_theme::component::ComponentRegistry>,
    /// Icon packs of the enabled modules and installed themes.
    pub(crate) icons: Arc<rupal_theme::icon::IconPackManager>,
    /// The templates of a Rupal theme: the page
    /// renders with them and with the theme's own assets only.
    pub(crate) rupal_templates: Option<Arc<Templates>>,
}

/// The boot error of a site whose theme `theme` is not a Rupal theme, in a
/// build without the `drupal-themes` feature: Rupal
/// renders only its own themes; the owner moves the site to them.
#[must_use]
pub fn drupal_theme_error(theme: &str) -> PageError {
    PageError::Setup(format!(
        "the theme {theme} is not a Rupal theme: this build of Rupal renders only Rupal's \
         themes. Move the site to Rupal's themes: `rupal theme:enable \
         rupal_front --default` and `rupal theme:enable rupal_admin --admin` (a site imported \
         from PHP: `rupal import:php-site` maps its themes), or use a \
         build with the `drupal-themes` feature"
    ))
}

/// The Twig files of the active theme of a Drupal theme's site
/// (`drupal_find_theme_templates()` input); none for a Rupal theme and
/// without the `drupal-themes` feature.
fn legacy_templates(input: &PageSiteInput, theme_path: &str) -> Vec<rupal_theme::TemplateFile> {
    #[cfg(feature = "drupal-themes")]
    if rupal_template::theme(&input.theme).is_none() {
        return rupal_theme::discover_templates(&input.site_root, theme_path);
    }
    let _ = (input, theme_path);
    Vec::new()
}

/// The path of an extension relative to the Drupal root
/// (`core/modules/node`): PHP's `Extension::getPath()` of the declared
/// extension.
pub fn extension_path(name: &str) -> Option<String> {
    rupal_extension::path(name)
}

impl PageSite {
    /// The JSON body of an AJAX response after
    /// `AjaxResponseAttachmentsProcessor::processAttachments()` with the
    /// request's `ajax_page_state`.
    ///
    /// # Errors
    ///
    /// Asset resolution errors.
    pub fn ajax_body(
        &self,
        ctx: &crate::PageContext,
        response: rupal_render::ajax::AjaxResponse,
        query: &rupal_php_compat::PhpArray,
        post: &rupal_php_compat::PhpArray,
    ) -> Result<String, crate::PageError> {
        // A Rupal theme loads no library through AJAX responses: its client
        // is on the page.
        #[cfg(feature = "drupal-themes")]
        if let Some(legacy) = &self.legacy {
            let mut response = response;
            let loaded = crate::ajax::already_loaded_libraries(query, post);
            legacy
                .ajax_assets(ctx)
                .build_attachments_commands(&mut response, &loaded)?;
            return Ok(crate::ajax::encode(&response));
        }
        #[cfg(not(feature = "drupal-themes"))]
        let _ = (ctx, query, post);
        Ok(crate::ajax::encode(&response))
    }

    /// Builds the theme registry and the library discovery of the theme.
    ///
    /// # Errors
    ///
    /// [`PageError::Setup`] when the theme is unknown, its info file cannot
    /// be read, or an extension has two theme registrations. Without the
    /// `drupal-themes` feature a theme that is not a Rupal theme is a
    /// [`PageError::Setup`] that tells the owner how to move the site to
    /// Rupal's themes ([`drupal_theme_error`]).
    pub fn boot(input: PageSiteInput) -> Result<Self, PageError> {
        // A Rupal theme: declared in Rust, rendered
        // with its own Jinja2 templates and assets; nothing of it is read
        // from the site_root.
        let rupal_theme = rupal_template::theme(&input.theme);
        let (theme_path, info, regions) = match rupal_theme {
            Some(def) => (
                String::new(),
                None,
                def.regions.iter().map(|(k, _)| (*k).to_owned()).collect(),
            ),
            #[cfg(feature = "drupal-themes")]
            None => {
                let (path, info, regions) = crate::legacy_theme::theme_info(&input.theme)?;
                (path, Some(info), regions)
            }
            #[cfg(not(feature = "drupal-themes"))]
            None => return Err(drupal_theme_error(&input.theme)),
        };
        #[cfg(not(feature = "drupal-themes"))]
        let _: &Option<()> = &info;
        // With the theme override directory of `RUPAL_THEME_DIR`.
        let rupal_templates = Templates::new(&input.theme).map(Arc::new);

        // Registry inputs: the hook_theme() registrations of the enabled
        // modules and the theme, templates by
        // discovery. The engine is `twig` (core themes have no other).
        let mut extension_paths = HashMap::new();
        for m in &input.modules {
            extension_paths.insert(m.name.clone(), m.path.clone());
        }
        if rupal_theme.is_none() {
            extension_paths.insert(input.theme.clone(), theme_path.clone());
        }
        let registry_input = RegistrySources {
            modules: input
                .modules
                .iter()
                .map(|m| ExtensionPath {
                    name: m.name.clone(),
                    path: m.path.clone(),
                })
                .collect(),
            engine: Some("twig".to_owned()),
            base_themes: Vec::new(),
            theme: Some(ThemeSource {
                name: input.theme.clone(),
                path: theme_path.clone(),
                templates: legacy_templates(&input, &theme_path),
            }),
        }
        .input()
        .map_err(|e| PageError::Setup(e.to_string()))?;
        let registry = Registry::build(&registry_input);

        // SDC and icon packs: modules in module order,
        // then the installed themes.
        let module_paths: Vec<(String, String)> = input
            .modules
            .iter()
            .map(|m| (m.name.clone(), m.path.clone()))
            .collect();
        let theme_paths: Vec<(String, String)> = input
            .installed_themes
            .iter()
            .filter_map(|t| Some((t.clone(), extension_path(t)?)))
            .collect();
        // The components and icon files of a Drupal theme's site are files
        // of the Drupal root (the legacy path); a Rupal theme has none.
        #[cfg(feature = "drupal-themes")]
        let (components, icons) = if info.is_some() {
            (
                rupal_theme::component::ComponentRegistry::discover(
                    &input.site_root,
                    &module_paths,
                    &theme_paths,
                ),
                rupal_theme::icon::IconPackManager::discover(
                    &input.site_root,
                    &module_paths,
                    &theme_paths,
                ),
            )
        } else {
            (
                rupal_theme::component::ComponentRegistry::default(),
                rupal_theme::icon::IconPackManager::declared(&module_paths, &theme_paths),
            )
        };
        #[cfg(not(feature = "drupal-themes"))]
        let (components, icons) = (
            rupal_theme::component::ComponentRegistry::default(),
            rupal_theme::icon::IconPackManager::declared(&module_paths, &theme_paths),
        );
        let sdc = Arc::new(components.with_active_theme(&input.theme, &[]));
        let icons = Arc::new(icons);
        // Drupal's library discovery: a Drupal theme only.
        #[cfg(feature = "drupal-themes")]
        let legacy = info
            .as_ref()
            .map(|info| Arc::new(crate::legacy_theme::LegacyAssets::boot(&input, info)));
        Ok(Self {
            site_root: input.site_root,
            theme: ActiveTheme {
                name: input.theme,
                path: theme_path,
                regions,
            },
            registry,
            extension_paths,
            modules: input.modules.into_iter().map(|m| m.name).collect(),
            installed_themes: input.installed_themes,
            #[cfg(feature = "drupal-themes")]
            legacy,
            routes: input.routes,
            components: sdc,
            icons,
            rupal_templates,
        })
    }

    /// The site root ([`PageSiteInput::site_root`]).
    pub fn site_root(&self) -> &std::path::Path {
        &self.site_root
    }

    /// The active theme.
    pub fn theme(&self) -> &ActiveTheme {
        &self.theme
    }

    /// The templates of the active theme when it is a Rupal theme.
    pub fn rupal_templates(&self) -> Option<&Arc<Templates>> {
        self.rupal_templates.as_ref()
    }

    /// The routes (URL generation).
    pub fn routes(&self) -> Arc<RouteProvider> {
        Arc::clone(&self.routes)
    }

    /// The installed themes (`core.extension`).
    pub fn installed_themes(&self) -> &[String] {
        &self.installed_themes
    }

    /// The `libraries` of the active theme (`ActiveTheme::getLibraries()`;
    /// none in a Rupal theme).
    pub fn theme_libraries(&self) -> &[String] {
        #[cfg(feature = "drupal-themes")]
        if let Some(l) = &self.legacy {
            return l.theme_libraries.as_slice();
        }
        &[]
    }

    /// `CssAssetController::deliver()` / `JsAssetController::deliver()`:
    /// the aggregate for `file_name` and the
    /// request's query arguments, built in memory. `None` when the `theme`
    /// argument is not the theme of this site (Rupal builds the library
    /// discovery of one theme).
    ///
    /// # Errors
    ///
    /// [`PageError::Asset`] of the resolver.
    #[cfg(feature = "drupal-themes")]
    pub fn deliver_aggregate(
        &self,
        kind: rupal_asset::AggregateKind,
        file_name: &str,
        query: &rupal_php_compat::PhpArray,
        hash_salt: &str,
        assets_url: &str,
    ) -> Result<Option<rupal_asset::Delivery>, PageError> {
        if let Some(theme) = query.get("theme")
            && theme.as_str() != Some(self.theme.name.as_str())
        {
            return Ok(None);
        }
        // A Rupal theme has no Drupal aggregates (its own: `/rupal/assets/`).
        let Some(legacy) = &self.legacy else {
            return Ok(None);
        };
        Ok(Some(legacy.deliver_aggregate(
            &self.theme.name,
            kind,
            file_name,
            query,
            hash_salt,
            assets_url,
        )?))
    }
}
