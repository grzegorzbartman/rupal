//! `phpass` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/phpass`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "phpass",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/phpass"),
    INFO,
)
.with_help(HelpHook::Class("PhpassHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Password Compatibility")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides the password checking algorithm for user accounts created with Drupal prior to version 10.1.0.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
