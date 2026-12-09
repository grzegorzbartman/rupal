//! `link` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/link`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "link",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/link"),
    INFO,
)
.with_help(HelpHook::Class("LinkHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Link")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a field type for internal and external URLs."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:field")])),
];
