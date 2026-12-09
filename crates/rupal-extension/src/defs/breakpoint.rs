//! `breakpoint` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/breakpoint`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "breakpoint",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/breakpoint"),
    INFO,
)
.with_help(HelpHook::Class("BreakpointHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Breakpoint")),
    ("type", Str("module")),
    (
        "description",
        Str("Manages breakpoints and breakpoint groups for responsive designs."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
