//! The menu system in requests (rupal-menu, `docs/guides/menu.md`): local
//! task and action definitions at boot, the `menu_tree` rows and the route
//! access of the current user per request.

use std::sync::Arc;

use rupal_menu::tasks::{
    LocalActionDefinition, LocalTaskManager, ThemeInfo, local_action_definitions,
    local_task_definitions,
};
use rupal_menu::tree::{
    ADMIN_BLOCK_REQUIREMENTS, LinkContext, admin_menu_block_access, link_route_name,
};
use rupal_menu::{Extension, MenuError, MenuTreeStorage, RouteAccessChecker};
use rupal_php_compat::PhpArray;
use rupal_routing::RouteProvider;
use rupal_session::{AccountInterface, UserSession};

use crate::access::{AccessInput, Permissions, RouteAccess, check_route};

/// The plugin definitions of the menu system (built at boot).
#[derive(Debug)]
pub(crate) struct MenuDefinitions {
    /// Local tasks.
    pub tasks: Arc<LocalTaskManager>,
    /// Local actions.
    pub actions: Arc<Vec<LocalActionDefinition>>,
    /// The installed themes that have a UI (`ThemeHandler::hasUi()`, for
    /// `_access_theme`).
    pub ui_themes: Arc<Vec<String>>,
}

/// The declared local tasks and actions of the enabled modules (and the
/// install profile).
pub(crate) fn boot_definitions(
    ext: &rupal_kernel::CoreExtension,
    default_theme: &str,
) -> Result<MenuDefinitions, MenuError> {
    let extensions: Vec<Extension> = ext
        .modules()
        .iter()
        .map(|(name, _)| Extension::declared(name))
        .collect();
    let themes: Vec<ThemeInfo> = ext
        .themes()
        .iter()
        .filter_map(|(name, _)| {
            // A Rupal theme is declared in its theme crate, not as an
            // extension; it has a UI (block layout tab, block library).
            if let Some(t) = rupal_template::theme(name) {
                return Some(ThemeInfo {
                    name: name.clone(),
                    label: t.label.to_owned(),
                    has_ui: true,
                });
            }
            let theme = rupal_extension::find(name)?;
            let hidden = theme
                .info_get("hidden")
                .is_some_and(|h| !rupal_render::markup::php_empty(&h.to_value()));
            Some(ThemeInfo {
                name: name.clone(),
                label: theme.label().to_owned(),
                has_ui: !hidden,
            })
        })
        .collect();
    let ui_themes = Arc::new(
        themes
            .iter()
            .filter(|t| t.has_ui)
            .map(|t| t.name.clone())
            .collect(),
    );
    Ok(MenuDefinitions {
        ui_themes,
        tasks: Arc::new(LocalTaskManager::new(local_task_definitions(
            &extensions,
            &themes,
            default_theme,
        )?)),
        actions: Arc::new(local_action_definitions(&extensions)?),
    })
}

/// `AccessManager::checkNamedRoute()` for the current user, with
/// `SystemAdminMenuBlockAccessCheck` on the `menu_tree` rows.
#[derive(Debug)]
pub(crate) struct MenuAccess {
    routes: Arc<RouteProvider>,
    account: UserSession,
    permissions: Permissions,
    storage: Arc<MenuTreeStorage>,
    custom: Vec<(String, crate::access::AccessResult)>,
    /// `user.settings:register` (`_access_user_register` of the
    /// `user.register` tab).
    user_register: Option<String>,
    /// `_entity_access` results computed before the page is rendered
    /// (the node of the route: `node`, nid, operation).
    entity_access: Vec<(String, String, String, crate::access::AccessResult)>,
    /// The content translation facts of the page's node and the content
    /// language (`_access_content_translation_manage`).
    content_translation: Option<(crate::content_translation::ManageFacts, String)>,
    /// Installed themes with a UI (`_access_theme`).
    ui_themes: Arc<Vec<String>>,
    /// Entity create access results computed before the page is rendered
    /// (`node` for `_entity_create_any_access`, `node:<bundle>`).
    create_access: Vec<(String, crate::access::AccessResult)>,
    /// The enabled entity view/form displays (`_field_ui_view_mode_access`
    /// of the view mode tabs; `None`: not loaded for this page).
    enabled_displays: Option<Vec<String>>,
    /// The config field storages of `_field_ui_field_reuse_access` (the
    /// "Re-use an existing field" action; `None`: not loaded).
    field_reuse: Option<Vec<crate::access::ReusableStorage>>,
}

