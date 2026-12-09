//! `pgsql` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/pgsql`.

use crate::Val::{Bool, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "pgsql",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/pgsql"),
    INFO,
)
.with_help(HelpHook::Class("PgsqlHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("PostgreSQL")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides the PostgreSQL database driver."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("container_rebuild_required", Bool(true)),
];
