//! `starterkit_theme` (theme): the definitions of Drupal 12.0.0-rc1 `core/themes/starterkit_theme`.

use crate::Val::{Bool, Str};
#[cfg(feature = "drupal-themes")]
use crate::Val::{List, Map};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "starterkit_theme",
    ExtensionKind::Theme,
    ExtensionPath::Core("themes/starterkit_theme"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Starterkit theme")),
    ("type", Str("theme")),
    ("base theme", Bool(false)),
    ("hidden", Bool(true)),
    ("version", Str("VERSION")),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries",
        List(&[
            Str("starterkit_theme/base"),
            Str("starterkit_theme/messages"),
            Str("core/normalize"),
        ]),
    ),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries-extend",
        Map(&[
            ("user/drupal.user", List(&[Str("starterkit_theme/user")])),
            (
                "core/drupal.dropbutton",
                List(&[Str("starterkit_theme/dropbutton")]),
            ),
            (
                "core/drupal.dialog",
                List(&[Str("starterkit_theme/dialog")]),
            ),
            ("file/drupal.file", List(&[Str("starterkit_theme/file")])),
            (
                "core/drupal.item-list",
                List(&[Str("starterkit_theme/item-list")]),
            ),
            (
                "core/drupal.progress",
                List(&[Str("starterkit_theme/progress")]),
            ),
            (
                "core/drupal.tablesort",
                List(&[Str("starterkit_theme/drupal.tablesort")]),
            ),
        ]),
    ),
];
