//! `text` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/text`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "text",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/text"),
    INFO,
)
.with_help(HelpHook::Class("TextHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Text")),
    ("type", Str("module")),
    (
        "description",
        Str("Defines field types for short and long text with optional summaries."),
    ),
    ("package", Str("Field types")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:field"), Str("drupal:filter")]),
    ),
];
