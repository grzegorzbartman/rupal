//! `update` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/update`.

use crate::Val::{Int, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "update",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/update"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("UpdateHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Update Status")),
    ("type", Str("module")),
    (
        "description",
        Str("Checks for updates and can notify users if there are new releases available."),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("configure", Str("update.settings")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "update.settings",
        path: "/admin/reports/updates/settings",
        defaults: &[
            ("_form", Str(r"\Drupal\update\UpdateSettingsForm")),
            ("_title", Str("Update Status settings")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "update.status",
        path: "/admin/reports/updates",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\update\Controller\UpdateController::updateStatus"),
            ),
            ("_title", Str("Available updates")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "update.manual_status",
        path: "/admin/reports/updates/check",
        defaults: &[
            ("_title", Str("Manual update check")),
            (
                "_controller",
                Str(r"\Drupal\update\Controller\UpdateController::updateStatusManually"),
            ),
        ],
        requirements: &[
            ("_permission", "administer site configuration"),
            ("_csrf_token", "TRUE"),
        ],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "view update notifications",
    title: "View software update notifications",
    description: Some(
        "Ensure that site administrators have this permission so that security updates are applied promptly.",
    ),
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "update.status",
    def: &[
        ("title", Str("Available updates")),
        (
            "description",
            Str(
                "Get a status report about available updates for your installed modules and themes.",
            ),
        ),
        ("route_name", Str("update.status")),
        ("parent", Str("system.admin_reports")),
        ("weight", Int(-50)),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "update.status",
        def: &[
            ("route_name", Str("update.status")),
            ("base_route", Str("system.admin_reports")),
            ("title", Str("List")),
        ],
    },
    Definition {
        id: "update.settings",
        def: &[
            ("route_name", Str("update.settings")),
            ("base_route", Str("system.admin_reports")),
            ("title", Str("Settings")),
            ("weight", Int(50)),
        ],
    },
];
