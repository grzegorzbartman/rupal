//! `views_ui` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/views_ui`.

use crate::Val::{Bool, Int, List, Map, Null, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "views_ui",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/views_ui"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("ViewsUiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Views UI")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a user interface for creating and managing views."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("entity.view.collection")),
    ("dependencies", List(&[Str("drupal:views")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.view.collection",
        path: "/admin/structure/views",
        defaults: &[("_entity_list", Str("view")), ("_title", Str("Views"))],
        requirements: &[("_permission", "administer views")],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.add",
        path: "/admin/structure/views/add",
        defaults: &[
            ("_entity_form", Str("view.add")),
            ("_title", Str("Add view")),
        ],
        requirements: &[("_entity_create_access", "view")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.duplicate_form",
        path: "/admin/structure/views/view/{view}/duplicate",
        defaults: &[
            ("_entity_form", Str("view.duplicate")),
            ("_title", Str("Duplicate view")),
        ],
        requirements: &[("_entity_access", "view.duplicate")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.delete_form",
        path: "/admin/structure/views/view/{view}/delete",
        defaults: &[
            ("_entity_form", Str("view.delete")),
            ("_title", Str("Delete view")),
        ],
        requirements: &[("_entity_access", "view.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.preview_form",
        path: "/admin/structure/views/view/{view}/preview/{display_id}",
        defaults: &[("_entity_form", Str("view.preview")), ("display_id", Null)],
        requirements: &[("_permission", "administer views")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.break_lock_form",
        path: "/admin/structure/views/view/{view}/break-lock",
        defaults: &[
            ("_entity_form", Str("view.break_lock")),
            ("_title", Str("Break lock")),
        ],
        requirements: &[("_entity_access", "view.break-lock")],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_add_handler",
        path: "/admin/structure/views/{js}/add-handler/{view}/{display_id}/{type}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\AddHandler::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_edit_details",
        path: "/admin/structure/views/{js}/edit-details/{view}/{display_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\EditDetails::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_reorder_displays",
        path: "/admin/structure/views/{js}/reorder-displays/{view}/{display_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\ReorderDisplays::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_analyze",
        path: "/admin/structure/views/{js}/analyze/{view}/{display_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\Analyze::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_rearrange",
        path: "/admin/structure/views/{js}/rearrange/{view}/{display_id}/{type}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\Rearrange::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_rearrange_filter",
        path: "/admin/structure/views/{js}/rearrange-filter/{view}/{display_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\RearrangeFilter::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_display",
        path: "/admin/structure/views/{js}/display/{view}/{display_id}/{type}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\Display::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_handler",
        path: "/admin/structure/views/{js}/handler/{view}/{display_id}/{type}/{id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\ConfigHandler::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_handler_extra",
        path: "/admin/structure/views/{js}/handler-extra/{view}/{display_id}/{type}/{id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\views_ui\Form\Ajax\ConfigHandlerExtra::getForm"),
        )],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.form_handler_group",
        path: "/admin/structure/views/{js}/handler-group/{view}/{display_id}/{type}/{id}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\views_ui\Form\Ajax\ConfigHandlerGroup::getForm"),
            ),
            ("form_state", Null),
        ],
        requirements: &[("_entity_access", "view.update"), ("js", "nojs|ajax")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.reports_fields",
        path: "/admin/reports/fields/views-fields",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views_ui\Controller\ViewsUIController::reportFields"),
            ),
            ("_title", Str("Used in views")),
        ],
        requirements: &[("_permission", "administer views")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.reports_plugins",
        path: "/admin/reports/views-plugins",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views_ui\Controller\ViewsUIController::reportPlugins"),
            ),
            ("_title", Str("Views plugins")),
        ],
        requirements: &[("_permission", "administer views")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.enable",
        path: "/admin/structure/views/view/{view}/enable",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views_ui\Controller\ViewsUIController::ajaxOperation"),
            ),
            ("op", Str("enable")),
        ],
        requirements: &[("_entity_access", "view.enable"), ("_csrf_token", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.disable",
        path: "/admin/structure/views/view/{view}/disable",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views_ui\Controller\ViewsUIController::ajaxOperation"),
            ),
            ("op", Str("disable")),
        ],
        requirements: &[("_entity_access", "view.disable"), ("_csrf_token", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.autocomplete",
        path: "/admin/views/ajax/autocomplete/tag",
        defaults: &[(
            "_controller",
            Str(r"Drupal\views_ui\Controller\ViewsUIController::autocompleteTag"),
        )],
        requirements: &[("_permission", "administer views")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.edit_form",
        path: "/admin/structure/views/view/{view}",
        defaults: &[(
            "_controller",
            Str(r"Drupal\views_ui\Controller\ViewsUIController::edit"),
        )],
        requirements: &[("_entity_access", "view.update")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.view.edit_display_form",
        path: "/admin/structure/views/view/{view}/edit/{display_id}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\views_ui\Controller\ViewsUIController::edit"),
            ),
            ("display_id", Null),
        ],
        requirements: &[("_entity_access", "view.update")],
        options: &[(
            "parameters",
            Map(&[(
                "view",
                Map(&[("tempstore", Bool(true)), ("type", Str("entity:view"))]),
            )]),
        )],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.settings_basic",
        path: "/admin/structure/views/settings",
        defaults: &[
            ("_form", Str(r"Drupal\views_ui\Form\BasicSettingsForm")),
            ("_title", Str("Views settings")),
        ],
        requirements: &[("_permission", "administer views")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "views_ui.settings_advanced",
        path: "/admin/structure/views/settings/advanced",
        defaults: &[
            ("_form", Str(r"Drupal\views_ui\Form\AdvancedSettingsForm")),
            ("_title", Str("Advanced Views settings")),
        ],
        requirements: &[("_permission", "administer views")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer views",
    title: "Administer views",
    description: None,
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "entity.view.collection",
        def: &[
            ("title", Str("Views")),
            ("parent", Str("system.admin_structure")),
            ("description", Str("Manage customized lists of content.")),
            ("route_name", Str("entity.view.collection")),
        ],
    },
    Definition {
        id: "views_ui.reports_plugins",
        def: &[
            ("title", Str("Views plugins")),
            ("parent", Str("system.admin_reports")),
            ("description", Str("Overview of plugins used in all views.")),
            ("route_name", Str("views_ui.reports_plugins")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "views_ui.settings_tab",
        def: &[
            ("route_name", Str("views_ui.settings_basic")),
            ("title", Str("Settings")),
            ("base_route", Str("entity.view.collection")),
        ],
    },
    Definition {
        id: "views_ui.settings_basic_tab",
        def: &[
            ("route_name", Str("views_ui.settings_basic")),
            ("title", Str("Basic")),
            ("parent_id", Str("views_ui.settings_tab")),
        ],
    },
    Definition {
        id: "views_ui.settings_advanced_tab",
        def: &[
            ("route_name", Str("views_ui.settings_advanced")),
            ("title", Str("Advanced")),
            ("parent_id", Str("views_ui.settings_tab")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "views_ui.list_tab",
        def: &[
            ("route_name", Str("entity.view.collection")),
            ("title", Str("List")),
            ("base_route", Str("entity.view.collection")),
        ],
    },
    Definition {
        id: "views_ui.reports_fields",
        def: &[
            ("route_name", Str("views_ui.reports_fields")),
            ("title", Str("Used in views")),
            ("base_route", Str("entity.field_storage_config.collection")),
        ],
    },
    Definition {
        id: "entity.view.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.view.edit_form")),
            ("base_route", Str("entity.view.edit_form")),
        ],
    },
    Definition {
        id: "entity.view.edit_display_form",
        def: &[
            ("title", Str("Edit display")),
            ("route_name", Str("entity.view.edit_display_form")),
            ("parent_id", Str("entity.view.edit_form")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "views_add_local_action",
    def: &[
        ("route_name", Str("views_ui.add")),
        ("title", Str("Add view")),
        ("appears_on", List(&[Str("entity.view.collection")])),
    ],
}];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "entity.view.edit_form",
        def: &[
            ("title", Str("Edit view")),
            ("route_name", Str("entity.view.edit_form")),
            ("group", Str("entity.view.edit_form")),
        ],
    },
    Definition {
        id: "entity.view.preview_form",
        def: &[
            ("title", Str("Preview view")),
            ("route_name", Str("entity.view.preview_form")),
            ("group", Str("entity.view.preview_form")),
        ],
    },
];
