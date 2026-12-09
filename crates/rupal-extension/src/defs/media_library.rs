//! `media_library` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/media_library`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "media_library",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/media_library"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("MediaLibraryHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Media Library")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Enhances the media list with additional features to more easily find and use existing media items.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("media_library.settings")),
    (
        "dependencies",
        List(&[Str("drupal:media"), Str("drupal:views"), Str("drupal:user")]),
    ),
];

const ROUTES: &[Route] = &[
    Route {
        name: "media_library.ui",
        path: "/media-library",
        defaults: &[("_controller", Str("media_library.ui_builder:buildUi"))],
        requirements: &[("_custom_access", "media_library.ui_builder:checkAccess")],
        ..Route::DEFAULT
    },
    Route {
        name: "media_library.settings",
        path: "/admin/config/media/media-library",
        defaults: &[
            ("_form", Str(r"\Drupal\media_library\Form\SettingsForm")),
            ("_title", Str("Media Library settings")),
        ],
        requirements: &[("_permission", "administer media")],
        ..Route::DEFAULT
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "media_library.settings",
    def: &[
        ("title", Str("Media Library settings")),
        ("parent", Str("system.admin_config_media")),
        ("description", Str("Manage Media Library settings.")),
        ("route_name", Str("media_library.settings")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "media_library.table",
        def: &[
            ("title", Str("Table")),
            ("parent_id", Str("entity.media.collection")),
            ("route_name", Str("entity.media.collection")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "media_library.grid",
        def: &[
            ("title", Str("Grid")),
            ("parent_id", Str("entity.media.collection")),
            ("route_name", Str("view.media_library.page")),
            ("weight", Int(20)),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "media_library.add",
    def: &[
        ("route_name", Str("entity.media.add_page")),
        ("title", Str("Add media")),
        ("appears_on", List(&[Str("view.media_library.page")])),
    ],
}];
