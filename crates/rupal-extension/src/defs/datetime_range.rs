//! `datetime_range` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/datetime_range`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "datetime_range",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/datetime_range"),
    INFO,
)
.with_help(HelpHook::Class("DatetimeRangeHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Datetime Range")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides the ability to store end dates."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:datetime")])),
];
