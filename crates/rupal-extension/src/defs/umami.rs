//! `umami` (theme): the definitions of Drupal 12.0.0-rc1 `core/profiles/demo_umami/themes/umami`.

use crate::Val::{Bool, Int, List, Map, Str};
use crate::{Component, Definition, Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "umami",
    ExtensionKind::Theme,
    ExtensionPath::Core("profiles/demo_umami/themes/umami"),
    INFO,
)
.with_breakpoints(BREAKPOINTS)
.with_components(COMPONENTS);

const INFO: crate::Pairs = &[
    ("name", Str("Umami")),
    ("type", Str("theme")),
    ("base theme", Bool(false)),
    (
        "description",
        Str("The theme used for the Umami food magazine demonstration site."),
    ),
    ("version", Str("VERSION")),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries",
        List(&[
            Str("umami/classy.base"),
            Str("core/normalize"),
            Str("core/drupal.message"),
            Str("umami/global"),
        ]),
    ),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries-extend",
        Map(&[
            ("core/drupal.message", List(&[Str("umami/messages")])),
            ("core/drupal.dialog", List(&[Str("umami/classy.dialog")])),
            (
                "core/drupal.dropbutton",
                List(&[Str("umami/classy.dropbutton")]),
            ),
            (
                "core/drupal.progress",
                List(&[Str("umami/classy.progress")]),
            ),
            ("file/drupal.file", List(&[Str("umami/classy.file")])),
            ("filter/drupal.filter.admin", List(&[Str("umami/filter")])),
            ("filter/drupal.filter", List(&[Str("umami/filter")])),
            (
                "media/media_embed_ckeditor_theme",
                List(&[Str("umami/classy.media_embed_ckeditor_theme")]),
            ),
            (
                "media_library/view",
                List(&[Str("umami/classy.media_library")]),
            ),
            (
                "media_library/widget",
                List(&[Str("umami/classy.media_library")]),
            ),
            ("user/drupal.user", List(&[Str("umami/user")])),
            (
                "node/drupal.node.preview",
                List(&[Str("umami/drupal.node.preview")]),
            ),
        ]),
    ),
    (
        "regions",
        Map(&[
            ("pre_header", Str("Pre-header")),
            ("header", Str("Header")),
            ("highlighted", Str("Highlighted")),
            ("tabs", Str("Tabs")),
            ("banner_top", Str("Banner Top")),
            ("breadcrumbs", Str("Breadcrumbs")),
            ("page_title", Str("Page Title")),
            ("content", Str("Content")),
            ("sidebar", Str("Sidebar")),
            ("content_bottom", Str("Content Bottom")),
            ("footer", Str("Footer")),
            ("bottom", Str("Bottom")),
            ("page_top", Str("Page top")),
            ("page_bottom", Str("Page bottom")),
        ]),
    ),
];

const BREAKPOINTS: &[Definition] = &[
    Definition {
        id: "umami.mobile",
        def: &[
            ("label", Str("mobile")),
            ("mediaQuery", Str("")),
            ("weight", Int(0)),
            ("multipliers", List(&[Str("1x"), Str("2x")])),
        ],
    },
    Definition {
        id: "umami.narrow",
        def: &[
            ("label", Str("narrow")),
            ("mediaQuery", Str("all and (min-width: 768px)")),
            ("weight", Int(1)),
            ("multipliers", List(&[Str("1x"), Str("2x")])),
        ],
    },
    Definition {
        id: "umami.wide",
        def: &[
            ("label", Str("wide")),
            ("mediaQuery", Str("all and (min-width: 960px)")),
            ("weight", Int(2)),
            ("multipliers", List(&[Str("1x"), Str("2x")])),
        ],
    },
    Definition {
        id: "umami.hero_tiny",
        def: &[
            ("label", Str("Hero tiny")),
            ("mediaQuery", Str("all")),
            ("weight", Int(0)),
        ],
    },
    Definition {
        id: "umami.hero_medium",
        def: &[
            ("label", Str("Hero medium")),
            (
                "mediaQuery",
                Str("all and (min-width: 500px) and (max-width: 800px)"),
            ),
            ("weight", Int(1)),
        ],
    },
    Definition {
        id: "umami.hero_large",
        def: &[
            ("label", Str("Hero large")),
            (
                "mediaQuery",
                Str("all and (min-width: 800px) and (max-width: 1400px)"),
            ),
            ("weight", Int(2)),
        ],
    },
    Definition {
        id: "umami.hero_wide",
        def: &[
            ("label", Str("Hero wide")),
            ("mediaQuery", Str("all and (min-width: 1400px)")),
            ("weight", Int(3)),
        ],
    },
];

