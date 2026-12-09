//! `rest` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/rest`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Permission};

pub(crate) const EXTENSION: Extension = Extension::new(
    "rest",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/rest"),
    INFO,
)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"Drupal\rest\RestPermissions::permissions"])
.with_cache_bins(&["rest"])
.with_help(HelpHook::Class("RestHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("RESTful Web Services")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides a framework for exposing REST resources."),
    ),
    ("package", Str("Web services")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:serialization")])),
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "administer rest resources",
    title: "Administer REST resource configuration",
    description: None,
    restrict_access: false,
}];
