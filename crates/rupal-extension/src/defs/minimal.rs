//! `minimal` (profile): the definitions of Drupal 12.0.0-rc1 `core/profiles/minimal`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "minimal",
    ExtensionKind::Profile,
    ExtensionPath::Core("profiles/minimal"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Minimal")),
    ("type", Str("profile")),
    (
        "description",
        Str(
            "Build a custom site without pre-configured functionality. Suitable for advanced users.",
        ),
    ),
    ("version", Str("VERSION")),
    (
        "install",
        List(&[
            Str("node"),
            Str("block"),
            Str("dblog"),
            Str("page_cache"),
            Str("dynamic_page_cache"),
        ]),
    ),
    ("themes", List(&[Str("stark")])),
];
