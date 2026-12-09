//! `field_ui` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/field_ui`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "field_ui",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/field_ui"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"Drupal\field_ui\FieldUiPermissions::fieldPermissions"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("FieldUiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Field UI")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a user interface for the Field module."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:field")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.field_storage_config.collection",
        path: "/admin/reports/fields",
        defaults: &[
            ("_entity_list", Str("field_storage_config")),
            ("_title", Str("Field list")),
        ],
        requirements: &[("_permission", "administer content types")],
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.display_mode",
        path: "/admin/structure/display-modes",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Display modes")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_mode.collection",
        path: "/admin/structure/display-modes/view",
        defaults: &[
            ("_entity_list", Str("entity_view_mode")),
            ("_title", Str("View modes")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.entity_view_mode_add",
        path: "/admin/structure/display-modes/view/add",
        defaults: &[
            (
                "_controller",
                Str(
                    r"\Drupal\field_ui\Controller\EntityDisplayModeController::viewModeTypeSelection",
                ),
            ),
            ("_title", Str("Choose view mode entity type")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_mode.add_form",
        path: "/admin/structure/display-modes/view/add/{entity_type_id}",
        defaults: &[
            ("_entity_form", Str("entity_view_mode.add")),
            ("_title", Str("Add view mode")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_mode.edit_form",
        path: "/admin/structure/display-modes/view/manage/{entity_view_mode}",
        defaults: &[
            ("_entity_form", Str("entity_view_mode.edit")),
            ("_title", Str("Edit view mode")),
        ],
        requirements: &[("_entity_access", "entity_view_mode.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_mode.delete_form",
        path: "/admin/structure/display-modes/view/manage/{entity_view_mode}/delete",
        defaults: &[
            ("_entity_form", Str("entity_view_mode.delete")),
            ("_title", Str("Delete view mode")),
        ],
        requirements: &[("_entity_access", "entity_view_mode.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_mode.collection",
        path: "/admin/structure/display-modes/form",
        defaults: &[
            ("_entity_list", Str("entity_form_mode")),
            ("_title", Str("Form modes")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.entity_form_mode_add",
        path: "/admin/structure/display-modes/form/add",
        defaults: &[
            (
                "_controller",
                Str(
                    r"\Drupal\field_ui\Controller\EntityDisplayModeController::formModeTypeSelection",
                ),
            ),
            ("_title", Str("Choose form mode entity type")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_mode.add_form",
        path: "/admin/structure/display-modes/form/add/{entity_type_id}",
        defaults: &[
            ("_entity_form", Str("entity_form_mode.add")),
            ("_title", Str("Add form mode")),
        ],
        requirements: &[("_permission", "administer display modes")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_mode.edit_form",
        path: "/admin/structure/display-modes/form/manage/{entity_form_mode}",
        defaults: &[
            ("_entity_form", Str("entity_form_mode.edit")),
            ("_title", Str("Edit form mode")),
        ],
        requirements: &[("_entity_access", "entity_form_mode.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_mode.delete_form",
        path: "/admin/structure/display-modes/form/manage/{entity_form_mode}/delete",
        defaults: &[
            ("_entity_form", Str("entity_form_mode.delete")),
            ("_title", Str("Delete form mode")),
        ],
        requirements: &[("_entity_access", "entity_form_mode.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.block_content.field_ui_fields",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content fields"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.block_content.default",
        path: "/admin/structure/block-content/manage/{block_content_type}/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer block_content form display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer block_content display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.node.field_ui_fields",
        path: "/admin/structure/types/manage/{node_type}/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node fields"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_node",
        path: "/admin/structure/types/manage/{node_type}/fields/add-field",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldStorageAddController::getFieldSelectionLinks",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node fields"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_sub_node",
        path: "/admin/structure/types/manage/{node_type}/fields/add-field/{selected_field_type}/{display_as_group}",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageAddForm")),
            ("_title", Str("Add Sub-field")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node fields"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reset_add_node",
        path: "/admin/structure/types/manage/{node_type}/fields/reset-add-field/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\field_ui\Controller\FieldStorageAddController::resetField"),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node fields"),
            ("_csrf_token", "TRUE"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_add_node",
        path: "/admin/structure/types/manage/{node_type}/add-field/{entity_type}/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldConfigAddController::fieldConfigAddConfigureForm",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node fields"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.node_field_edit_form",
        path: "/admin/structure/types/manage/{node_type}/fields/{field_config}",
        defaults: &[
            ("_entity_form", Str("field_config.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\field_ui\Form\FieldConfigEditForm::getTitle"),
            ),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.update"),
            ("node_type", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.node_field_delete_form",
        path: "/admin/structure/types/manage/{node_type}/fields/{field_config}/delete",
        defaults: &[
            ("_entity_form", Str("field_config.delete")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.delete"),
            ("node_type", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.node.default",
        path: "/admin/structure/types/manage/{node_type}/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_form_mode_access", "administer node form display"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.node",
        path: "/admin/structure/types/manage/{node_type}/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.node.default",
        path: "/admin/structure/types/manage/{node_type}/display/default",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("view_mode_name", Str("default")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("node_type")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.node.view_mode",
        path: "/admin/structure/types/manage/{node_type}/display/{view_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("node_type")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer node display"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.node.toggle_status",
        path: "/admin/structure/types/manage/{node_type}/display/{view_mode_name}/{operation}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayStatusController::toggleStatus"),
            ),
            ("_title", Str("Toggle display status")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer node display"),
            ("_csrf_token", "TRUE"),
            ("operation", "enable|disable"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.field_ui_fields",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term fields"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.taxonomy_term.default",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer taxonomy_term form display",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer taxonomy_term display",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.block_content.form_mode",
        path: "/admin/structure/block-content/manage/{block_content_type}/form-display/{form_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer block_content form display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.node.form_mode",
        path: "/admin/structure/types/manage/{node_type}/form-display/{form_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_form_mode_access", "administer node form display"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.taxonomy_term.form_mode",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/form-display/{form_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer taxonomy_term form display",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.user.default",
        path: "/admin/config/people/accounts/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_field_ui_form_mode_access", "administer user form display")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.user.form_mode",
        path: "/admin/config/people/accounts/form-display/{form_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_field_ui_form_mode_access", "administer user form display")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.block_content.default",
        path: "/admin/structure/block-content/manage/{block_content_type}/display/default",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("view_mode_name", Str("default")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("block_content_type")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer block_content display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.block_content.toggle_status",
        path: "/admin/structure/block-content/manage/{block_content_type}/display/{view_mode_name}/{operation}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayStatusController::toggleStatus"),
            ),
            ("_title", Str("Toggle display status")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content display"),
            ("_csrf_token", "TRUE"),
            ("operation", "enable|disable"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.block_content.view_mode",
        path: "/admin/structure/block-content/manage/{block_content_type}/display/{view_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("block_content_type")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer block_content display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.taxonomy_term.default",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/display/default",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("view_mode_name", Str("default")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("taxonomy_vocabulary")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer taxonomy_term display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.taxonomy_term.toggle_status",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/display/{view_mode_name}/{operation}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayStatusController::toggleStatus"),
            ),
            ("_title", Str("Toggle display status")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term display"),
            ("_csrf_token", "TRUE"),
            ("operation", "enable|disable"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.taxonomy_term.view_mode",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/display/{view_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
            ("bundle_key", Str("taxonomy_vocabulary")),
        ],
        requirements: &[
            (
                "_field_ui_view_mode_access",
                "administer taxonomy_term display",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.user.default",
        path: "/admin/config/people/accounts/display/default",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("view_mode_name", Str("default")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer user display"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.user.toggle_status",
        path: "/admin/config/people/accounts/display/{view_mode_name}/{operation}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayStatusController::toggleStatus"),
            ),
            ("_title", Str("Toggle display status")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[
            ("_permission", "administer user display"),
            ("_csrf_token", "TRUE"),
            ("operation", "enable|disable"),
        ],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display.user.view_mode",
        path: "/admin/config/people/accounts/display/{view_mode_name}",
        defaults: &[
            ("_entity_form", Str("entity_view_display.edit")),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
            ("section_storage_type", Str("defaults")),
            ("section_storage", Str("")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer user display"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("node_type", r"[\x20-\x7E]+"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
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
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "node_type",
                        Map(&[
                            ("type", Str("entity:node_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.user",
        path: "/admin/config/people/accounts/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_field_ui_view_mode_access", "administer user display")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.block_content_field_delete_form",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/{field_config}/delete",
        defaults: &[
            ("_entity_form", Str("field_config.delete")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.delete"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.block_content_field_edit_form",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/{field_config}",
        defaults: &[
            ("_entity_form", Str("field_config.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\field_ui\Form\FieldConfigEditForm::getTitle"),
            ),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.update"),
            ("block_content_type", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "block_content_type",
                        Map(&[
                            ("type", Str("entity:block_content_type")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.taxonomy_term_field_delete_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/{field_config}/delete",
        defaults: &[
            ("_entity_form", Str("field_config.delete")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.delete"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.taxonomy_term_field_edit_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/{field_config}",
        defaults: &[
            ("_entity_form", Str("field_config.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\field_ui\Form\FieldConfigEditForm::getTitle"),
            ),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_entity_access", "field_config.update"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[
                    (
                        "taxonomy_vocabulary",
                        Map(&[
                            ("type", Str("entity:taxonomy_vocabulary")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                    (
                        "field_config",
                        Map(&[
                            ("type", Str("entity:field_config")),
                            ("converter", Str("paramconverter.configentity_admin")),
                        ]),
                    ),
                ]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.user_field_delete_form",
        path: "/admin/config/people/accounts/fields/{field_config}/delete",
        defaults: &[
            ("_entity_form", Str("field_config.delete")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[
            ("_entity_access", "field_config.delete"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "field_config",
                    Map(&[
                        ("type", Str("entity:field_config")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.field_config.user_field_edit_form",
        path: "/admin/config/people/accounts/fields/{field_config}",
        defaults: &[
            ("_entity_form", Str("field_config.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\field_ui\Form\FieldConfigEditForm::getTitle"),
            ),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[
            ("_entity_access", "field_config.update"),
            ("field_config", r"[\x20-\x7E]+"),
        ],
        options: &[
            ("_field_ui", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "field_config",
                    Map(&[
                        ("type", Str("entity:field_config")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.user.field_ui_fields",
        path: "/admin/config/people/accounts/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_permission", "administer user fields")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_add_block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/add-field/{entity_type}/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldConfigAddController::fieldConfigAddConfigureForm",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content fields"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_add_taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/add-field/{entity_type}/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldConfigAddController::fieldConfigAddConfigureForm",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term fields"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_add_user",
        path: "/admin/config/people/accounts/add-field/{entity_type}/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldConfigAddController::fieldConfigAddConfigureForm",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_permission", "administer user fields")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/add-field",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldStorageAddController::getFieldSelectionLinks",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content fields"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_sub_block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/add-field/{selected_field_type}/{display_as_group}",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageAddForm")),
            ("_title", Str("Add Sub-field")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content fields"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_sub_taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/add-field/{selected_field_type}/{display_as_group}",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageAddForm")),
            ("_title", Str("Add Sub-field")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term fields"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_sub_user",
        path: "/admin/config/people/accounts/fields/add-field/{selected_field_type}/{display_as_group}",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageAddForm")),
            ("_title", Str("Add Sub-field")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_permission", "administer user fields")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/add-field",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldStorageAddController::getFieldSelectionLinks",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term fields"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_add_user",
        path: "/admin/config/people/accounts/fields/add-field",
        defaults: &[
            (
                "_controller",
                Str(
                    r"Drupal\field_ui\Controller\FieldStorageAddController::getFieldSelectionLinks",
                ),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_permission", "administer user fields")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reset_add_block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/reset-add-field/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\field_ui\Controller\FieldStorageAddController::resetField"),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer block_content fields"),
            ("_csrf_token", "TRUE"),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reset_add_taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/reset-add-field/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\field_ui\Controller\FieldStorageAddController::resetField"),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer taxonomy_term fields"),
            ("_csrf_token", "TRUE"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reset_add_user",
        path: "/admin/config/people/accounts/fields/reset-add-field/{field_name}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\field_ui\Controller\FieldStorageAddController::resetField"),
            ),
            ("_title", Str("Add field")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[
            ("_permission", "administer user fields"),
            ("_csrf_token", "TRUE"),
        ],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reuse_block_content",
        path: "/admin/structure/block-content/manage/{block_content_type}/fields/reuse",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageReuseForm")),
            ("_title", Str("Re-use an existing field")),
            ("entity_type_id", Str("block_content")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_field_reuse_access",
                "administer block_content fields",
            ),
            ("block_content_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "block_content_type",
                    Map(&[
                        ("type", Str("entity:block_content_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reuse_node",
        path: "/admin/structure/types/manage/{node_type}/fields/reuse",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageReuseForm")),
            ("_title", Str("Re-use an existing field")),
            ("entity_type_id", Str("node")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_field_reuse_access", "administer node fields"),
            ("node_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "node_type",
                    Map(&[
                        ("type", Str("entity:node_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reuse_taxonomy_term",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview/fields/reuse",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageReuseForm")),
            ("_title", Str("Re-use an existing field")),
            ("entity_type_id", Str("taxonomy_term")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_field_reuse_access",
                "administer taxonomy_term fields",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "taxonomy_vocabulary",
                    Map(&[
                        ("type", Str("entity:taxonomy_vocabulary")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "field_ui.field_storage_config_reuse_user",
        path: "/admin/config/people/accounts/fields/reuse",
        defaults: &[
            ("_form", Str(r"\Drupal\field_ui\Form\FieldStorageReuseForm")),
            ("_title", Str("Re-use an existing field")),
            ("entity_type_id", Str("user")),
            ("bundle", Str("user")),
        ],
        requirements: &[("_field_ui_field_reuse_access", "administer user fields")],
        options: &[("_field_ui", Bool(true))],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.media.field_ui_fields",
        path: "/admin/structure/media/manage/{media_type}/fields",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\FieldConfigListController::listing"),
            ),
            ("_title", Str("Manage fields")),
            ("entity_type_id", Str("media")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_permission", "administer media fields"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media_type",
                    Map(&[
                        ("type", Str("entity:media_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_form_display.media.default",
        path: "/admin/structure/media/manage/{media_type}/form-display",
        defaults: &[
            ("_entity_form", Str("entity_form_display.edit")),
            ("_title", Str("Manage form display")),
            ("form_mode_name", Str("default")),
            ("entity_type_id", Str("media")),
            ("bundle", Str("")),
        ],
        requirements: &[
            (
                "_field_ui_form_mode_access",
                "administer media form display",
            ),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media_type",
                    Map(&[
                        ("type", Str("entity:media_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.entity_view_display_overview.media",
        path: "/admin/structure/media/manage/{media_type}/display",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\field_ui\Controller\EntityViewDisplayOverviewController::overview"),
            ),
            ("_title", Str("Manage display")),
            ("entity_type_id", Str("media")),
            ("bundle", Str("")),
        ],
        requirements: &[
            ("_field_ui_view_mode_access", "administer media display"),
            ("media_type", r"[\x20-\x7E]+"),
        ],
        options: &[
            (
                "parameters",
                Map(&[(
                    "media_type",
                    Map(&[
                        ("type", Str("entity:media_type")),
                        ("converter", Str("paramconverter.configentity_admin")),
                    ]),
                )]),
            ),
            ("_field_ui", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer display modes",
    title: "Add, edit, and delete custom display modes.",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "entity.field_storage_config.collection",
        def: &[
            ("title", Str("Field list")),
            (
                "description",
                Str("Overview of fields on all entity types."),
            ),
            ("route_name", Str("entity.field_storage_config.collection")),
            ("parent", Str("system.admin_reports")),
        ],
    },
    Definition {
        id: "field_ui.display_mode",
        def: &[
            ("title", Str("Display modes")),
            (
                "description",
                Str("Configure what displays are available for your content and forms."),
            ),
            ("route_name", Str("field_ui.display_mode")),
            ("parent", Str("system.admin_structure")),
        ],
    },
    Definition {
        id: "entity.entity_view_mode.collection",
        def: &[
            ("title", Str("View modes")),
            ("description", Str("Manage custom view modes.")),
            ("route_name", Str("entity.entity_view_mode.collection")),
            ("parent", Str("field_ui.display_mode")),
        ],
    },
    Definition {
        id: "entity.entity_form_mode.collection",
        def: &[
            ("title", Str("Form modes")),
            ("description", Str("Manage custom form modes.")),
            ("route_name", Str("entity.entity_form_mode.collection")),
            ("parent", Str("field_ui.display_mode")),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.field_storage_config.collection",
        def: &[
            ("title", Str("Entities")),
            ("route_name", Str("entity.field_storage_config.collection")),
            ("base_route", Str("entity.field_storage_config.collection")),
        ],
    },
    Definition {
        id: "field_ui.fields",
        def: &[
            ("class", Str(r"\Drupal\Core\Menu\LocalTaskDefault")),
            (
                "deriver",
                Str(r"\Drupal\field_ui\Plugin\Derivative\FieldUiLocalTask"),
            ),
        ],
    },
    Definition {
        id: "entity.entity_view_mode.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.entity_view_mode.edit_form")),
            ("base_route", Str("entity.entity_view_mode.edit_form")),
        ],
    },
    Definition {
        id: "entity.entity_form_mode.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.entity_form_mode.edit_form")),
            ("base_route", Str("entity.entity_form_mode.edit_form")),
        ],
    },
    Definition {
        id: "entity.entity_view_mode.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.entity_view_mode.collection")),
            ("base_route", Str("entity.entity_view_mode.collection")),
        ],
    },
    Definition {
        id: "entity.entity_form_mode.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.entity_form_mode.collection")),
            ("base_route", Str("entity.entity_form_mode.collection")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "field_ui.entity_view_mode_add",
        def: &[
            ("route_name", Str("field_ui.entity_view_mode_add")),
            ("title", Str("Add view mode")),
            ("weight", Int(1)),
            ("class", Str(r"\Drupal\field_ui\DisplayModeLocalAction")),
            (
                "appears_on",
                List(&[Str("entity.entity_view_mode.collection")]),
            ),
        ],
    },
    Definition {
        id: "field_ui.entity_form_mode_add",
        def: &[
            ("route_name", Str("field_ui.entity_form_mode_add")),
            ("title", Str("Add form mode")),
            ("weight", Int(1)),
            ("class", Str(r"\Drupal\field_ui\DisplayModeLocalAction")),
            (
                "appears_on",
                List(&[Str("entity.entity_form_mode.collection")]),
            ),
        ],
    },
    Definition {
        id: "field_ui.field_storage_config_add",
        def: &[
            ("class", Str(r"\Drupal\Core\Menu\LocalActionDefault")),
            (
                "deriver",
                Str(r"\Drupal\field_ui\Plugin\Derivative\FieldUiLocalAction"),
            ),
        ],
    },
];
