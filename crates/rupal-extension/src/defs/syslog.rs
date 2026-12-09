//! `syslog` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/syslog`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "syslog",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/syslog"),
    INFO,
)
.with_help(HelpHook::Class("SyslogHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Syslog")),
    ("type", Str("module")),
    (
        "description",
        Str("Logs events to the web server's system log."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("system.logging_settings")),
];
