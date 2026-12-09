//! `navigation` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/navigation`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{
    Component, Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission,
    RemovedHook, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "navigation",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/navigation"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_icon_packs(ICON_PACKS)
.with_components(COMPONENTS)
.with_help(HelpHook::Class("NavigationHooks"))
.with_removed_hooks(&[RemovedHook {
    hook: "help",
    class: "LayoutBuilderHooks",
    method: "help",
}]);

const INFO: crate::Pairs = &[
    ("name", Str("Navigation")),
    (
        "description",
        Str("Provides a sidebar navigation for site administration."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("configure", Str("navigation.settings")),
    ("type", Str("module")),
    (
        "dependencies",
        List(&[
            Str("drupal:block"),
            Str("drupal:file"),
            Str("drupal:layout_builder"),
        ]),
    ),
];

const ROUTES: &[Route] = &[
    Route {
        name: "navigation.settings",
        path: "/admin/config/user-interface/navigation/settings",
        defaults: &[
            ("_title", Str("Navigation settings")),
            ("_form", Str(r"Drupal\navigation\Form\SettingsForm")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "layout_builder.navigation.view",
        path: "/admin/config/user-interface/navigation-block",
        defaults: &[
            ("section_storage_type", Str("navigation")),
            ("section_storage", Str("")),
            (
                "_title_callback",
                Str(r"\Drupal\layout_builder\Controller\LayoutBuilderController::title"),
            ),
            ("_form", Str(r"Drupal\navigation\Form\LayoutForm")),
        ],
        requirements: &[("_layout_builder_access", "view")],
        options: &[
            (
                "parameters",
                Map(&[(
                    "section_storage",
                    Map(&[
                        ("layout_builder_tempstore", Bool(true)),
                        ("converter", Str("layout_builder.param_converter")),
                    ]),
                )]),
            ),
            ("_layout_builder", Bool(true)),
        ],
        source: RouteSource::Dynamic,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "access navigation",
        title: "Access navigation bar",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "configure navigation layout",
        title: "Configure navigation layout",
        description: None,
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "navigation.settings",
        def: &[
            ("title", Str("Navigation settings")),
            ("description", Str("Manage navigation settings.")),
            ("route_name", Str("navigation.settings")),
            ("parent", Str("system.admin_config_ui")),
        ],
    },
    Definition {
        id: "navigation_block.admin_display",
        def: &[
            ("title", Str("Navigation blocks")),
            ("parent", Str("system.admin_config_ui")),
            ("description", Str("Manage navigation blocks.")),
            ("route_name", Str("layout_builder.navigation.view")),
        ],
    },
    Definition {
        id: "navigation.user_links.user.page",
        def: &[
            ("title", Str("View profile")),
            ("weight", Int(-10)),
            ("route_name", Str("user.page")),
            ("menu_name", Str("navigation-user-links")),
        ],
    },
    Definition {
        id: "navigation.user_links.user.edit",
        def: &[
            ("title", Str("Edit profile")),
            ("weight", Int(0)),
            ("route_name", Str("user.edit")),
            ("menu_name", Str("navigation-user-links")),
        ],
    },
    Definition {
        id: "navigation.user_links.user.logout",
        def: &[
            ("title", Str("Log out")),
            ("weight", Int(10)),
            ("route_name", Str("user.logout")),
            ("menu_name", Str("navigation-user-links")),
        ],
    },
];

const ICON_PACKS: &[Definition] = &[Definition {
    id: "navigation",
    def: &[
        ("enabled", Bool(true)),
        ("label", Str("Drupal Navigation")),
        (
            "description",
            Str("Icons available within Drupal Navigation module."),
        ),
        ("version", Str("11.x")),
        (
            "license",
            Map(&[
                ("name", Str("GPL2-or-later")),
                (
                    "url",
                    Str("https://api.drupal.org/api/drupal/core%21LICENSE.txt/11.x"),
                ),
                ("gpl-compatible", Bool(true)),
            ]),
        ),
        ("extractor", Str("svg")),
        (
            "config",
            Map(&[("sources", List(&[Str("assets/icons/*.svg")]))]),
        ),
        (
            "settings",
            Map(&[
                (
                    "size",
                    Map(&[
                        ("title", Str("Size")),
                        ("description", Str("Set a size for this icon.")),
                        ("type", Str("integer")),
                        ("default", Int(20)),
                    ]),
                ),
                (
                    "class",
                    Map(&[
                        ("title", Str("Class")),
                        ("description", Str("Set a class for this icon.")),
                        ("type", Str("string")),
                        ("default", Str("")),
                    ]),
                ),
            ]),
        ),
        (
            "template",
            Str(
                "<svg\n  {{ attributes\n      .setAttribute('viewBox', attributes.viewBox|default('0 0 24 24'))\n      .setAttribute('class', class)\n      .setAttribute('width', size|default('20'))\n      .setAttribute('height', size|default('20'))\n      .setAttribute('aria-hidden', 'true')\n  }}\n>\n  {{ content }}\n</svg>\n",
            ),
        ),
    ],
}];

const COMPONENTS: &[Component] = &[
    Component {
        name: "badge",
        dir: "components/badge",
        def: &[
            ("name", Str("Badge")),
            ("status", Str("stable")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[(
                            "status",
                            Map(&[
                                ("type", Str("string")),
                                ("default", Str("info")),
                                ("enum", List(&[Str("info"), Str("success")])),
                                (
                                    "meta:enum",
                                    Map(&[
                                        ("info", Str("Information")),
                                        ("success", Str("Success")),
                                    ]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[(
                    "label",
                    Map(&[("type", Str("string")), ("description", Str("Label text"))]),
                )]),
            ),
        ],
    },
    Component {
        name: "toolbar-button",
        dir: "components/toolbar-button",
        def: &[
            ("name", Str("Toolbar button")),
            ("status", Str("stable")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "action",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("Action")),
                                    ("description", Str("Hidden button action text.")),
                                ]),
                            ),
                            (
                                "modifiers",
                                Map(&[
                                    ("type", Str("array")),
                                    ("title", Str("Modifier classes.")),
                                    (
                                        "description",
                                        Str(
                                            "Button modifiers. https://en.bem.info/methodology/css/#modifiers",
                                        ),
                                    ),
                                    (
                                        "items",
                                        Map(&[
                                            ("type", Str("string")),
                                            (
                                                "enum",
                                                List(&[
                                                    Str("collapsible"),
                                                    Str("dark"),
                                                    Str("expand--down"),
                                                    Str("expand--side"),
                                                    Str("large"),
                                                    Str("non-interactive"),
                                                    Str("primary"),
                                                    Str("small-offset"),
                                                    Str("weight--400"),
                                                ]),
                                            ),
                                            (
                                                "meta:enum",
                                                Map(&[
                                                    ("collapsible", Str("Collapsible")),
                                                    ("dark", Str("Dark")),
                                                    ("expand--down", Str("Expands down")),
                                                    ("expand--side", Str("Expands to the side")),
                                                    ("large", Str("Large")),
                                                    ("non-interactive", Str("Non-Interactive")),
                                                    ("primary", Str("Primary")),
                                                    ("small-offset", Str("Small offset")),
                                                    ("weight--400", Str("Weight 400")),
                                                ]),
                                            ),
                                            (
                                                "x-translation-context",
                                                Str("Toolbar button modifiers"),
                                            ),
                                        ]),
                                    ),
                                ]),
                            ),
                            (
                                "extra_classes",
                                Map(&[
                                    ("type", Str("array")),
                                    ("title", Str("Extra classes.")),
                                    (
                                        "description",
                                        Str(
                                            "External modifiers added from the placement context. https://en.bem.info/methodology/css/#mixes",
                                        ),
                                    ),
                                    ("items", Map(&[("type", Str("string"))])),
                                ]),
                            ),
                            (
                                "html_tag",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("HTML tag")),
                                    ("enum", List(&[Str("a"), Str("button"), Str("span")])),
                                    (
                                        "meta:enum",
                                        Map(&[
                                            ("a", Str("Link")),
                                            ("button", Str("Button")),
                                            ("span", Str("Inline")),
                                        ]),
                                    ),
                                    ("x-translation-context", Str("HTML tag")),
                                    ("default", Str("button")),
                                ]),
                            ),
                            (
                                "icon",
                                Map(&[
                                    ("title", Str("Icon")),
                                    ("type", Str("object")),
                                    (
                                        "properties",
                                        Map(&[
                                            (
                                                "pack_id",
                                                Map(&[
                                                    ("title", Str("Icon Pack")),
                                                    ("type", Str("string")),
                                                    ("default", Str("navigation")),
                                                ]),
                                            ),
                                            (
                                                "icon_id",
                                                Map(&[
                                                    ("title", Str("Icon ID")),
                                                    ("type", Str("string")),
                                                ]),
                                            ),
                                            (
                                                "settings",
                                                Map(&[
                                                    ("title", Str("Icon Settings")),
                                                    ("type", Str("object")),
                                                    (
                                                        "default",
                                                        Map(&[
                                                            ("class", Str("toolbar-button__icon")),
                                                            ("size", Int(20)),
                                                        ]),
                                                    ),
                                                ]),
                                            ),
                                        ]),
                                    ),
                                    ("required", List(&[Str("icon_id")])),
                                ]),
                            ),
                            (
                                "text",
                                Map(&[
                                    ("title", Str("Text")),
                                    ("description", Str("Text of button.")),
                                    ("type", Str("string")),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[(
                    "content",
                    Map(&[
                        ("title", Str("Content")),
                        ("description", Str("Content of button.")),
                    ]),
                )]),
            ),
        ],
    },
    Component {
        name: "title",
        dir: "components/title",
        def: &[
            ("name", Str("Title")),
            ("status", Str("stable")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "modifiers",
                                Map(&[
                                    ("type", Str("array")),
                                    ("title", Str("Modifier classes.")),
                                    (
                                        "description",
                                        Str(
                                            "Title modifiers. https://en.bem.info/methodology/css/#modifiers",
                                        ),
                                    ),
                                    (
                                        "items",
                                        Map(&[
                                            ("type", Str("string")),
                                            ("enum", List(&[Str("ellipsis"), Str("xs")])),
                                            (
                                                "meta:enum",
                                                Map(&[
                                                    ("ellipsis", Str("Ellipsis")),
                                                    ("xs", Str("Extra-small")),
                                                ]),
                                            ),
                                        ]),
                                    ),
                                ]),
                            ),
                            (
                                "extra_classes",
                                Map(&[
                                    ("type", Str("array")),
                                    ("title", Str("Extra classes.")),
                                    (
                                        "description",
                                        Str(
                                            "External modifiers added from the placement context. https://en.bem.info/methodology/css/#mixes",
                                        ),
                                    ),
                                    ("items", Map(&[("type", Str("string"))])),
                                ]),
                            ),
                            (
                                "html_tag",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("HTML tag for title")),
                                    (
                                        "enum",
                                        List(&[
                                            Str("h1"),
                                            Str("h2"),
                                            Str("h3"),
                                            Str("h4"),
                                            Str("h5"),
                                            Str("h6"),
                                            Str("span"),
                                        ]),
                                    ),
                                    (
                                        "meta:enum",
                                        Map(&[
                                            ("h1", Str("Heading 1")),
                                            ("h2", Str("Heading 2")),
                                            ("h3", Str("Heading 3")),
                                            ("h4", Str("Heading 4")),
                                            ("h5", Str("Heading 5")),
                                            ("h6", Str("Heading 6")),
                                            ("span", Str("Inline")),
                                        ]),
                                    ),
                                    ("x-translation-context", Str("HTML tag")),
                                    ("default", Str("h2")),
                                ]),
                            ),
                            (
                                "icon",
                                Map(&[("title", Str("Icon")), ("type", Str("string"))]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[(
                    "content",
                    Map(&[
                        ("title", Str("Content")),
                        ("description", Str("Content of title.")),
                    ]),
                )]),
            ),
        ],
    },
    Component {
        name: "message",
        dir: "components/message",
        def: &[
            ("name", Str("Message")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "type",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("Message Type")),
                                    ("default", Str("status")),
                                    ("enum", List(&[Str("error"), Str("status"), Str("warning")])),
                                ]),
                            ),
                            (
                                "url",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("Message URL")),
                                    ("format", Str("iri-reference")),
                                ]),
                            ),
                            (
                                "content",
                                Map(&[("type", Str("string")), ("title", Str("Message Content"))]),
                            ),
                        ]),
                    ),
                ]),
            ),
        ],
    },
];
