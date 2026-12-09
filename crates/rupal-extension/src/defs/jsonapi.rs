//! `jsonapi` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/jsonapi`.

use crate::Val::{List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "jsonapi",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/jsonapi"),
    INFO,
)
.with_routes(ROUTES)
.with_route_callbacks(&[r"\Drupal\jsonapi\Routing\Routes::routes"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_cache_bins(&["jsonapi_normalizations"])
.with_help(HelpHook::Class("JsonapiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("JSON:API")),
    ("type", Str("module")),
    (
        "description",
        Str("Exposes entities as a JSON:API-specification-compliant web API."),
    ),
    ("package", Str("Web services")),
    ("version", Str("VERSION")),
    ("configure", Str("jsonapi.settings")),
    (
        "dependencies",
        List(&[Str("drupal:serialization"), Str("drupal:file")]),
    ),
];

const ROUTES: &[Route] = &[Route {
    name: "jsonapi.settings",
    path: "/admin/config/services/jsonapi",
    defaults: &[
        ("_form", Str(r"\Drupal\jsonapi\Form\JsonApiSettingsForm")),
        ("_title", Str("JSON:API")),
    ],
    requirements: &[("_permission", "administer site configuration")],
    ..Route::DEFAULT
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "jsonapi.settings",
    def: &[
        ("title", Str("JSON:API")),
        ("parent", Str("system.admin_config_services")),
        (
            "description",
            Str("Configure whether to allow only read operations or all operations."),
        ),
        ("route_name", Str("jsonapi.settings")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "jsonapi.settings",
    def: &[
        ("route_name", Str("jsonapi.settings")),
        ("base_route", Str("jsonapi.settings")),
        ("title", Str("Settings")),
    ],
}];
