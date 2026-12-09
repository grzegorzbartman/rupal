//! `sqlite` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/sqlite`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "sqlite",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/sqlite"),
    INFO,
)
.with_help(HelpHook::Class("SqliteHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("SQLite")),
    ("type", Str("module")),
    ("description", Str("Provides the SQLite database driver.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
