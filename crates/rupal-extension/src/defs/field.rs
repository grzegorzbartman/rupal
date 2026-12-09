//! `field` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/field`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "field",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/field"),
    INFO,
)
.with_help(HelpHook::Class("FieldHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Field")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides the capabilities to add fields to entities."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
