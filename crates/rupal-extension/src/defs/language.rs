//! `language` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/language`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "language",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/language"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("LanguageHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Language")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to configure available languages."),
    ),
    ("package", Str("Multilingual")),
    ("version", Str("VERSION")),
    ("configure", Str("entity.configurable_language.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "language.negotiation_url",
        path: "/admin/config/regional/language/detection/url",
        defaults: &[
            ("_form", Str(r"\Drupal\language\Form\NegotiationUrlForm")),
            ("_title", Str("URL language detection configuration")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.negotiation_session",
        path: "/admin/config/regional/language/detection/session",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\language\Form\NegotiationSessionForm"),
            ),
            ("_title", Str("Session language detection configuration")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.negotiation_selected",
        path: "/admin/config/regional/language/detection/selected",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\language\Form\NegotiationSelectedForm"),
            ),
            ("_title", Str("Selected language configuration")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.add",
        path: "/admin/config/regional/language/add",
        defaults: &[
            ("_entity_form", Str("configurable_language.add")),
            ("_title", Str("Add language")),
        ],
        requirements: &[("_entity_create_access", "configurable_language")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.configurable_language.edit_form",
        path: "/admin/config/regional/language/edit/{configurable_language}",
        defaults: &[
            ("_entity_form", Str("configurable_language.edit")),
            ("_title", Str("Edit language")),
        ],
        requirements: &[("_entity_access", "configurable_language.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.configurable_language.collection",
        path: "/admin/config/regional/language",
        defaults: &[
            ("_entity_list", Str("configurable_language")),
            ("_title", Str("Languages")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.configurable_language.delete_form",
        path: "/admin/config/regional/language/delete/{configurable_language}",
        defaults: &[
            ("_entity_form", Str("configurable_language.delete")),
            ("_title", Str("Delete language")),
        ],
        requirements: &[("_entity_access", "configurable_language.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.negotiation",
        path: "/admin/config/regional/language/detection",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\language\Form\NegotiationConfigureForm"),
            ),
            ("_title", Str("Detection and selection")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.negotiation_browser",
        path: "/admin/config/regional/language/detection/browser",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\language\Form\NegotiationBrowserForm"),
            ),
            ("_title", Str("Browser language detection configuration")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.negotiation_browser_delete",
        path: "/admin/config/regional/language/detection/browser/delete/{browser_langcode}",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\language\Form\NegotiationBrowserDeleteForm"),
            ),
            ("_title", Str("Delete")),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
    Route {
        name: "language.content_settings_page",
        path: "/admin/config/regional/content-language",
        defaults: &[
            (
                "_title_callback",
                Str(r"\Drupal\language\Form\ContentLanguageSettingsForm::getTitle"),
            ),
            (
                "_form",
                Str(r"\Drupal\language\Form\ContentLanguageSettingsForm"),
            ),
        ],
        requirements: &[("_permission", "administer languages")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer languages",
    title: "Administer languages",
    description: None,
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "entity.configurable_language.collection",
        def: &[
            ("title", Str("Languages")),
            (
                "description",
                Str("Configure languages for content, interface, and configuration."),
            ),
            ("route_name", Str("entity.configurable_language.collection")),
            ("parent", Str("system.admin_config_regional")),
        ],
    },
    Definition {
        id: "language.content_settings_page",
        def: &[
            ("title", Str("Content language")),
            (
                "description",
                Str("Configure language support for content."),
            ),
            ("route_name", Str("language.content_settings_page")),
            ("parent", Str("system.admin_config_regional")),
            ("weight", Int(10)),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.configurable_language.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.configurable_language.collection")),
            ("base_route", Str("entity.configurable_language.collection")),
        ],
    },
    Definition {
        id: "language.negotiation",
        def: &[
            ("title", Str("Detection and selection")),
            ("route_name", Str("language.negotiation")),
            ("base_route", Str("entity.configurable_language.collection")),
        ],
    },
    Definition {
        id: "entity.configurable_language.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.configurable_language.edit_form")),
            ("base_route", Str("entity.configurable_language.edit_form")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "language_add_local_action",
    def: &[
        ("route_name", Str("language.add")),
        ("title", Str("Add language")),
        (
            "appears_on",
            List(&[Str("entity.configurable_language.collection")]),
        ),
    ],
}];
