//! `locale` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/locale`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "locale",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/locale"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("LocaleHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Interface Translation")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to translate interface text and to switch between interface languages."),
    ),
    ("configure", Str("locale.translate_page")),
    ("package", Str("Multilingual")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:language"), Str("drupal:file")]),
    ),
];

const ROUTES: &[Route] = &[
    Route {
        name: "locale.settings",
        path: "/admin/config/regional/translate/settings",
        defaults: &[
            ("_form", Str(r"\Drupal\locale\Form\LocaleSettingsForm")),
            ("_title", Str("Interface translation settings")),
        ],
        requirements: &[("_permission", "translate interface")],
        ..Route::DEFAULT
    },
    Route {
        name: "locale.check_translation",
        path: "/admin/reports/translations/check",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\locale\Controller\LocaleController::checkTranslation"),
        )],
        requirements: &[
            ("_permission", "translate interface"),
            ("_csrf_token", "TRUE"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "locale.translate_page",
        path: "/admin/config/regional/translate",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\locale\Controller\LocaleController::translatePage"),
            ),
            ("_title", Str("User interface translation")),
        ],
        requirements: &[("_permission", "translate interface")],
        ..Route::DEFAULT
    },
    Route {
        name: "locale.translate_import",
        path: "/admin/config/regional/translate/import",
        defaults: &[
            ("_form", Str(r"\Drupal\locale\Form\ImportForm")),
            ("_title", Str("Interface translation import")),
        ],
        requirements: &[("_permission", "translate interface")],
        ..Route::DEFAULT
    },
    Route {
        name: "locale.translate_export",
        path: "/admin/config/regional/translate/export",
        defaults: &[
            ("_form", Str(r"\Drupal\locale\Form\ExportForm")),
            ("_title", Str("Interface translation export")),
        ],
        requirements: &[("_permission", "translate interface")],
        ..Route::DEFAULT
    },
    Route {
        name: "locale.translate_status",
        path: "/admin/reports/translations",
        defaults: &[
            ("_form", Str(r"\Drupal\locale\Form\TranslationStatusForm")),
            ("_title", Str("Available translation updates")),
        ],
        requirements: &[("_permission", "translate interface")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "translate interface",
    title: "Translate interface text",
    description: Some(
        "Translate any interface text including configuration shipped with modules and themes.",
    ),
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "locale.translate_page",
        def: &[
            ("title", Str("User interface translation")),
            (
                "description",
                Str(
                    "Configure the import of translation files, and add or customize interface translations.",
                ),
            ),
            ("route_name", Str("locale.translate_page")),
            ("parent", Str("system.admin_config_regional")),
            ("weight", Int(15)),
        ],
    },
    Definition {
        id: "locale.translate_status",
        def: &[
            ("title", Str("Available translation updates")),
            ("route_name", Str("locale.translate_status")),
            (
                "description",
                Str(
                    "Get a status report about available interface translations for your installed modules and themes.",
                ),
            ),
            ("parent", Str("system.admin_reports")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "locale.translate_page",
        def: &[
            ("route_name", Str("locale.translate_page")),
            ("base_route", Str("locale.translate_page")),
            ("title", Str("Translate")),
        ],
    },
    Definition {
        id: "locale.translate_import",
        def: &[
            ("route_name", Str("locale.translate_import")),
            ("base_route", Str("locale.translate_page")),
            ("title", Str("Import")),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "locale.translate_export",
        def: &[
            ("route_name", Str("locale.translate_export")),
            ("base_route", Str("locale.translate_page")),
            ("title", Str("Export")),
            ("weight", Int(30)),
        ],
    },
    Definition {
        id: "locale.settings",
        def: &[
            ("route_name", Str("locale.settings")),
            ("base_route", Str("locale.translate_page")),
            ("title", Str("Settings")),
            ("weight", Int(100)),
        ],
    },
];
