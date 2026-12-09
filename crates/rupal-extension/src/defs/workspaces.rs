//! `workspaces` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/workspaces`.

use crate::Val::{List, Str};
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook, Permission};

pub(crate) const EXTENSION: Extension = Extension::new(
    "workspaces",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/workspaces"),
    INFO,
)
.with_permissions(PERMISSIONS)
.with_help(HelpHook::Class("WorkspacesHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Workspaces")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides an API for staging and previewing content in a full site context."),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("dependencies", List(&[Str("drupal:user")])),
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer workspaces",
        title: "Administer workspaces",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "create workspace",
        title: "Create a new workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view own workspace",
        title: "View own workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view any workspace",
        title: "View any workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "edit own workspace",
        title: "Edit own workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "edit any workspace",
        title: "Edit any workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete own workspace",
        title: "Delete own workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete any workspace",
        title: "Delete any workspace",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "bypass entity access own workspace",
        title: "Bypass content entity access in own workspace",
        description: Some(
            "Allow all Edit/Update/Delete permissions for all content entities in a workspace owned by the user.",
        ),
        restrict_access: true,
    },
];
