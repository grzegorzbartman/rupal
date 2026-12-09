//! `content_translation` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/content_translation`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission};

pub(crate) const EXTENSION: Extension = Extension::new(
    "content_translation",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/content_translation"),
    INFO,
)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[
    r"\Drupal\content_translation\ContentTranslationPermissions::contentPermissions",
])
.with_local_tasks(LOCAL_TASKS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("ContentTranslationHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Content Translation")),
    ("type", Str("module")),
    ("description", Str("Allows users to translate content.")),
    ("dependencies", List(&[Str("drupal:language")])),
    ("package", Str("Multilingual")),
    ("version", Str("VERSION")),
    ("configure", Str("language.content_settings_page")),
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer content translation",
        title: "Administer translation settings",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "create content translations",
        title: "Create translations",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "update content translations",
        title: "Edit translations",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete content translations",
        title: "Delete translations",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "translate any entity",
        title: "Translate any entity",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "translate editable entities",
        title: "Manage translations for any entity that the user can edit",
        description: None,
        restrict_access: false,
    },
];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "content_translation.local_tasks",
    def: &[
        (
            "deriver",
            Str(r"Drupal\content_translation\Plugin\Derivative\ContentTranslationLocalTasks"),
        ),
        ("weight", Int(100)),
    ],
}];

const CONTEXTUAL_LINKS: &[Definition] = &[Definition {
    id: "content_translation.contextual_links",
    def: &[
        (
            "deriver",
            Str(r"Drupal\content_translation\Plugin\Derivative\ContentTranslationContextualLinks"),
        ),
        ("weight", Int(2)),
    ],
}];
