//! `image` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/image`.

use crate::Val::{Bool, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "image",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/image"),
    INFO,
)
.with_routes(ROUTES)
.with_route_callbacks(&[r"\Drupal\image\Routing\ImageStyleRoutes::routes"])
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("ImageHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Image")),
    ("type", Str("module")),
    (
        "description",
        Str("Defines a field type for image media and provides display configuration tools."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:file")])),
    ("configure", Str("entity.image_style.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "image.style_add",
        path: "/admin/config/media/image-styles/add",
        defaults: &[
            ("_entity_form", Str("image_style.add")),
            ("_title", Str("Add image style")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.image_style.edit_form",
        path: "/admin/config/media/image-styles/manage/{image_style}",
        defaults: &[
            ("_entity_form", Str("image_style.edit")),
            ("_title", Str("Edit style")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.image_style.delete_form",
        path: "/admin/config/media/image-styles/manage/{image_style}/delete",
        defaults: &[
            ("_entity_form", Str("image_style.delete")),
            ("_title", Str("Delete")),
        ],
        requirements: &[("_entity_access", "image_style.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.image_style.flush_form",
        path: "/admin/config/media/image-styles/manage/{image_style}/flush",
        defaults: &[
            ("_entity_form", Str("image_style.flush")),
            ("_title", Str("Flush")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "image.effect_delete",
        path: "/admin/config/media/image-styles/manage/{image_style}/effects/{image_effect}/delete",
        defaults: &[
            ("_form", Str(r"\Drupal\image\Form\ImageEffectDeleteForm")),
            ("_title", Str("Delete image effect")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.image_style.collection",
        path: "/admin/config/media/image-styles",
        defaults: &[
            ("_entity_list", Str("image_style")),
            ("_title", Str("Image styles")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "image.style_private",
        path: "/system/files/styles/{image_style}/{scheme}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\image\Controller\ImageStyleDownloadController::deliver"),
            ),
            ("required_derivative_scheme", Str("private")),
        ],
        requirements: &[("_access", "TRUE")],
        options: &[("no_cache", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "image.effect_add_form",
        path: "/admin/config/media/image-styles/manage/{image_style}/add/{image_effect}",
        defaults: &[
            ("_form", Str(r"\Drupal\image\Form\ImageEffectAddForm")),
            ("_title", Str("Add image effect")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "image.effect_edit_form",
        path: "/admin/config/media/image-styles/manage/{image_style}/effects/{image_effect}",
        defaults: &[
            ("_form", Str(r"\Drupal\image\Form\ImageEffectEditForm")),
            ("_title", Str("Edit image effect")),
        ],
        requirements: &[("_permission", "administer image styles")],
        ..Route::DEFAULT
    },
    Route {
        name: "image.style_public",
        path: "/sites/default/files/styles/{image_style}/{scheme}",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\image\Controller\ImageStyleDownloadController::deliver"),
            ),
            ("required_derivative_scheme", Str("public")),
        ],
        requirements: &[("_access", "TRUE"), ("image_style", r"[\x20-\x7E]+")],
        options: &[(
            "parameters",
            Map(&[(
                "image_style",
                Map(&[
                    ("type", Str("entity:image_style")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer image styles",
    title: "Administer image styles",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.image_style.collection",
    def: &[
        ("title", Str("Image styles")),
        (
            "description",
            Str("Configure styles that can be used for resizing or adjusting images on display."),
        ),
        ("parent", Str("system.admin_config_media")),
        ("route_name", Str("entity.image_style.collection")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.image_style.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.image_style.edit_form")),
            ("base_route", Str("entity.image_style.edit_form")),
        ],
    },
    Definition {
        id: "entity.image_style.collection",
        def: &[
            ("title", Str("List")),
            ("route_name", Str("entity.image_style.collection")),
            ("base_route", Str("entity.image_style.collection")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "image_style_add_action",
    def: &[
        ("route_name", Str("image.style_add")),
        ("title", Str("Add image style")),
        ("appears_on", List(&[Str("entity.image_style.collection")])),
    ],
}];
