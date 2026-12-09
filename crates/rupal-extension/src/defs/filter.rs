//! `filter` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/filter`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "filter",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/filter"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"Drupal\filter\FilterPermissions::permissions"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("FilterHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Filter")),
    ("type", Str("module")),
    (
        "description",
        Str("Filters text content in preparation for display."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("filter.admin_overview")),
    ("dependencies", List(&[Str("drupal:user")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "filter.admin_overview",
        path: "/admin/config/content/formats",
        defaults: &[
            ("_entity_list", Str("filter_format")),
            ("_title", Str("Text formats and editors")),
        ],
        requirements: &[("_permission", "administer filters")],
        ..Route::DEFAULT
    },
    Route {
        name: "filter.format_add",
        path: "/admin/config/content/formats/add",
        defaults: &[
            ("_entity_form", Str("filter_format.add")),
            ("_title", Str("Add text format")),
        ],
        requirements: &[("_entity_create_access", "filter_format")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.filter_format.edit_form",
        path: "/admin/config/content/formats/manage/{filter_format}",
        defaults: &[
            ("_entity_form", Str("filter_format.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\filter\Controller\FilterController::getLabel"),
            ),
        ],
        requirements: &[("_entity_access", "filter_format.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.filter_format.disable",
        path: "/admin/config/content/formats/manage/{filter_format}/disable",
        defaults: &[
            ("_entity_form", Str("filter_format.disable")),
            ("_title", Str("Disable text format")),
        ],
        requirements: &[("_entity_access", "filter_format.disable")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.filter_format.enable",
        path: "/admin/config/content/formats/manage/{filter_format}/enable",
        defaults: &[
            ("_entity_form", Str("filter_format.enable")),
            ("_title", Str("Enable text format")),
        ],
        requirements: &[("_entity_access", "filter_format.enable")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer filters",
    title: "Administer text formats and filters",
    description: Some("Define how text is handled by combining filters into text formats."),
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "filter.admin_overview",
    def: &[
        ("title", Str("Text formats")),
        ("parent", Str("system.admin_config_content")),
        (
            "description",
            Str(
                "Configure how content is filtered when displayed, including which HTML tags are rendered, and enable module-provided filters.",
            ),
        ),
        ("route_name", Str("filter.admin_overview")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.filter_format.edit_form_tab",
        def: &[
            ("route_name", Str("entity.filter_format.edit_form")),
            ("title", Str("Configure")),
            ("base_route", Str("entity.filter_format.edit_form")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "filter.admin_overview",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("filter.admin_overview")),
            ("base_route", Str("filter.admin_overview")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "filter_format_add_local_action",
    def: &[
        ("route_name", Str("filter.format_add")),
        ("title", Str("Add text format")),
        ("appears_on", List(&[Str("filter.admin_overview")])),
    ],
}];
