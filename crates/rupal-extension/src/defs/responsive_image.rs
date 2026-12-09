//! `responsive_image` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/responsive_image`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "responsive_image",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/responsive_image"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_breakpoints(BREAKPOINTS)
.with_help(HelpHook::Class("ResponsiveImageHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Responsive Image")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides functionality to output responsive images using the HTML5 picture tag."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:breakpoint"), Str("drupal:image")]),
    ),
    ("configure", Str("entity.responsive_image_style.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.responsive_image_style.collection",
        path: "/admin/config/media/responsive-image-style",
        defaults: &[
            ("_entity_list", Str("responsive_image_style")),
            ("_title", Str("Responsive image styles")),
        ],
        requirements: &[("_permission", "administer responsive images")],
        ..Route::DEFAULT
    },
    Route {
        name: "responsive_image.style_page_add",
        path: "/admin/config/media/responsive-image-style/add",
        defaults: &[
            ("_entity_form", Str("responsive_image_style.add")),
            ("_title", Str("Add responsive image style")),
        ],
        requirements: &[("_permission", "administer responsive images")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.responsive_image_style.edit_form",
        path: "/admin/config/media/responsive-image-style/{responsive_image_style}",
        defaults: &[
            ("_entity_form", Str("responsive_image_style.edit")),
            ("_title", Str("Edit responsive image style")),
        ],
        requirements: &[("_permission", "administer responsive images")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.responsive_image_style.duplicate_form",
        path: "/admin/config/media/responsive-image-style/{responsive_image_style}/duplicate",
        defaults: &[
            ("_entity_form", Str("responsive_image_style.duplicate")),
            ("_title", Str("Duplicate responsive image style")),
        ],
        requirements: &[("_permission", "administer responsive images")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.responsive_image_style.delete_form",
        path: "/admin/config/media/responsive-image-style/{responsive_image_style}/delete",
        defaults: &[
            ("_entity_form", Str("responsive_image_style.delete")),
            ("_title", Str("Delete")),
        ],
        requirements: &[("_permission", "administer responsive images")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer responsive images",
    title: "Administer responsive images",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.responsive_image_style.collection",
    def: &[
        ("title", Str("Responsive image styles")),
        ("description", Str("Manage responsive image styles.")),
        ("weight", Int(10)),
        (
            "route_name",
            Str("entity.responsive_image_style.collection"),
        ),
        ("parent", Str("system.admin_config_media")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "entity.responsive_image_style.edit_form",
    def: &[
        ("title", Str("Edit")),
        ("route_name", Str("entity.responsive_image_style.edit_form")),
        ("base_route", Str("entity.responsive_image_style.edit_form")),
        ("weight", Int(-10)),
    ],
}];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "responsive_image.style_page_add",
    def: &[
        ("route_name", Str("responsive_image.style_page_add")),
        ("title", Str("Add responsive image style")),
        (
            "appears_on",
            List(&[Str("entity.responsive_image_style.collection")]),
        ),
    ],
}];

const BREAKPOINTS: &[Definition] = &[Definition {
    id: "responsive_image.viewport_sizing",
    def: &[
        ("label", Str("Viewport Sizing")),
        ("mediaQuery", Str("")),
        ("weight", Int(0)),
        ("multipliers", List(&[Str("1x")])),
    ],
}];
