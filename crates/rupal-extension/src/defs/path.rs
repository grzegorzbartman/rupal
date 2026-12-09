//! `path` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/path`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission};

pub(crate) const EXTENSION: Extension = Extension::new(
    "path",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/path"),
    INFO,
)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("PathHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Path")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to create custom URLs for existing paths on the site."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("entity.path_alias.collection")),
    ("dependencies", List(&[Str("drupal:path_alias")])),
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer url aliases",
        title: "Administer URL aliases",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "create url aliases",
        title: "Create and edit URL aliases",
        description: None,
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.path_alias.collection",
    def: &[
        ("title", Str("URL aliases")),
        ("description", Str("Add custom URLs to existing paths.")),
        ("route_name", Str("entity.path_alias.collection")),
        ("parent", Str("system.admin_config_search")),
        ("weight", Int(-5)),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "entity.path_alias.collection",
    def: &[
        ("title", Str("List")),
        ("route_name", Str("entity.path_alias.collection")),
        ("base_route", Str("entity.path_alias.collection")),
    ],
}];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "entity.path_alias.add_form",
    def: &[
        ("route_name", Str("entity.path_alias.add_form")),
        ("title", Str("Add alias")),
        ("appears_on", List(&[Str("entity.path_alias.collection")])),
    ],
}];
