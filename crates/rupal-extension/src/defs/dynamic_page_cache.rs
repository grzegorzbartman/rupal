//! `dynamic_page_cache` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/dynamic_page_cache`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "dynamic_page_cache",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/dynamic_page_cache"),
    INFO,
)
.with_cache_bins(&["dynamic_page_cache"])
.with_help(HelpHook::Class("DynamicPageCacheHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Internal Dynamic Page Cache")),
    ("type", Str("module")),
    (
        "description",
        Str("Caches pages, including those with dynamic content, for all users."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
