//! `serialization` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/serialization`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "serialization",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/serialization"),
    INFO,
)
.with_help(HelpHook::Class("SerializationHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Serialization")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a service for converting data to and from formats such as JSON and XML."),
    ),
    ("package", Str("Web services")),
    ("version", Str("VERSION")),
];
