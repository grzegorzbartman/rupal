//! `config` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/config`.

use crate::Val::{Null, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "config",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/config"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("ConfigHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Configuration Manager")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows importing and exporting configuration changes."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("config.sync")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "config.sync",
        path: "/admin/config/development/configuration",
        defaults: &[
            ("_form", Str(r"\Drupal\config\Form\ConfigSync")),
            ("_title", Str("Synchronize")),
        ],
        requirements: &[("_permission", "synchronize configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.diff",
        path: "/admin/config/development/configuration/sync/diff/{source_name}/{target_name}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\config\Controller\ConfigController::diff"),
            ),
            ("target_name", Null),
        ],
        requirements: &[("_permission", "synchronize configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.diff_collection",
        path: "/admin/config/development/configuration/sync/diff_collection/{collection}/{source_name}/{target_name}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\config\Controller\ConfigController::diff"),
            ),
            ("target_name", Null),
        ],
        requirements: &[("_permission", "synchronize configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.export_download",
        path: "/admin/config/development/configuration/full/export-download",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\config\Controller\ConfigController::downloadExport"),
        )],
        requirements: &[("_permission", "export configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.export_full",
        path: "/admin/config/development/configuration/full/export",
        defaults: &[
            ("_form", Str(r"\Drupal\config\Form\ConfigExportForm")),
            ("_title", Str("Export")),
        ],
        requirements: &[("_permission", "export configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.import_full",
        path: "/admin/config/development/configuration/full/import",
        defaults: &[
            ("_form", Str(r"\Drupal\config\Form\ConfigImportForm")),
            ("_title", Str("Import")),
        ],
        requirements: &[("_permission", "import configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.import_single",
        path: "/admin/config/development/configuration/single/import",
        defaults: &[
            ("_title", Str("Single import")),
            ("_form", Str(r"\Drupal\config\Form\ConfigSingleImportForm")),
        ],
        requirements: &[("_permission", "import configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config.export_single",
        path: "/admin/config/development/configuration/single/export/{config_type}/{config_name}",
        defaults: &[
            ("_title", Str("Single export")),
            ("_form", Str(r"\Drupal\config\Form\ConfigSingleExportForm")),
            ("config_type", Str("")),
            ("config_name", Str("")),
        ],
        requirements: &[("_permission", "export configuration")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "synchronize configuration",
        title: "Synchronize configuration",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "export configuration",
        title: "Export configuration",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "import configuration",
        title: "Import configuration",
        description: None,
        restrict_access: true,
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "config.sync",
    def: &[
        ("title", Str("Configuration synchronization")),
        ("description", Str("Import and export your configuration.")),
        ("route_name", Str("config.sync")),
        ("parent", Str("system.admin_config_development")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "config.sync",
        def: &[
            ("route_name", Str("config.sync")),
            ("base_route", Str("config.sync")),
            ("title", Str("Synchronize")),
        ],
    },
    Definition {
        id: "config.import",
        def: &[
            ("route_name", Str("config.import_full")),
            ("title", Str("Import")),
            ("base_route", Str("config.sync")),
        ],
    },
    Definition {
        id: "config.export",
        def: &[
            ("route_name", Str("config.export_full")),
            ("title", Str("Export")),
            ("base_route", Str("config.sync")),
        ],
    },
    Definition {
        id: "config.export_full",
        def: &[
            ("route_name", Str("config.export_full")),
            ("title", Str("Full archive")),
            ("parent_id", Str("config.export")),
        ],
    },
    Definition {
        id: "config.import_full",
        def: &[
            ("route_name", Str("config.import_full")),
            ("title", Str("Full archive")),
            ("parent_id", Str("config.import")),
        ],
    },
    Definition {
        id: "config.export_single",
        def: &[
            ("route_name", Str("config.export_single")),
            ("title", Str("Single item")),
            ("parent_id", Str("config.export")),
        ],
    },
    Definition {
        id: "config.import_single",
        def: &[
            ("route_name", Str("config.import_single")),
            ("title", Str("Single item")),
            ("parent_id", Str("config.import")),
        ],
    },
];
