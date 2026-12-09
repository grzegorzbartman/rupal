//! `file` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/file`.

use crate::Val::{Bool, List, Map, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource};

pub(crate) const EXTENSION: Extension = Extension::new(
    "file",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/file"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_help(HelpHook::Class("FileHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("File")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a field type for files and defines a \"managed_file\" Form API element."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:field")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "file.ajax_progress",
        path: "/file/progress/{key}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\file\Controller\FileWidgetAjaxController::progress"),
        )],
        requirements: &[("_permission", "access content")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.file.delete_form",
        path: "/file/{file}/delete",
        defaults: &[
            ("_entity_form", Str("file.delete")),
            ("_title", Str("Delete")),
        ],
        requirements: &[("file", r"\d+"), ("_entity_access", "file.delete")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "file",
                    Map(&[
                        ("type", Str("entity:file")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "access files overview",
        title: "Access the Files overview page",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete own files",
        title: "Delete own files",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete any file",
        title: "Delete any file",
        description: None,
        restrict_access: true,
    },
];
