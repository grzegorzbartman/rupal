//! `layout_discovery` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/layout_discovery`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "layout_discovery",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/layout_discovery"),
    INFO,
)
.with_help(HelpHook::Class("LayoutDiscoveryHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Layout Discovery")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a way for modules or themes to register layouts."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
