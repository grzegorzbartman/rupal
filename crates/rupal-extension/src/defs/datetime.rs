//! `datetime` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/datetime`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "datetime",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/datetime"),
    INFO,
)
.with_help(HelpHook::Class("DatetimeHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Datetime")),
    ("type", Str("module")),
    (
        "description",
        Str("Defines field types for storing dates and times."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:field")])),
];
