//! `editor` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/editor`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "editor",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/editor"),
    INFO,
)
.with_routes(ROUTES)
.with_help(HelpHook::Class("EditorHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Text Editor")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides a framework to associate text editors (like WYSIWYGs) and toolbars with text formats.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:filter"), Str("drupal:file")]),
    ),
    ("configure", Str("filter.admin_overview")),
];

const ROUTES: &[Route] = &[Route {
    name: "editor.filter_xss",
    path: "/editor/filter_xss/{filter_format}",
    defaults: &[(
        "_controller",
        Str(r"\Drupal\editor\EditorController::filterXss"),
    )],
    requirements: &[("_entity_access", "filter_format.use")],
    ..Route::DEFAULT
}];