/// The results of the ported `_custom_access` callables for this request
/// (`WelcomeController::access()`: state `standard.show_welcome`).
pub(crate) async fn custom_access(
    conn: &Arc<rupal_database::Connection>,
) -> Result<Vec<(String, crate::access::AccessResult)>, String> {
    let state = rupal_keyvalue::State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
        Arc::clone(conn),
        "state",
    )));
    let show = match state
        .get("standard.show_welcome")
        .await
        .map_err(|e| e.to_string())?
    {
        Some(serde_json::Value::Bool(b)) => b,
        Some(serde_json::Value::Number(n)) => n.as_i64().is_some_and(|i| i != 0),
        Some(serde_json::Value::String(s)) => !s.is_empty() && s != "0",
        _ => false,
    };
    Ok(vec![(
        crate::access::CUSTOM_ACCESS_CALLABLES[0].to_owned(),
        crate::access::AccessResult::allowed_if(show),
    )])
}

impl MenuAccess {
    pub(crate) fn new(
        routes: Arc<RouteProvider>,
        account: &UserSession,
        permissions: &Permissions,
        storage: Arc<MenuTreeStorage>,
        custom: Vec<(String, crate::access::AccessResult)>,
    ) -> Self {
        Self {
            routes,
            account: account.clone(),
            permissions: permissions.clone(),
            storage,
            custom,
            user_register: None,
            entity_access: Vec::new(),
            content_translation: None,
            ui_themes: Arc::new(Vec::new()),
            create_access: Vec::new(),
            enabled_displays: None,
            field_reuse: None,
        }
    }

    /// Sets the config field storages of `_field_ui_field_reuse_access`
    /// ([`crate::pipeline::reusable_field_storages`]).
    pub(crate) fn with_field_reuse(
        mut self,
        storages: Option<Vec<crate::access::ReusableStorage>>,
    ) -> Self {
        self.field_reuse = storages;
        self
    }

    /// Sets the enabled entity view/form displays
    /// ([`crate::pipeline::enabled_displays`]).
    pub(crate) fn with_enabled_displays(mut self, displays: Option<Vec<String>>) -> Self {
        self.enabled_displays = displays;
        self
    }

    /// Sets precomputed entity create access results (spec, result).
    pub(crate) fn with_create_access(
        mut self,
        results: Vec<(String, crate::access::AccessResult)>,
    ) -> Self {
        self.create_access = results;
        self
    }

    /// Sets the installed themes with a UI (`_access_theme`).
    pub(crate) fn with_ui_themes(mut self, themes: Arc<Vec<String>>) -> Self {
        self.ui_themes = themes;
        self
    }

    /// Sets the content translation facts of the page's node.
    pub(crate) fn with_content_translation(
        mut self,
        facts: Option<(crate::content_translation::ManageFacts, String)>,
    ) -> Self {
        self.content_translation = facts;
        self
    }

    /// Sets precomputed `_entity_access` results (entity type, ID, operation).
    pub(crate) fn with_entity_access(
        mut self,
        results: Vec<(String, String, String, crate::access::AccessResult)>,
    ) -> Self {
        self.entity_access = results;
        self
    }

    /// Sets `user.settings:register` for `_access_user_register` checks.
    pub(crate) fn with_user_register(mut self, register: Option<String>) -> Self {
        self.user_register = register;
        self
    }

    fn link_context(&self) -> LinkContext {
        LinkContext {
            authenticated: self.account.is_authenticated(),
        }
    }

    fn has_block_requirement(&self, route: &str) -> bool {
        self.routes.route_by_name(route).is_some_and(|e| {
            e.route
                .requirements()
                .iter()
                .any(|(k, _)| ADMIN_BLOCK_REQUIREMENTS.contains(&k.as_str()))
        })
    }

    /// The `SystemAdminMenuBlockAccessCheck` result of a route: TRUE
    /// allowed, FALSE neutral.
    pub(crate) fn admin_block(&self, route: &str, params: &PhpArray) -> Result<bool, MenuError> {
        let ctx = self.link_context();
        let has = |r: &str| self.has_block_requirement(r);
        let url_access = |l: &rupal_menu::MenuLinkDefinition| {
            self.check_named_route(&link_route_name(l, &ctx), &l.route_parameters)
        };
        Ok(
            admin_menu_block_access(&self.storage, route, params, &ctx, &has, &url_access)?
                .unwrap_or(false),
        )
    }
}

