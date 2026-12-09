//! `layout_builder_expose_all_field_blocks` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/layout_builder/modules/layout_builder_expose_all_field_blocks`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "layout_builder_expose_all_field_blocks",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/layout_builder/modules/layout_builder_expose_all_field_blocks"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Layout Builder Expose All Field Blocks")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "When enabled, this module exposes all fields for all entity view displays. When disabled, only entity type bundles that have layout builder enabled will have their fields exposed. Enabling this module could significantly decrease performance on sites with a large number of entity types and bundles.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:layout_builder")])),
    ("lifecycle", Str("obsolete")),
    (
        "lifecycle_link",
        Str("https://www.drupal.org/node/3223395#s-layout-builder-expose-all-field-blocks"),
    ),
];