const COMPONENTS: &[Component] = &[
    Component {
        name: "badge",
        dir: "components/badge",
        def: &[
            ("name", Str("Umami Badge")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Wrapper attributes.")),
                                ]),
                            ),
                            (
                                "icon",
                                Map(&[
                                    ("type", Str("string")),
                                    ("description", Str("Icon Name")),
                                    (
                                        "enum",
                                        List(&[
                                            Str("knife"),
                                            Str("timer"),
                                            Str("serves"),
                                            Str("difficulty"),
                                        ]),
                                    ),
                                    (
                                        "meta:enum",
                                        Map(&[
                                            ("knife", Str("Knife")),
                                            ("timer", Str("Timer")),
                                            ("serves", Str("Serves")),
                                            ("difficulty", Str("Difficulty")),
                                        ]),
                                    ),
                                    ("x-translation-context", Str("Umami recipes icon names")),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    (
                        "label",
                        Map(&[("type", Str("string")), ("description", Str("Label text"))]),
                    ),
                    (
                        "text",
                        Map(&[("type", Str("string")), ("description", Str("Text"))]),
                    ),
                ]),
            ),
        ],
    },
    Component {
        name: "title",
        dir: "components/title",
        def: &[
            ("name", Str("Title")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Wrapper attributes.")),
                                ]),
                            ),
                            ("label", Map(&[("type", Str("string"))])),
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
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    (
                        "title_prefix",
                        Map(&[("type", Str("object")), ("title", Str("Title prefix"))]),
                    ),
                    (
                        "title_suffix",
                        Map(&[("type", Str("object")), ("title", Str("Title suffix"))]),
                    ),
                ]),
            ),
        ],
    },
    Component {
        name: "header",
        dir: "components/header",
        def: &[
            ("name", Str("Umami header")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Wrapper attributes.")),
                                ]),
                            ),
                            ("label", Map(&[("type", Str("string"))])),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    ("logo", Map(&[("title", Str("Logo"))])),
                    ("dropdown", Map(&[("title", Str("Dropdown"))])),
                ]),
            ),
            #[cfg(feature = "drupal-themes")]
            (
                "libraryOverrides",
                Map(&[(
                    "dependencies",
                    List(&[Str("core/drupal"), Str("core/once")]),
                )]),
            ),
        ],
    },
    Component {
        name: "card",
        dir: "components/card",
        def: &[
            ("name", Str("Card")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Wrapper attributes.")),
                                ]),
                            ),
                            (
                                "html_tag",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("HTML tag for wrapper")),
                                    ("enum", List(&[Str("article"), Str("div")])),
                                    (
                                        "meta:enum",
                                        Map(&[
                                            ("article", Str("Article")),
                                            ("div", Str("Container")),
                                        ]),
                                    ),
                                    ("x-translation-context", Str("HTML tag")),
                                    ("default", Str("article")),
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
                        ("required", Bool(true)),
                        ("description", Str("The card content.")),
                    ]),
                )]),
            ),
        ],
    },
    Component {
        name: "branding",
        dir: "components/branding",
        def: &[
            ("name", Str("Branding")),
            ("status", Str("experimental")),
            ("group", Str("Navigation")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Wrapper attributes.")),
                                ]),
                            ),
                            (
                                "site_logo",
                                Map(&[("type", Str("string")), ("format", Str("iri-reference"))]),
                            ),
                            (
                                "url",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("Branding url")),
                                    ("format", Str("iri-reference")),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    ("site_name", Map(&[("type", Str("string"))])),
                    ("site_slogan", Map(&[("type", Str("string"))])),
                ]),
            ),
        ],
    },
    Component {
        name: "disclaimer",
        dir: "components/disclaimer",
        def: &[
            ("name", Str("Disclaimer")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[(
                            "attributes",
                            Map(&[
                                ("type", Str(r"Drupal\Core\Template\Attribute")),
                                ("title", Str("Attributes")),
                                ("description", Str("Wrapper attributes.")),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    (
                        "disclaimer",
                        Map(&[
                            ("type", Str("string")),
                            ("description", Str("Disclaimer text")),
                        ]),
                    ),
                    (
                        "copyright",
                        Map(&[
                            ("type", Str("string")),
                            ("description", Str("Copyright text of Disclaimer")),
                            ("examples", List(&[Str("Terms & Conditions")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Component {
        name: "read-more",
        dir: "components/read-more",
        def: &[
            ("name", Str("Read More")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    ("required", List(&[Str("url")])),
                    (
                        "properties",
                        Map(&[
                            (
                                "attributes",
                                Map(&[
                                    ("type", Str(r"Drupal\Core\Template\Attribute")),
                                    ("title", Str("Attributes")),
                                    ("description", Str("Link attributes.")),
                                ]),
                            ),
                            (
                                "url",
                                Map(&[
                                    ("type", Str("string")),
                                    ("title", Str("Read More url")),
                                    ("format", Str("iri-reference")),
                                ]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    (
                        "a11y",
                        Map(&[
                            ("type", Str("string")),
                            ("title", Str("Read More screen reader text")),
                        ]),
                    ),
                    (
                        "text",
                        Map(&[("type", Str("string")), ("title", Str("Read More text"))]),
                    ),
                ]),
            ),
        ],
    },
    Component {
        name: "footer-block",
        dir: "components/footer-block",
        def: &[
            ("name", Str("Footer Block")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[(
                            "attributes",
                            Map(&[
                                ("type", Str(r"Drupal\Core\Template\Attribute")),
                                ("title", Str("Attributes")),
                                ("description", Str("Wrapper attributes.")),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    ("content", Map(&[("title", Str("Content"))])),
                    ("image", Map(&[("title", Str("Image"))])),
                ]),
            ),
        ],
    },
    Component {
        name: "banner",
        dir: "components/banner",
        def: &[
            ("name", Str("Banner")),
            ("status", Str("experimental")),
            (
                "props",
                Map(&[
                    ("type", Str("object")),
                    (
                        "properties",
                        Map(&[(
                            "attributes",
                            Map(&[
                                ("type", Str(r"Drupal\Core\Template\Attribute")),
                                ("title", Str("Attributes")),
                                ("description", Str("Banner attributes.")),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "slots",
                Map(&[
                    (
                        "content",
                        Map(&[
                            ("title", Str("Content")),
                            ("description", Str("This is the banner content")),
                        ]),
                    ),
                    (
                        "image",
                        Map(&[
                            ("title", Str("Image")),
                            ("description", Str("This is the banner image")),
                        ]),
                    ),
                ]),
            ),
        ],
    },
];
