//! `layout_builder` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/layout_builder`.

use crate::Val::{Bool, List, Map, Null, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "layout_builder",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/layout_builder"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[
    r"\Drupal\layout_builder\LayoutBuilderOverridesPermissions::permissions",
])
.with_local_tasks(LOCAL_TASKS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("LayoutBuilderHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Layout Builder")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to add and arrange blocks and content fields directly on the content."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[
            Str("drupal:layout_discovery"),
            Str("drupal:contextual"),
            Str("drupal:block"),
        ]),
    ),
];

const ROUTES: &[Route] = &[
    Route {
        name: "layout_builder.choose_section",
        path: "/layout_builder/choose/section/{section_storage_type}/{section_storage}/{delta}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\layout_builder\Controller\ChooseSectionController::build"),
            ),
            ("_title", Str("Choose a layout for this section")),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.add_section",
        path: "/layout_builder/add/section/{section_storage_type}/{section_storage}/{delta}/{plugin_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\layout_builder\Controller\AddSectionController::build"),
        )],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.configure_section",
        path: "/layout_builder/configure/section/{section_storage_type}/{section_storage}/{delta}/{plugin_id}",
        defaults: &[
            ("_title", Str("Configure section")),
            (
                "_form",
                Str(r"\Drupal\layout_builder\Form\ConfigureSectionForm"),
            ),
            ("plugin_id", Null),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.remove_section",
        path: "/layout_builder/remove/section/{section_storage_type}/{section_storage}/{delta}",
        defaults: &[(
            "_form",
            Str(r"\Drupal\layout_builder\Form\RemoveSectionForm"),
        )],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.choose_block",
        path: "/layout_builder/choose/block/{section_storage_type}/{section_storage}/{delta}/{region}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\layout_builder\Controller\ChooseBlockController::build"),
            ),
            ("_title", Str("Choose a block")),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.add_block",
        path: "/layout_builder/add/block/{section_storage_type}/{section_storage}/{delta}/{region}/{plugin_id}",
        defaults: &[
            ("_form", Str(r"\Drupal\layout_builder\Form\AddBlockForm")),
            ("_title", Str("Configure block")),
        ],
        requirements: &[("_layout_builder_access", "add_block")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.choose_inline_block",
        path: "/layout_builder/choose/inline-block/{section_storage_type}/{section_storage}/{delta}/{region}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\layout_builder\Controller\ChooseBlockController::inlineBlockList"),
            ),
            ("_title", Str("Add a new content block")),
        ],
        requirements: &[("_layout_builder_access", "add_block")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.update_block",
        path: "/layout_builder/update/block/{section_storage_type}/{section_storage}/{delta}/{region}/{uuid}",
        defaults: &[
            ("_form", Str(r"\Drupal\layout_builder\Form\UpdateBlockForm")),
            ("_title", Str("Configure block")),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.move_block_form",
        path: "/layout_builder/move/block/{section_storage_type}/{section_storage}/{delta}/{region}/{uuid}",
        defaults: &[
            (
                "_title_callback",
                Str(r"\Drupal\layout_builder\Form\MoveBlockForm::title"),
            ),
            ("_form", Str(r"\Drupal\layout_builder\Form\MoveBlockForm")),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.remove_block",
        path: "/layout_builder/remove/block/{section_storage_type}/{section_storage}/{delta}/{region}/{uuid}",
        defaults: &[("_form", Str(r"\Drupal\layout_builder\Form\RemoveBlockForm"))],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.move_block",
        path: "/layout_builder/move/block/{section_storage_type}/{section_storage}/{delta_from}/{delta_to}/{region_to}/{block_uuid}/{preceding_block_uuid}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\layout_builder\Controller\MoveBlockController::build"),
            ),
            ("delta_from", Null),
            ("delta_to", Null),
            ("region_from", Null),
            ("region_to", Null),
            ("block_uuid", Null),
            ("preceding_block_uuid", Null),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[("layout_builder_tempstore", Bool(true))]),
                )]),
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.overrides.node.view",
        path: "/node/{node}/layout",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("section_storage_type", Str("overrides")),
            ("section_storage", Str("")),
            ("_entity_form", Str("node.layout_builder")),
            (
                "_title_callback",
                Str(r"\Drupal\layout_builder\Controller\LayoutBuilderController::title"),
            ),
        ],
        requirements: &[
            ("_entity_access", "node.view"),
            ("node", r"\d+"),
            ("_layout_builder_access", "view"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "section_storage",
                        Map(&[
                            ("layout_builder_tempstore", Bool(true)),
                            ("converter", Str("layout_builder.param_converter")),
                        ]),
                    ),
                    (
                        "node",
                        Map(&[
                            ("type", Str("entity:node")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                ]),
            ),
            ("_admin_route", Bool(false)),
            ("_layout_builder", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.defaults.node.view",
        path: "/admin/structure/types/manage/{node_type}/display/{view_mode_name}/layout",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("bundle_key", Str("node_type")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("_entity_form", Str("entity_view_display.layout_builder")),
            (
                "_title_callback",
                Str(r"\Drupal\layout_builder\Controller\LayoutBuilderController::title"),
            ),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("_layout_builder_access", "view"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[
                        ("layout_builder_tempstore", Bool(true)),
                        ("converter", Str("layout_builder.param_converter")),
                    ]),
                )]),
            ),
            ("_layout_builder", Bool(true)),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.overrides.node.discard_changes",
        path: "/node/{node}/layout/discard-changes",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("section_storage_type", Str("overrides")),
            ("section_storage", Str("")),
            (
                "_form",
                Str(r"\Drupal\layout_builder\Form\DiscardLayoutChangesForm"),
            ),
        ],
        requirements: &[
            ("_entity_access", "node.view"),
            ("node", r"\d+"),
            ("_layout_builder_access", "view"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "section_storage",
                        Map(&[
                            ("layout_builder_tempstore", Bool(true)),
                            ("converter", Str("layout_builder.param_converter")),
                        ]),
                    ),
                    (
                        "node",
                        Map(&[
                            ("type", Str("entity:node")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                ]),
            ),
            ("_admin_route", Bool(false)),
            ("_layout_builder", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.overrides.node.revert",
        path: "/node/{node}/layout/revert",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("section_storage_type", Str("overrides")),
            ("section_storage", Str("")),
            (
                "_form",
                Str(r"\Drupal\layout_builder\Form\RevertOverridesForm"),
            ),
        ],
        requirements: &[
            ("_entity_access", "node.view"),
            ("node", r"\d+"),
            ("_layout_builder_access", "view"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "section_storage",
                        Map(&[
                            ("layout_builder_tempstore", Bool(true)),
                            ("converter", Str("layout_builder.param_converter")),
                        ]),
                    ),
                    (
                        "node",
                        Map(&[
                            ("type", Str("entity:node")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                ]),
            ),
            ("_admin_route", Bool(false)),
            ("_layout_builder", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.defaults.node.discard_changes",
        path: "/admin/structure/types/manage/{node_type}/display/{view_mode_name}/layout/discard-changes",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("bundle_key", Str("node_type")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            (
                "_form",
                Str(r"\Drupal\layout_builder\Form\DiscardLayoutChangesForm"),
            ),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("_layout_builder_access", "view"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[
                        ("layout_builder_tempstore", Bool(true)),
                        ("converter", Str("layout_builder.param_converter")),
                    ]),
                )]),
            ),
            ("_layout_builder", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.defaults.node.disable",
        path: "/admin/structure/types/manage/{node_type}/display/{view_mode_name}/layout/disable",
        defaults: &[
            ("entity_type_id", Str("node")),
            ("bundle_key", Str("node_type")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            (
                "_form",
                Str(r"\Drupal\layout_builder\Form\LayoutBuilderDisableForm"),
            ),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("_layout_builder_access", "view"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "section_storage",
                Map(&[
                    ("layout_builder_tempstore", Bool(true)),
                    ("converter", Str("layout_builder.param_converter")),
                ]),
            )]),
        )],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "configure any layout",
        title: "Configure any layout",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "create and edit custom blocks",
        title: "Create and edit content blocks",
        description: Some("Manage the single-use blocks within the Layout Builder"),
        restrict_access: false,
    },
];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "layout_builder_ui",
    def: &[(
        "deriver",
        Str(r"\Drupal\layout_builder\Plugin\Derivative\LayoutBuilderLocalTaskDeriver"),
    )],
}];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "layout_builder_block_update",
        def: &[
            ("title", Str("Configure")),
            ("route_name", Str("layout_builder.update_block")),
            ("group", Str("layout_builder_block")),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax")])),
                        ("data-dialog-type", Str("dialog")),
                        ("data-dialog-renderer", Str("off_canvas")),
                    ]),
                )]),
            ),
        ],
    },
    Definition {
        id: "layout_builder_block_move",
        def: &[
            ("title", Str("Move")),
            ("route_name", Str("layout_builder.move_block_form")),
            ("group", Str("layout_builder_block")),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax")])),
                        ("data-dialog-type", Str("dialog")),
                        ("data-dialog-renderer", Str("off_canvas")),
                    ]),
                )]),
            ),
        ],
    },
    Definition {
        id: "layout_builder_block_remove",
        def: &[
            ("title", Str("Remove block")),
            ("route_name", Str("layout_builder.remove_block")),
            ("group", Str("layout_builder_block")),
            (
                "options",
                Map(&[(
                    "attributes",
                    Map(&[
                        ("class", List(&[Str("use-ajax")])),
                        ("data-dialog-type", Str("dialog")),
                        ("data-dialog-renderer", Str("off_canvas")),
                    ]),
                )]),
            ),
        ],
    },
];
