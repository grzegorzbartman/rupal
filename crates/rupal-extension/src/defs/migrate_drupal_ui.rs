//! `migrate_drupal_ui` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/migrate_drupal_ui`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "migrate_drupal_ui",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/migrate_drupal_ui"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Migrate Drupal UI")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a user interface for migrating from older Drupal versions."),
    ),
    ("package", Str("Migration")),
    ("version", Str("VERSION")),
    ("configure", Str("migrate_drupal_ui.upgrade")),
    (
        "dependencies",
        List(&[
            Str("drupal:migrate"),
            Str("drupal:migrate_drupal"),
            Str("drupal:dblog"),
        ]),
    ),
    ("lifecycle", Str("obsolete")),
    (
        "lifecycle_link",
        Str("https://www.drupal.org/node/3223395#s-migrate-drupal-ui"),
    ),
];
