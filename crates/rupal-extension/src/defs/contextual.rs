//! `contextual` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/contextual`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "contextual",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/contextual"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_help(HelpHook::Class("ContextualHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Contextual Links")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides contextual links to directly access tasks related to page elements."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];

const ROUTES: &[Route] = &[Route {
    name: "contextual.render",
    path: "/contextual/render",
    defaults: &[(
        "_controller",
        Str(r"\Drupal\contextual\ContextualController::render"),
    )],
    requirements: &[("_permission", "access contextual links")],
    ..Route::DEFAULT
}];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "access contextual links",
    title: "Use contextual links",
    description: None,
    restrict_access: false,
}];
