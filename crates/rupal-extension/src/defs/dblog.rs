//! `dblog` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/dblog`.

use crate::Val::{Int, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "dblog",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/dblog"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("DblogHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Database Logging")),
    ("type", Str("module")),
    ("description", Str("Logs system events in the database.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("system.logging_settings")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "dblog.overview",
        path: "/admin/reports/dblog",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\dblog\Controller\DbLogController::overview"),
            ),
            ("_title", Str("Recent log messages")),
        ],
        requirements: &[("_permission", "access site reports")],
        ..Route::DEFAULT
    },
    Route {
        name: "dblog.confirm",
        path: "/admin/reports/dblog/confirm",
        defaults: &[
            ("_form", Str(r"\Drupal\dblog\Form\DblogClearLogConfirmForm")),
            ("_title", Str("Confirm delete recent log messages")),
        ],
        requirements: &[("_permission", "access site reports")],
        ..Route::DEFAULT
    },
    Route {
        name: "dblog.event",
        path: "/admin/reports/dblog/event/{event_id}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\dblog\Controller\DbLogController::eventDetails"),
            ),
            ("_title", Str("Details")),
        ],
        requirements: &[("_permission", "access site reports")],
        ..Route::DEFAULT
    },
    Route {
        name: "dblog.page_not_found",
        path: "/admin/reports/page-not-found",
        defaults: &[
            ("_title", Str("Top 'page not found' errors")),
            (
                "_controller",
                Str(r"\Drupal\dblog\Controller\DbLogController::topLogMessages"),
            ),
            ("type", Str("page not found")),
        ],
        requirements: &[("_permission", "access site reports")],
        ..Route::DEFAULT
    },
    Route {
        name: "dblog.access_denied",
        path: "/admin/reports/access-denied",
        defaults: &[
            ("_title", Str("Top 'access denied' errors")),
            (
                "_controller",
                Str(r"\Drupal\dblog\Controller\DbLogController::topLogMessages"),
            ),
            ("type", Str("access denied")),
        ],
        requirements: &[("_permission", "access site reports")],
        ..Route::DEFAULT
    },
    Route {
        name: "dblog.search",
        path: "/admin/reports/search",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\dblog\Controller\DbLogController::topLogMessages"),
            ),
            ("_title", Str("Top search phrases")),
            ("type", Str("search")),
        ],
        requirements: &[
            ("_module_dependencies", "search"),
            ("_permission", "access site reports"),
        ],
        ..Route::DEFAULT
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "dblog.overview",
        def: &[
            ("title", Str("Recent log messages")),
            ("parent", Str("system.admin_reports")),
            (
                "description",
                Str("View events that have recently been logged."),
            ),
            ("route_name", Str("dblog.overview")),
            ("weight", Int(-1)),
        ],
    },
    Definition {
        id: "dblog.page_not_found",
        def: &[
            ("title", Str("Top 'page not found' errors")),
            ("route_name", Str("dblog.page_not_found")),
            ("parent", Str("system.admin_reports")),
            ("description", Str("View 'page not found' errors (404s).")),
        ],
    },
    Definition {
        id: "dblog.access_denied",
        def: &[
            ("title", Str("Top 'access denied' errors")),
            ("route_name", Str("dblog.access_denied")),
            ("description", Str("View 'access denied' errors (403s).")),
            ("parent", Str("system.admin_reports")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "dblog.view_logs",
        def: &[
            ("title", Str("View")),
            ("route_name", Str("dblog.overview")),
            ("base_route", Str("dblog.overview")),
        ],
    },
    Definition {
        id: "dblog.clear_logs",
        def: &[
            ("title", Str("Delete")),
            ("route_name", Str("dblog.confirm")),
            ("base_route", Str("dblog.overview")),
        ],
    },
];
