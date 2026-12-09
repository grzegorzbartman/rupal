//! `stark` (theme): the definitions of Drupal 12.0.0-rc1 `core/themes/stark`.

use crate::Val::{Bool, Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "stark",
    ExtensionKind::Theme,
    ExtensionPath::Core("themes/stark"),
    INFO,
)
.with_breakpoints(BREAKPOINTS);

const INFO: crate::Pairs = &[
    ("name", Str("Stark")),
    ("type", Str("theme")),
    (
        "description",
        Str(
            "An intentionally plain theme to demonstrate and test default HTML and CSS. Stark should not be used as a base theme. Instead, build a custom theme using the <a href=\"https://www.drupal.org/docs/develop/theming-drupal\">Theming Guide</a> as a reference.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("base theme", Bool(false)),
    ("starterkit", Bool(false)),
];

const BREAKPOINTS: &[Definition] = &[
    Definition {
        id: "stark.mobile",
        def: &[
            ("label", Str("mobile")),
            ("mediaQuery", Str("(min-width: 0px)")),
            ("weight", Int(0)),
            ("multipliers", List(&[Str("1x")])),
        ],
    },
    Definition {
        id: "stark.narrow",
        def: &[
            ("label", Str("narrow")),
            (
                "mediaQuery",
                Str("all and (min-width: 480px) and (max-width: 959px)"),
            ),
            ("weight", Int(1)),
            ("multipliers", List(&[Str("1x")])),
        ],
    },
    Definition {
        id: "stark.wide",
        def: &[
            ("label", Str("wide")),
            ("mediaQuery", Str("all and (min-width: 960px)")),
            ("weight", Int(2)),
            ("multipliers", List(&[Str("1x")])),
        ],
    },
];
