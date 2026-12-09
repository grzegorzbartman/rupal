//! `mailer` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/mailer`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "mailer",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/mailer"),
    INFO,
)
.with_help(HelpHook::Class("MailerHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Mailer")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides an experimental API to build and deliver email messages."),
    ),
    ("package", Str("Core (Experimental)")),
    ("lifecycle", Str("experimental")),
    ("version", Str("VERSION")),
];
