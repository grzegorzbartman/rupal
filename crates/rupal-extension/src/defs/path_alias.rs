//! `path_alias` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/path_alias`.

use crate::Val::{Bool, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, Route, RouteSource};

pub(crate) const EXTENSION: Extension = Extension::new(
    "path_alias",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/path_alias"),
    INFO,
)
.with_routes(ROUTES);

const INFO: crate::Pairs = &[
    ("name", Str("Path alias")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides the API allowing to rename URLs."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("required", Bool(true)),
    ("hidden", Bool(true)),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.path_alias.collection",
        path: "/admin/config/search/path",
        defaults: &[
            ("_entity_list", Str("path_alias")),
            ("_title", Str("URL aliases")),
            ("_title_context", Str("")),
        ],
        requirements: &[("_permission", "administer url aliases")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.path_alias.add_form",
        path: "/admin/config/search/path/add",
        defaults: &[
            ("_entity_form", Str("path_alias.default")),
            ("entity_type_id", Str("path_alias")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "path_alias")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    // AdminHtmlRouteProvider: the edit and delete forms of the entity's
    // link templates.
    Route {
        name: "entity.path_alias.edit_form",
        path: "/admin/config/search/path/edit/{path_alias}",
        defaults: &[
            ("_entity_form", Str("path_alias.default")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "path_alias.update"),
            ("path_alias", r"\d+"),
        ],
        options: &[("_admin_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.path_alias.delete_form",
        path: "/admin/config/search/path/delete/{path_alias}",
        defaults: &[
            ("_entity_form", Str("path_alias.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "path_alias.delete"),
            ("path_alias", r"\d+"),
        ],
        options: &[("_admin_route", Bool(true))],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];
