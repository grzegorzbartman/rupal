//! `options` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/options`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "options",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/options"),
    INFO,
)
.with_help(HelpHook::Class("OptionsHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Options")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Defines field types with select lists, checkboxes, and radio buttons to select values from fixed lists of options.",
        ),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:field"), Str("drupal:text")]),
    ),
];