/// `<section_storage_type>:<section_storage>` of layout builder route
/// parameters (the key of the request's precomputed access): the path
/// parameters, else the storage of the layout pages' parameters with the
/// route's default type (`defaults` + `node_type`, `view_mode_name`:
/// `defaults:node.article.default`; `overrides` + `node`).
pub(crate) fn section_storage_key(kind: Option<&str>, params: &PhpArray) -> Option<String> {
    let text = |k: &str| {
        params
            .get(k)
            .map(crate::access::php_text)
            .filter(|s| !s.is_empty())
    };
    let kind = text("section_storage_type").or_else(|| kind.map(str::to_owned))?;
    let storage = match text("section_storage") {
        Some(s) => s,
        None => match kind.as_str() {
            "overrides" => format!("node.{}", text("node")?),
            "defaults" => format!("node.{}.{}", text("node_type")?, text("view_mode_name")?),
            _ => return None,
        },
    };
    Some(format!("{kind}:{storage}"))
}

impl RouteAccessChecker for MenuAccess {
    fn check_named_route(&self, route_name: &str, params: &PhpArray) -> Result<bool, MenuError> {
        let Some(entry) = self.routes.route_by_name(route_name) else {
            return Ok(false);
        };
        let admin_block_access = if self.has_block_requirement(route_name) {
            Some(self.admin_block(route_name, params)?)
        } else {
            None
        };
        let user_register = entry
            .route
            .requirement("_access_user_register")
            .map(|_| self.user_register.clone().unwrap_or_default());
        match check_route(
            &entry.route,
            &AccessInput {
                account: &self.account,
                permissions: &self.permissions,
                // AccessManager::checkNamedRoute() without a request skips the
                // checks that need the incoming request (`_csrf_token`).
                csrf_valid: entry.route.requirement("_csrf_token").map(|_| true),
                user_register,
                system_cron: None,
                update_free_access: false,
                entity_access: entry.route.requirement("_entity_access").and_then(|spec| {
                    let (entity_type, operation) = spec.split_once('.')?;
                    let id = params.get(entity_type).map(crate::access::php_text)?;
                    self.entity_access
                        .iter()
                        .find(|(t, i, o, _)| t == entity_type && *i == id && o == operation)
                        .map(|(_, _, _, r)| *r)
                        .or_else(|| {
                            // Menu links are not locked; menus: see
                            // pipeline::entity_access (the edit page's
                            // delete link reads `locked`).
                            let locked = entity_type == "menu"
                                && crate::access::LOCKED_MENUS.contains(&id.as_str());
                            crate::access::admin_permission_entity_access(
                                entity_type,
                                operation,
                                locked,
                                &self.permissions,
                            )
                        })
                }),
                entity_create_access: entry
                    .route
                    .requirement("_entity_create_any_access")
                    .or_else(|| entry.route.requirement("_entity_create_access"))
                    .and_then(|spec| {
                        // `node:{node_type}`: the bundle from the parameters.
                        let key = match spec.split_once(':') {
                            Some((t, b)) if b.starts_with('{') => {
                                let name = b.trim_matches(['{', '}']);
                                let bundle = params
                                    .get(name)
                                    .map(crate::access::php_text)
                                    .unwrap_or_default();
                                format!("{t}:{bundle}")
                            }
                            _ => spec.to_owned(),
                        };
                        self.create_access
                            .iter()
                            .find(|(s, _)| *s == key)
                            .map(|(_, r)| *r)
                            .or_else(|| {
                                crate::access::admin_permission_create_access(
                                    spec,
                                    &self.permissions,
                                )
                            })
                    }),
                theme_access: entry.route.requirement("_access_theme").map(|_| {
                    let theme = params
                        .get("theme")
                        .map(crate::access::php_text)
                        .unwrap_or_default();
                    crate::access::AccessResult::allowed_if(self.ui_themes.contains(&theme))
                }),
                // The links of a content block's own pages (its tabs): the
                // request's route access already required a reusable block.
                block_content_reusable: entry
                    .route
                    .requirement("_block_content_reusable")
                    .map(|_| crate::access::AccessResult::Allowed),
                admin_block_access,
                custom_access: &self.custom,
                layout_builder_access: section_storage_key(
                    entry
                        .route
                        .default("section_storage_type")
                        .and_then(rupal_php_compat::Value::as_str),
                    params,
                )
                .and_then(|key| {
                    self.entity_access
                        .iter()
                        .find(|(t, i, o, _)| {
                            t == "section_storage"
                                && *i == key
                                && o == crate::access::LAYOUT_BUILDER_OVERRIDES
                        })
                        .map(|(_, _, _, r)| *r)
                })
                .or_else(|| {
                    entry
                        .route
                        .default("entity_type_id")
                        .and_then(rupal_php_compat::Value::as_str)
                        .and_then(|entity_type| {
                            let id = params.get(entity_type).map(crate::access::php_text)?;
                            self.entity_access
                                .iter()
                                .find(|(t, i, o, _)| {
                                    t == entity_type
                                        && *i == id
                                        && o == crate::access::LAYOUT_BUILDER_OVERRIDES
                                })
                                .map(|(_, _, _, r)| *r)
                        })
                }),
                // WorkflowStateTransitionOperationsAccessCheck: the admin
                // permission of the workflow (`delete-state:*` also needs
                // the workflow's states: not computed).
                workflow_access: entry
                    .route
                    .requirement("_workflow_access")
                    .filter(|op| !op.starts_with("delete-state"))
                    .map(|_| {
                        crate::access::AccessResult::allowed_if(
                            self.permissions.has("administer workflows"),
                        )
                    }),
                content_moderation_latest_version: entry
                    .route
                    .requirement("_content_moderation_latest_version")
                    .and(entry.route.requirement("_entity_access"))
                    .and_then(|spec| {
                        let (entity_type, _) = spec.split_once('.')?;
                        let id = params.get(entity_type).map(crate::access::php_text)?;
                        self.entity_access
                            .iter()
                            .find(|(t, i, o, _)| {
                                t == entity_type && *i == id && o == crate::access::LATEST_VERSION
                            })
                            .map(|(_, _, _, r)| *r)
                    }),
                content_translation_access: if let Some(op) = entry
                    .route
                    .requirement("_access_content_translation_manage")
                {
                    // The page's node only (`entity_type_id` node).
                    self.content_translation
                        .as_ref()
                        .and_then(|(facts, langcode)| {
                            let nid = facts.nid.clone();
                            (entry
                                .route
                                .default("entity_type_id")
                                .and_then(rupal_php_compat::Value::as_str)
                                == Some("node")
                                && params.get("node").map(crate::access::php_text) == Some(nid))
                            .then(|| {
                                crate::content_translation::manage_access(
                                    facts,
                                    op,
                                    params,
                                    langcode,
                                    &self.permissions,
                                )
                            })
                        })
                } else {
                    entry
                        .route
                        .requirement("_access_content_translation_overview")
                        .and_then(|entity_type| {
                            let id = params.get(entity_type).map(crate::access::php_text)?;
                            self.entity_access
                                .iter()
                                .find(|(t, i, o, _)| {
                                    t == entity_type
                                        && *i == id
                                        && o == crate::content_translation::OVERVIEW
                                })
                                .map(|(_, _, _, r)| *r)
                        })
                },
                display_mode_enabled: self.enabled_displays.as_ref().and_then(|enabled| {
                    crate::access::display_mode_enabled(&entry.route, params, enabled)
                }),
                field_reuse_access: self.field_reuse.as_ref().and_then(|storages| {
                    crate::access::field_reuse_access(
                        &entry.route,
                        params,
                        storages,
                        &self.permissions,
                    )
                }),
            },
        ) {
            RouteAccess::Allowed => Ok(true),
            RouteAccess::Denied => Ok(false),
            RouteAccess::NotImplemented(keys) => Err(MenuError::NotImplemented(format!(
                "access of route {route_name}: {}",
                keys.join(", ")
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::{PhpArray, Value};

    fn core_extension(modules: &[&str], themes: &[&str]) -> rupal_kernel::CoreExtension {
        let list = |names: &[&str]| {
            let mut a = PhpArray::new();
            for n in names {
                a.insert(*n, Value::Int(0));
            }
            Value::Array(a)
        };
        let mut root = PhpArray::new();
        root.insert("module", list(modules));
        root.insert("theme", list(themes));
        rupal_kernel::CoreExtension::from_php(&Value::Array(root)).unwrap()
    }

    /// A Rupal theme is not an extension: before revision 6 it was
    /// left out of the theme list, so `_access_theme` denied its block
    /// library (`/admin/structure/block/library/rupal_front` answered 403).
    #[test]
    fn rupal_themes_have_a_ui() {
        let ext = core_extension(
            &["system", "user", "block"],
            &["rupal_base", "rupal_front", "rupal_admin"],
        );
        let defs = boot_definitions(&ext, "rupal_front").unwrap();
        for theme in ["rupal_front", "rupal_admin"] {
            assert!(
                defs.ui_themes.iter().any(|t| t == theme),
                "{theme} in {:?}",
                defs.ui_themes
            );
        }
    }
}
