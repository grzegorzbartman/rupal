//! `automated_cron` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/automated_cron`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "automated_cron",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/automated_cron"),
    INFO,
)
.with_help(HelpHook::Class("AutomatedCronHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Automated Cron")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides an automated way to run cron jobs, by executing them at the end of a server response.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("system.cron_settings")),
];
