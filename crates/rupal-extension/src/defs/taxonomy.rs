//! `taxonomy` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/taxonomy`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "taxonomy",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/taxonomy"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_permission_callbacks(&[r"Drupal\taxonomy\TaxonomyPermissions::permissions"])
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_contextual_links(CONTEXTUAL_LINKS)
.with_help(HelpHook::Class("TaxonomyHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Taxonomy")),
    ("type", Str("module")),
    ("description", Str("Enables the categorization of content.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    (
        "dependencies",
        List(&[Str("drupal:node"), Str("drupal:text")]),
    ),
    ("configure", Str("entity.taxonomy_vocabulary.collection")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "entity.taxonomy_term.add_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/add",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\taxonomy\Controller\TaxonomyController::addForm"),
            ),
            ("_title", Str("Add term")),
        ],
        requirements: &[(
            "_entity_create_access",
            "taxonomy_term:{taxonomy_vocabulary}",
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.edit_form",
        path: "/taxonomy/term/{taxonomy_term}/edit",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.default")),
            ("_title", Str("Edit term")),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.update"),
            ("taxonomy_term", r"\d+"),
        ],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.delete_form",
        path: "/taxonomy/term/{taxonomy_term}/delete",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.delete")),
            ("_title", Str("Delete term")),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.delete"),
            ("taxonomy_term", r"\d+"),
        ],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.canonical",
        path: "/taxonomy/term/{taxonomy_term}",
        defaults: &[
            ("_entity_view", Str("taxonomy_term.full")),
            ("_title", Str("Taxonomy term")),
            (
                "_title_callback",
                Str(r"\Drupal\taxonomy\Controller\TaxonomyController::termTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.view"),
            ("taxonomy_term", r"\d+"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.collection",
        path: "/admin/structure/taxonomy",
        defaults: &[
            ("_entity_list", Str("taxonomy_vocabulary")),
            ("_title", Str("Taxonomy")),
            ("_title_context", Str("")),
        ],
        requirements: &[(
            "_permission",
            "administer taxonomy+access taxonomy overview",
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.add_form",
        path: "/admin/structure/taxonomy/add",
        defaults: &[
            ("_entity_form", Str("taxonomy_vocabulary.default")),
            ("entity_type_id", Str("taxonomy_vocabulary")),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityController::addTitle"),
            ),
        ],
        requirements: &[("_entity_create_access", "taxonomy_vocabulary")],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.edit_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}",
        defaults: &[
            ("_entity_form", Str("taxonomy_vocabulary.default")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::editTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_vocabulary.update"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "taxonomy_vocabulary",
                Map(&[
                    ("type", Str("entity:taxonomy_vocabulary")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.delete_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/delete",
        defaults: &[
            ("_entity_form", Str("taxonomy_vocabulary.delete")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::deleteTitle"),
            ),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_vocabulary.delete"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "taxonomy_vocabulary",
                Map(&[
                    ("type", Str("entity:taxonomy_vocabulary")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.overview_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/overview",
        defaults: &[
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
            ("_entity_form", Str("taxonomy_vocabulary.overview")),
        ],
        requirements: &[
            (
                "_entity_access",
                "taxonomy_vocabulary.access taxonomy overview",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "taxonomy_vocabulary",
                Map(&[
                    ("with_config_overrides", Bool(true)),
                    ("type", Str("entity:taxonomy_vocabulary")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_vocabulary.reset_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/reset",
        defaults: &[
            ("_entity_form", Str("taxonomy_vocabulary.reset")),
            ("_title", Str("Reset")),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_vocabulary.reset all weights"),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "taxonomy_vocabulary",
                Map(&[
                    ("with_config_overrides", Bool(true)),
                    ("type", Str("entity:taxonomy_vocabulary")),
                    ("converter", Str("paramconverter.entity")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.version_history",
        path: "/taxonomy/term/{taxonomy_term}/revisions",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\VersionHistoryController"),
            ),
            ("_title", Str("Revisions")),
        ],
        requirements: &[("_entity_access", "taxonomy_term.view all revisions")],
        options: &[
            ("entity_type_id", Str("taxonomy_term")),
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "taxonomy_term",
                    Map(&[
                        ("type", Str("entity:taxonomy_term")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.edit_form",
        path: "/taxonomy/term/{taxonomy_term}/edit",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.default")),
            ("_title", Str("Edit term")),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.update"),
            ("taxonomy_term", r"\d+"),
        ],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "taxonomy_term",
                    Map(&[
                        ("type", Str("entity:taxonomy_term")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.delete_form",
        path: "/taxonomy/term/{taxonomy_term}/delete",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.delete")),
            ("_title", Str("Delete term")),
        ],
        requirements: &[
            ("_entity_access", "taxonomy_term.delete"),
            ("taxonomy_term", r"\d+"),
        ],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[(
                    "taxonomy_term",
                    Map(&[
                        ("type", Str("entity:taxonomy_term")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                )]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.add_form",
        path: "/admin/structure/taxonomy/manage/{taxonomy_vocabulary}/add",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\taxonomy\Controller\TaxonomyController::addForm"),
            ),
            ("_title", Str("Add term")),
        ],
        requirements: &[
            (
                "_entity_create_access",
                "taxonomy_term:{taxonomy_vocabulary}",
            ),
            ("taxonomy_vocabulary", r"[\x20-\x7E]+"),
        ],
        options: &[(
            "parameters",
            Map(&[(
                "taxonomy_vocabulary",
                Map(&[
                    ("type", Str("entity:taxonomy_vocabulary")),
                    ("converter", Str("paramconverter.configentity_admin")),
                ]),
            )]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.revision",
        path: "/taxonomy/term/{taxonomy_term}/revision/{taxonomy_term_revision}/view",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\Core\Entity\Controller\EntityRevisionViewController"),
            ),
            (
                "_title_callback",
                Str(r"Drupal\Core\Entity\Controller\EntityRevisionViewController::title"),
            ),
        ],
        requirements: &[("_entity_access", "taxonomy_term_revision.view revision")],
        options: &[(
            "parameters",
            Map(&[
                (
                    "taxonomy_term",
                    Map(&[
                        ("type", Str("entity:taxonomy_term")),
                        ("converter", Str("paramconverter.entity")),
                    ]),
                ),
                (
                    "taxonomy_term_revision",
                    Map(&[
                        ("type", Str("entity_revision:taxonomy_term")),
                        ("converter", Str("paramconverter.entity_revision")),
                    ]),
                ),
            ]),
        )],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.revision_delete_form",
        path: "/taxonomy/term/{taxonomy_term}/revision/{taxonomy_term_revision}/delete",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.revision-delete")),
            ("_title", Str("Delete revision")),
        ],
        requirements: &[("_entity_access", "taxonomy_term_revision.delete revision")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "taxonomy_term",
                        Map(&[
                            ("type", Str("entity:taxonomy_term")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "taxonomy_term_revision",
                        Map(&[
                            ("type", Str("entity_revision:taxonomy_term")),
                            ("converter", Str("paramconverter.entity_revision")),
                        ]),
                    ),
                ]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
    Route {
        name: "entity.taxonomy_term.revision_revert_form",
        path: "/taxonomy/term/{taxonomy_term}/revision/{taxonomy_term_revision}/revert",
        defaults: &[
            ("_entity_form", Str("taxonomy_term.revision-revert")),
            ("_title", Str("Revert revision")),
        ],
        requirements: &[("_entity_access", "taxonomy_term_revision.revert")],
        options: &[
            ("_admin_route", Bool(true)),
            (
                "parameters",
                Map(&[
                    (
                        "taxonomy_term",
                        Map(&[
                            ("type", Str("entity:taxonomy_term")),
                            ("converter", Str("paramconverter.entity")),
                        ]),
                    ),
                    (
                        "taxonomy_term_revision",
                        Map(&[
                            ("type", Str("entity_revision:taxonomy_term")),
                            ("converter", Str("paramconverter.entity_revision")),
                        ]),
                    ),
                ]),
            ),
        ],
        methods: &["GET", "POST"],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer taxonomy",
        title: "Administer vocabularies and terms",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "access taxonomy overview",
        title: "Access the taxonomy vocabulary overview page",
        description: Some("Get an overview of all taxonomy vocabularies."),
        restrict_access: false,
    },
    Permission {
        name: "revert all taxonomy revisions",
        title: "Revert all term revisions",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "delete all taxonomy revisions",
        title: "Delete all term revisions",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view all taxonomy revisions",
        title: "View all term revisions",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view vocabulary labels",
        title: "View vocabulary labels",
        description: None,
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "entity.taxonomy_vocabulary.collection",
    def: &[
        ("title", Str("Taxonomy")),
        ("parent", Str("system.admin_structure")),
        (
            "description",
            Str("Manage tagging, categorization, and classification of your content."),
        ),
        ("route_name", Str("entity.taxonomy_vocabulary.collection")),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.taxonomy_term.canonical",
        def: &[
            ("title", Str("View")),
            ("route_name", Str("entity.taxonomy_term.canonical")),
            ("base_route", Str("entity.taxonomy_term.canonical")),
        ],
    },
    Definition {
        id: "entity.taxonomy_term.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.taxonomy_term.edit_form")),
            ("base_route", Str("entity.taxonomy_term.canonical")),
        ],
    },
    Definition {
        id: "entity.taxonomy_term.delete_form",
        def: &[
            ("title", Str("Delete")),
            ("route_name", Str("entity.taxonomy_term.delete_form")),
            ("base_route", Str("entity.taxonomy_term.canonical")),
        ],
    },
    Definition {
        id: "entity.taxonomy_vocabulary.overview_form",
        def: &[
            ("title", Str("List")),
            (
                "route_name",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
        ],
    },
    Definition {
        id: "entity.taxonomy_vocabulary.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.taxonomy_vocabulary.edit_form")),
            (
                "base_route",
                Str("entity.taxonomy_vocabulary.overview_form"),
            ),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[
    Definition {
        id: "entity.taxonomy_vocabulary.add_form",
        def: &[
            ("route_name", Str("entity.taxonomy_vocabulary.add_form")),
            ("title", Str("Add vocabulary")),
            (
                "appears_on",
                List(&[Str("entity.taxonomy_vocabulary.collection")]),
            ),
        ],
    },
    Definition {
        id: "entity.taxonomy_term.add_form",
        def: &[
            ("route_name", Str("entity.taxonomy_term.add_form")),
            ("title", Str("Add term")),
            (
                "appears_on",
                List(&[Str("entity.taxonomy_vocabulary.overview_form")]),
            ),
        ],
    },
];

const CONTEXTUAL_LINKS: &[Definition] = &[
    Definition {
        id: "entity.taxonomy_term.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("group", Str("taxonomy_term")),
            ("route_name", Str("entity.taxonomy_term.edit_form")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "entity.taxonomy_term.delete_form",
        def: &[
            ("title", Str("Delete")),
            ("group", Str("taxonomy_term")),
            ("route_name", Str("entity.taxonomy_term.delete_form")),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "entity.taxonomy_vocabulary.delete_form",
        def: &[
            ("title", Str("Delete")),
            ("group", Str("taxonomy_vocabulary")),
            ("route_name", Str("entity.taxonomy_vocabulary.delete_form")),
            ("weight", Int(20)),
        ],
    },
];
