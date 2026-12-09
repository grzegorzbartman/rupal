//! `basic_auth` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/basic_auth`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "basic_auth",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/basic_auth"),
    INFO,
)
.with_help(HelpHook::Class("BasicAuthHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("HTTP Basic Authentication")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides an HTTP Basic authentication provider."),
    ),
    ("package", Str("Web services")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:user")])),
];
