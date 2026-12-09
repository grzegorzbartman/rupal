//! `mysql` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/mysql`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "mysql",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/mysql"),
    INFO,
)
.with_help(HelpHook::Class("MysqlHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("MySQL")),
    ("type", Str("module")),
    ("description", Str("Provides the MySQL database driver.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
