//! `content_translation` (Drupal core),
//! `docs/guides/modules/content_translation.md`.
//!
//! - [`routes_alter`]: the routes of `ContentTranslationRouteSubscriber` for
//!   the supported entity types: `entity.<type>.content_translation_overview`
//!   (`<canonical path>/translations`), `_add` (`/add/{source}/{target}`),
//!   `_edit` (`/edit/{language}`) and `_delete` (`/delete/{language}`). Their
//!   access checks are in rupal-http (`content_translation.rs`, nodes).
//! - [`OverviewController`]: `ContentTranslationController::overview()` for
//!   nodes. The add and edit forms of node translations are the node forms
//!   (`rupal-module-node` `translation.rs`, `NodeTranslationHandler`).
//! - [`content_settings`]: the translation settings of the content language
//!   settings page (`ContentTranslationFormLanguageHooks`).
//! - [`page_attachments`]: the hreflang `<link rel="alternate">` tags of
//!   `pageAttachments()` for the node of the page.
//! - The metadata fields (`content_translation_source`, `_outdated`, ...)
//!   are base fields of rupal-entity (`translation.rs`); the "Translate"
//!   tabs and the menu link title are in rupal-menu.
//!
//! Not ported: the field synchronizer (`translation_sync` of image fields),
//! language fallback alters, the contextual links deriver, pending revisions
//! (content_moderation), entity types other than node in the overview.

rupal_hook::module!("content_translation");

pub mod content_settings;
pub mod overview;
mod overview_other;
pub mod translation_forms;

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{Route, RouteDefinition, RouteName};

/// The supported entity types of core (translatable, with a canonical link
/// template, no `content_translation_ui_skip`), in entity type ID order,
/// and `load_latest_revision` of their entity parameter (revisionable
/// types). Recorded with `ContentTranslationManager::getSupportedEntityTypes()`
/// on the umami reference site.
const SUPPORTED: [(&str, bool); 7] = [
    ("block_content", true),
    ("comment", false),
    ("media", true),
    ("menu_link_content", false),
    ("node", true),
    ("taxonomy_term", true),
    ("user", false),
];

const OVERVIEW: &str =
    "\\Drupal\\content_translation\\Controller\\ContentTranslationController::overview";

/// One translation route of an entity type: path suffix, route name suffix,
/// controller default key and value, `_title`, requirements, language
/// parameters.
struct TranslationRoute {
    suffix: &'static str,
    name: &'static str,
    controller: (&'static str, &'static str),
    title: &'static str,
    defaults: &'static [&'static str],
    view_access: bool,
    manage: &'static str,
}

const MANAGE_ROUTES: [TranslationRoute; 3] = [
    TranslationRoute {
        suffix: "/translations/add/{source}/{target}",
        name: "content_translation_add",
        controller: (
            "_controller",
            "\\Drupal\\content_translation\\Controller\\ContentTranslationController::add",
        ),
        title: "Add",
        defaults: &["source", "target"],
        view_access: true,
        manage: "create",
    },
    TranslationRoute {
        suffix: "/translations/edit/{language}",
        name: "content_translation_edit",
        controller: (
            "_controller",
            "\\Drupal\\content_translation\\Controller\\ContentTranslationController::edit",
        ),
        title: "Edit",
        defaults: &["language"],
        view_access: false,
        manage: "update",
    },
    TranslationRoute {
        suffix: "/translations/delete/{language}",
        name: "content_translation_delete",
        controller: ("_entity_form", ".content_translation_deletion"),
        title: "Delete",
        defaults: &["language"],
        view_access: false,
        manage: "delete",
    },
];

/// `ContentTranslationRouteSubscriber::alterRoutes()`: the overview, add,
/// edit and delete routes of each supported entity type whose canonical
/// route exists.
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    for (entity_type, latest_revision) in SUPPORTED {
        let Some(canonical) = args
            .collection
            .get(&format!("entity.{entity_type}.canonical"))
        else {
            continue;
        };
        let base = canonical.path().to_owned();
        for r in &MANAGE_ROUTES {
            let mut defaults = PhpArray::new();
            let controller = if r.controller.0 == "_entity_form" {
                format!("{entity_type}{}", r.controller.1)
            } else {
                r.controller.1.to_owned()
            };
            defaults.insert(r.controller.0, Value::str(&controller));
            for d in r.defaults {
                defaults.insert(*d, Value::Null);
            }
            defaults.insert("_title", Value::str(r.title));
            defaults.insert("entity_type_id", Value::str(entity_type));
            let mut parameters = PhpArray::new();
            for d in r.defaults {
                let mut p = PhpArray::new();
                p.insert("type", Value::str("language"));
                parameters.insert(*d, Value::Array(p));
            }
            let mut param = PhpArray::new();
            param.insert("type", Value::str(&format!("entity:{entity_type}")));
            param.insert("load_latest_revision", Value::Bool(latest_revision));
            parameters.insert(entity_type, Value::Array(param));
            let mut options = PhpArray::new();
            options.insert("parameters", Value::Array(parameters));
            options.insert("_admin_route", Value::Bool(true));
            let mut requirements = Vec::new();
            if r.view_access {
                requirements.push(("_entity_access".to_owned(), format!("{entity_type}.view")));
            }
            requirements.push((
                "_access_content_translation_manage".to_owned(),
                r.manage.to_owned(),
            ));
            let Ok(route) = Route::new(RouteDefinition {
                path: format!("{base}{}", r.suffix),
                defaults,
                requirements,
                options,
                ..RouteDefinition::default()
            }) else {
                continue;
            };
            args.collection.add(
                RouteName::new(format!("entity.{entity_type}.{}", r.name)),
                route,
            );
        }
    }
    for (entity_type, latest_revision) in SUPPORTED {
        let Some(canonical) = args
            .collection
            .get(&format!("entity.{entity_type}.canonical"))
        else {
            continue;
        };
        let path = format!("{}/translations", canonical.path());
        let mut defaults = PhpArray::new();
        defaults.insert("_controller", Value::str(OVERVIEW));
        defaults.insert("entity_type_id", Value::str(entity_type));
        let mut param = PhpArray::new();
        param.insert("type", Value::str(&format!("entity:{entity_type}")));
        param.insert("load_latest_revision", Value::Bool(latest_revision));
        let mut parameters = PhpArray::new();
        parameters.insert(entity_type, Value::Array(param));
        let mut options = PhpArray::new();
        options.insert("parameters", Value::Array(parameters));
        options.insert("_admin_route", Value::Bool(true));
        let Ok(route) = Route::new(RouteDefinition {
            path,
            defaults,
            requirements: vec![
                ("_entity_access".to_owned(), format!("{entity_type}.view")),
                (
                    "_access_content_translation_overview".to_owned(),
                    entity_type.to_owned(),
                ),
            ],
            options,
            ..RouteDefinition::default()
        }) else {
            continue;
        };
        args.collection.add(
            RouteName::new(format!("entity.{entity_type}.content_translation_overview")),
            route,
        );
    }
}

