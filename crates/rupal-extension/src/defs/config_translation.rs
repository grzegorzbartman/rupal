//! `config_translation` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/config_translation`.

use crate::Val::{Int, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "config_translation",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/config_translation"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("ConfigTranslationHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Configuration Translation")),
    ("type", Str("module")),
    (
        "description",
        Str("Allows users to translate configuration text."),
    ),
    ("package", Str("Multilingual")),
    ("version", Str("VERSION")),
    ("configure", Str("config_translation.mapper_list")),
    ("dependencies", List(&[Str("drupal:locale")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "config_translation.mapper_list",
        path: "/admin/config/regional/config-translation",
        defaults: &[
            ("_title", Str("Configuration translation")),
            (
                "_controller",
                Str(r"\Drupal\config_translation\Controller\ConfigTranslationMapperList::render"),
            ),
        ],
        requirements: &[("_permission", "translate configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "config_translation.entity_list",
        path: "/admin/config/regional/config-translation/{mapper_id}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\config_translation\Controller\ConfigTranslationListController::listing"),
        )],
        requirements: &[("_permission", "translate configuration")],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "translate configuration",
    title: "Translate configuration",
    description: Some(
        "Translate any configuration including those shipped with modules and themes.",
    ),
    restrict_access: true,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "config_translation.mapper_list",
    def: &[
        ("title", Str("Configuration translation")),
        ("parent", Str("system.admin_config_regional")),
        ("description", Str("Translate the configuration.")),
        ("route_name", Str("config_translation.mapper_list")),
        ("weight", Int(30)),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "config_translation.local_tasks",
    def: &[
        (
            "deriver",
            Str(r"Drupal\config_translation\Plugin\Derivative\ConfigTranslationLocalTasks"),
        ),
        ("weight", Int(100)),
    ],
}];

const CONTEXTUAL_LINKS: &[Definition] = &[Definition {
    id: "config_translation.contextual_links",
    def: &[
        (
            "deriver",
            Str(r"Drupal\config_translation\Plugin\Derivative\ConfigTranslationContextualLinks"),
        ),
        ("weight", Int(100)),
    ],
}];
