//! `big_pipe` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/big_pipe`.

use crate::Val::{Bool, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "big_pipe",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/big_pipe"),
    INFO,
)
.with_routes(ROUTES)
.with_help(HelpHook::Class("BigPipeHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("BigPipe")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Sends pages using the BigPipe technique that allows browsers to show them much faster.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];

const ROUTES: &[Route] = &[Route {
    name: "big_pipe.nojs",
    path: "/big_pipe/no-js",
    defaults: &[
        (
            "_controller",
            Str(r"\Drupal\big_pipe\Controller\BigPipeController:setNoJsCookie"),
        ),
        ("_title", Str("BigPipe no-JS check")),
    ],
    requirements: &[("_access", "TRUE")],
    options: &[("no_cache", Bool(true))],
    ..Route::DEFAULT
}];
