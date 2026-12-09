//! `package_manager` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/package_manager`.

use crate::Val::{Bool, List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "package_manager",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/package_manager"),
    INFO,
)
.with_help(HelpHook::Class("PackageManagerHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Package Manager")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "API module providing functionality to stage package installs and updates with Composer.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("lifecycle", Str("experimental")),
    ("dependencies", List(&[Str("drupal:update")])),
    ("hidden", Bool(true)),
];