/// The routed node object's translations property (rupal-module-node's
/// `view::TRANSLATIONS_PROP`).
const TRANSLATIONS_PROP: &str = rupal_module_node::view::TRANSLATIONS_PROP;

/// `ContentTranslationHooks::pageAttachments()` for nodes: a `rel=alternate`
/// link for each translation the user may view (published with `access
/// content`, or `bypass node access`), in language list order: the
/// canonical URL in that language, or `<front>` on the front page.
///
/// Taxonomy terms (the term page that the `taxonomy_term` view takes over
/// routes the term with its translations): the same links
/// with term access (published with `access content`, or `administer
/// taxonomy`).
#[rupal_hook::hook(rupal_page::hooks::PageAttachments)]
pub fn page_attachments(args: &mut rupal_page::hooks::PageAttachmentsArgs<'_>) {
    let ctx = args.ctx;
    // (parameter, ID property, canonical path prefix, bypass permission,
    // cache tag prefix)
    const ENTITIES: [(&str, &str, &str, &str, &str); 2] = [
        ("node", "nid", "/node/", "bypass node access", "node:"),
        (
            "taxonomy_term",
            "tid",
            "/taxonomy/term/",
            "administer taxonomy",
            "taxonomy_term:",
        ),
    ];
    let Some((entity, (_, id_prop, prefix, bypass_permission, tag_prefix))) =
        ENTITIES.iter().find_map(
            |e| match ctx.request.parameters.iter().find(|(k, _)| k == e.0) {
                Some((_, Value::Object(o))) => Some((o, e)),
                _ => None,
            },
        )
    else {
        return;
    };
    let Some(Value::Array(translations)) = entity.prop(TRANSLATIONS_PROP) else {
        return;
    };
    let nid = entity
        .prop(id_prop)
        .map(rupal_page::context::php_text)
        .unwrap_or_default();
    // LanguageManager::getLanguages(): by weight, then by label.
    let mut languages: Vec<(i64, String, String, i64)> = translations
        .iter()
        .map(|(k, status)| {
            let langcode = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let name = format!("language.entity.{langcode}");
            let weight = ctx
                .config
                .string(&name, &["weight"])
                .and_then(|w| w.parse().ok())
                .unwrap_or(0);
            let label = ctx.config.string(&name, &["label"]).unwrap_or_default();
            let status = rupal_page::context::php_text(status).parse().unwrap_or(0);
            (weight, label, langcode, status)
        })
        .collect();
    languages.sort();
    let host = if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    };
    let bypass = ctx.account.has_permission(bypass_permission);
    let view = ctx.account.has_permission("access content");
    for (_, _, langcode, status) in languages {
        if !(bypass || (view && status == 1)) {
            continue;
        }
        let path = if ctx.request.is_front {
            ctx.request.language.path_in_language("/", &langcode)
        } else {
            ctx.request
                .language
                .path_in_language(&format!("{prefix}{nid}"), &langcode)
        };
        let mut link = PhpArray::new();
        link.insert("rel", Value::str("alternate"));
        link.insert("hreflang", Value::str(&langcode));
        // UrlGenerator: `rawurlencode()` with the slashes kept.
        let path = rupal_component::php::rawurlencode(path.as_bytes()).replace("%2F", "/");
        link.insert("href", Value::str(&format!("http://{host}{path}")));
        let mut item = PhpArray::new();
        item.push(Value::Array(link));
        args.push("html_head_link", Value::Array(item));
    }
    // The cacheability of the access results.
    if !args.cache_contexts.iter().any(|c| c == "user.permissions") {
        args.cache_contexts.push("user.permissions".into());
    }
    let tag = format!("{tag_prefix}{nid}");
    if !args.cache_tags.contains(&tag) {
        args.cache_tags.push(tag);
    }
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;

/// `ContentTranslationEnableTranslationPerBundle::configElementSubmit()`:
/// the translation of a bundle is turned on or off.
fn content_settings_need_router_rebuild(
    _: &str,
    old: Option<&rupal_php_compat::Value>,
    new: Option<&rupal_php_compat::Value>,
) -> bool {
    rupal_page::hooks::RouterRebuildConfig::is_changed(
        "third_party_settings.content_translation.enabled",
        old,
        new,
    )
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "content_translation",
        prefixes: &["language.content_settings."],
        needs: content_settings_need_router_rebuild,
    }
}
