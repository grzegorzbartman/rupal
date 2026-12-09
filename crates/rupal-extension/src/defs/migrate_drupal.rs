//! `migrate_drupal` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/migrate_drupal`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "migrate_drupal",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/migrate_drupal"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Migrate Drupal")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a framework to migrate data from previous versions of Drupal into the site."),
    ),
    ("package", Str("Migration")),
    ("version", Str("VERSION")),
    ("lifecycle", Str("obsolete")),
    (
        "lifecycle_link",
        Str("https://www.drupal.org/node/3223395#s-migrate-drupal"),
    ),
    (
        "dependencies",
        List(&[Str("drupal:migrate"), Str("drupal:phpass")]),
    ),
];
