//! `page_cache` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/page_cache`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "page_cache",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/page_cache"),
    INFO,
)
.with_cache_bins(&["page"])
.with_help(HelpHook::Class("PageCacheHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Internal Page Cache")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Caches pages for anonymous users and can be used when external page cache is not available.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
];
