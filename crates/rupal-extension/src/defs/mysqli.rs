//! `mysqli` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/mysqli`.

use crate::Val::{Bool, List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "mysqli",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/mysqli"),
    INFO,
)
.with_help(HelpHook::Class("MysqliHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("MySQLi")),
    ("type", Str("module")),
    ("description", Str("Database driver for MySQLi.")),
    ("version", Str("VERSION")),
    ("package", Str("Core (Experimental)")),
    ("lifecycle", Str("experimental")),
    ("hidden", Bool(true)),
    ("dependencies", List(&[Str("drupal:mysql")])),
];
