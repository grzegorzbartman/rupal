//! `demo_umami_content` (module): the definitions of Drupal 12.0.0-rc1 `core/profiles/demo_umami/modules/demo_umami_content`.

use crate::Val::{Bool, List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "demo_umami_content",
    ExtensionKind::Module,
    ExtensionPath::Core("profiles/demo_umami/modules/demo_umami_content"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Umami demo: Content")),
    (
        "description",
        Str("Imports the content for the Umami demo."),
    ),
    ("type", Str("module")),
    ("version", Str("VERSION")),
    ("package", Str("Core (Experimental)")),
    ("lifecycle", Str("experimental")),
    ("hidden", Bool(true)),
    (
        "dependencies",
        List(&[
            Str("drupal:field"),
            Str("drupal:file"),
            Str("drupal:image"),
            Str("drupal:node"),
            Str("drupal:options"),
            Str("drupal:path"),
            Str("drupal:taxonomy"),
            Str("drupal:text"),
            Str("drupal:user"),
        ]),
    ),
];
