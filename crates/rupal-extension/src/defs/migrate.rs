//! `migrate` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/migrate`.

use crate::Val::{Int, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "migrate",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/migrate"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_cache_bins(&["migrate", "discovery_migration"])
.with_help(HelpHook::Class("MigrateHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Migrate")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a framework for migrating data to Drupal."),
    ),
    ("package", Str("Migration")),
    ("version", Str("VERSION")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "migrate.messages",
        path: "/admin/reports/migration-messages",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\migrate\Controller\MigrateMessageController::overview"),
            ),
            ("_title", Str("Migration messages")),
        ],
        requirements: &[("_permission", "view migration messages")],
        ..Route::DEFAULT
    },
    Route {
        name: "migrate.messages.detail",
        path: "/admin/reports/migration-messages/{migration_id}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\migrate\Controller\MigrateMessageController::details"),
            ),
            (
                "_title_callback",
                Str(r"\Drupal\migrate\Controller\MigrateMessageController::title"),
            ),
        ],
        requirements: &[("_permission", "view migration messages")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "view migration messages",
    title: "View migration messages",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "migrate.messages",
    def: &[
        ("title", Str("Migration messages")),
        ("parent", Str("system.admin_reports")),
        ("description", Str("View the migration messages.")),
        ("route_name", Str("migrate.messages")),
        ("weight", Int(0)),
    ],
}];
