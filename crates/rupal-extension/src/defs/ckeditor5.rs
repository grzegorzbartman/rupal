//! `ckeditor5` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/ckeditor5`.

use crate::Val::{Bool, List, Map, Null, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "ckeditor5",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/ckeditor5"),
    INFO,
)
.with_routes(ROUTES)
.with_ckeditor5_plugins(CKEDITOR5_PLUGINS)
.with_help(HelpHook::Class("Ckeditor5Hooks"));

const INFO: crate::Pairs = &[
    ("name", Str("CKEditor 5")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides the CKEditor 5 rich text editor."),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
    ("dependencies", List(&[Str("drupal:editor")])),
];

const ROUTES: &[Route] = &[
    Route {
        name: "ckeditor5.upload_image",
        path: "/ckeditor5/upload-image/{editor}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\ckeditor5\Controller\CKEditor5ImageController::upload"),
        )],
        requirements: &[
            ("_entity_access", "editor.use"),
            (
                "_custom_access",
                r"\Drupal\ckeditor5\Controller\CKEditor5ImageController::imageUploadEnabledAccess",
            ),
            ("_csrf_token", "TRUE"),
        ],
        options: &[(
            "parameters",
            Map(&[("editor", Map(&[("type", Str("entity:editor"))]))]),
        )],
        methods: &["POST"],
        ..Route::DEFAULT
    },
    Route {
        name: "ckeditor5.media_entity_metadata",
        path: "/ckeditor5/{editor}/media-entity-metadata",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\ckeditor5\Controller\CKEditor5MediaController::mediaEntityMetadata"),
        )],
        requirements: &[
            ("_entity_access", "editor.use"),
            (
                "_custom_access",
                r"\Drupal\ckeditor5\Controller\CKEditor5MediaController::access",
            ),
            ("_csrf_token", "TRUE"),
        ],
        options: &[(
            "parameters",
            Map(&[("editor", Map(&[("type", Str("entity:editor"))]))]),
        )],
        methods: &["GET"],
        ..Route::DEFAULT
    },
    Route {
        name: "ckeditor5.entity_link_suggestions",
        path: "/ckeditor5/{editor}/entity-link-suggestions",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\ckeditor5\Controller\EntityLinkSuggestionsController::suggestions"),
        )],
        requirements: &[
            ("_entity_access", "editor.use"),
            (
                "_custom_access",
                r"\Drupal\ckeditor5\Controller\EntityLinkSuggestionsController::formatUsesEntityLinksFilter",
            ),
            ("_csrf_token", "TRUE"),
        ],
        options: &[
            (
                "parameters",
                Map(&[("editor", Map(&[("type", Str("entity:editor"))]))]),
            ),
            ("no_cache", Bool(true)),
            ("_theme", Str("ajax_base_page")),
        ],
        methods: &["GET"],
        ..Route::DEFAULT
    },
];

const CKEDITOR5_PLUGINS: &[Definition] = &[
    Definition {
        id: "ckeditor5_essentials",
        def: &[
            (
                "ckeditor5",
                Map(&[(
                    "plugins",
                    List(&[
                        Str("drupalHtmlEngine.DrupalHtmlEngine"),
                        Str("essentials.Essentials"),
                    ]),
                )]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Essentials")),
                    (
                        "library",
                        Str("ckeditor5/internal.drupal.ckeditor5.htmlEngine"),
                    ),
                    ("admin_library", Str("ckeditor5/internal.admin.essentials")),
                    (
                        "toolbar_items",
                        Map(&[
                            ("undo", Map(&[("label", Str("Undo"))])),
                            ("redo", Map(&[("label", Str("Redo"))])),
                        ]),
                    ),
                    ("elements", List(&[Str("<br>")])),
                    ("conditions", List(&[])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_paragraph",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("paragraph.Paragraph")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Paragraph")),
                    ("admin_library", Str("ckeditor5/internal.admin.essentials")),
                    ("elements", List(&[Str("<p>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_heading",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("heading.Heading")])),
                    (
                        "config",
                        Map(&[(
                            "heading",
                            Map(&[(
                                "options",
                                List(&[
                                    Map(&[
                                        ("model", Str("paragraph")),
                                        ("title", Str("Paragraph")),
                                        ("class", Str("ck-heading_paragraph")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading1")),
                                        ("view", Str("h1")),
                                        ("title", Str("Heading 1")),
                                        ("class", Str("ck-heading_heading1")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading2")),
                                        ("view", Str("h2")),
                                        ("title", Str("Heading 2")),
                                        ("class", Str("ck-heading_heading2")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading3")),
                                        ("view", Str("h3")),
                                        ("title", Str("Heading 3")),
                                        ("class", Str("ck-heading_heading3")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading4")),
                                        ("view", Str("h4")),
                                        ("title", Str("Heading 4")),
                                        ("class", Str("ck-heading_heading4")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading5")),
                                        ("view", Str("h5")),
                                        ("title", Str("Heading 5")),
                                        ("class", Str("ck-heading_heading5")),
                                    ]),
                                    Map(&[
                                        ("model", Str("heading6")),
                                        ("view", Str("h6")),
                                        ("title", Str("Heading 6")),
                                        ("class", Str("ck-heading_heading6")),
                                    ]),
                                ]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Headings")),
                    ("admin_library", Str("ckeditor5/internal.admin.heading")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\Heading"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("heading", Map(&[("label", Str("Heading"))]))]),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<h1>"),
                            Str("<h2>"),
                            Str("<h3>"),
                            Str("<h4>"),
                            Str("<h5>"),
                            Str("<h6>"),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_style",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("style.Style")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Style")),
                    ("admin_library", Str("ckeditor5/internal.admin.style")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\Style"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("style", Map(&[("label", Str("Style"))]))]),
                    ),
                    ("elements", List(&[Str("<$any-html5-element class>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_htmlComments",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("htmlSupport.HtmlComment")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("HTML Comment support")),
                    ("elements", Bool(false)),
                    ("conditions", List(&[])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_arbitraryHtmlSupport",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("htmlSupport.GeneralHtmlSupport")])),
                    (
                        "config",
                        Map(&[(
                            "htmlSupport",
                            Map(&[(
                                "allow",
                                List(&[Map(&[
                                    ("name", Map(&[("regexp", Map(&[("pattern", Str("/.*/"))]))])),
                                    ("attributes", Bool(true)),
                                    ("classes", Bool(true)),
                                    ("styles", Bool(true)),
                                ])]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Arbitrary HTML support")),
                    ("elements", Bool(false)),
                    ("conditions", List(&[])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_wildcardHtmlSupport",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("htmlSupport.GeneralHtmlSupport")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Wildcard HTML support")),
                    ("elements", Bool(false)),
                    ("conditions", List(&[])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_globalAttributeDir",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("htmlSupport.GeneralHtmlSupport")])),
                    (
                        "config",
                        Map(&[(
                            "htmlSupport",
                            Map(&[(
                                "allow",
                                List(&[Map(&[
                                    ("name", Null),
                                    (
                                        "attributes",
                                        List(&[Map(&[
                                            ("key", Str("dir")),
                                            (
                                                "value",
                                                Map(&[(
                                                    "regexp",
                                                    Map(&[("pattern", Str("/^(ltr|rtl)$/"))]),
                                                )]),
                                            ),
                                        ])]),
                                    ),
                                ])]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Global `dir` attribute")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\GlobalAttribute"),
                    ),
                    ("elements", List(&[Str("<* dir=\"ltr rtl\">")])),
                    ("conditions", Map(&[("filter", Str("filter_html"))])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_globalAttributeLang",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("htmlSupport.GeneralHtmlSupport")])),
                    (
                        "config",
                        Map(&[(
                            "htmlSupport",
                            Map(&[(
                                "allow",
                                List(&[Map(&[("name", Null), ("attributes", Str("lang"))])]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Global `lang` attribute")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\GlobalAttribute"),
                    ),
                    ("elements", List(&[Str("<* lang>")])),
                    ("conditions", Map(&[("filter", Str("filter_html"))])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_specialCharacters",
        def: &[
            (
                "ckeditor5",
                Map(&[(
                    "plugins",
                    List(&[
                        Str("specialCharacters.SpecialCharacters"),
                        Str("specialCharacters.SpecialCharactersEssentials"),
                    ]),
                )]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Special characters")),
                    (
                        "admin_library",
                        Str("ckeditor5/internal.admin.specialCharacters"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[(
                            "specialCharacters",
                            Map(&[("label", Str("Special characters"))]),
                        )]),
                    ),
                    ("elements", Bool(false)),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_sourceEditing",
        def: &[
            (
                "ckeditor5",
                Map(&[(
                    "plugins",
                    List(&[
                        Str("sourceEditing.SourceEditing"),
                        Str("htmlSupport.GeneralHtmlSupport"),
                    ]),
                )]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Source editing")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\SourceEditing"),
                    ),
                    ("elements", List(&[])),
                    (
                        "admin_library",
                        Str("ckeditor5/internal.admin.sourceEditing"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("sourceEditing", Map(&[("label", Str("Source"))]))]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_bold",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Bold")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Bold")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("bold", Map(&[("label", Str("Bold"))]))]),
                    ),
                    ("elements", List(&[Str("<strong>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_emphasis",
        def: &[
            (
                "ckeditor5",
                Map(&[(
                    "plugins",
                    List(&[
                        Str("basicStyles.Italic"),
                        Str("drupalEmphasis.DrupalEmphasis"),
                    ]),
                )]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Emphasis")),
                    (
                        "library",
                        Str("ckeditor5/internal.drupal.ckeditor5.emphasis"),
                    ),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("italic", Map(&[("label", Str("Italic"))]))]),
                    ),
                    ("elements", List(&[Str("<em>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_underline",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Underline")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Underline")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("underline", Map(&[("label", Str("Underline"))]))]),
                    ),
                    ("elements", List(&[Str("<u>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_code",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Code")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Code")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("code", Map(&[("label", Str("Code"))]))]),
                    ),
                    ("elements", List(&[Str("<code>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_codeBlock",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[
                            Str("codeBlock.CodeBlock"),
                            Str("htmlSupport.GeneralHtmlSupport"),
                        ]),
                    ),
                    (
                        "config",
                        Map(&[(
                            "htmlSupport",
                            Map(&[("allow", List(&[Map(&[("name", Str("pre"))])]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Code Block")),
                    (
                        "library",
                        Str("ckeditor5/internal.drupal.ckeditor5.codeBlock"),
                    ),
                    ("admin_library", Str("ckeditor5/internal.admin.codeBlock")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\CodeBlock"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("codeBlock", Map(&[("label", Str("Code Block"))]))]),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<pre>"),
                            Str("<code>"),
                            Str("<code class=\"language-*\">"),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_strikethrough",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Strikethrough")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Strikethrough")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("strikethrough", Map(&[("label", Str("Strikethrough"))]))]),
                    ),
                    ("elements", List(&[Str("<s>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_subscript",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Subscript")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Subscript")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("subscript", Map(&[("label", Str("Subscript"))]))]),
                    ),
                    ("elements", List(&[Str("<sub>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_superscript",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("basicStyles.Superscript")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Superscript")),
                    ("admin_library", Str("ckeditor5/internal.admin.basic")),
                    (
                        "toolbar_items",
                        Map(&[("superscript", Map(&[("label", Str("Superscript"))]))]),
                    ),
                    ("elements", List(&[Str("<sup>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_blockquote",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("blockQuote.BlockQuote")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Block quote")),
                    ("admin_library", Str("ckeditor5/internal.admin.blockquote")),
                    (
                        "toolbar_items",
                        Map(&[("blockQuote", Map(&[("label", Str("Block quote"))]))]),
                    ),
                    ("elements", List(&[Str("<blockquote>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_link",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("link.Link")])),
                    (
                        "config",
                        Map(&[("link", Map(&[("defaultProtocol", Str("https://"))]))]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Link")),
                    ("admin_library", Str("ckeditor5/internal.admin.link")),
                    (
                        "toolbar_items",
                        Map(&[("link", Map(&[("label", Str("Link"))]))]),
                    ),
                    ("elements", List(&[Str("<a>"), Str("<a href>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_link_entity_suggestions",
        def: &[
            (
                "ckeditor5",
                Map(&[(
                    "plugins",
                    List(&[Str(
                        "drupalEntityLinkSuggestions.DrupalEntityLinkSuggestions",
                    )]),
                )]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Entity links")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\EntityLinkSuggestions"),
                    ),
                    (
                        "library",
                        Str("ckeditor5/internal.drupal.ckeditor5.link-entity-suggestions"),
                    ),
                    (
                        "elements",
                        List(&[Str(
                            "<a data-entity-type data-entity-uuid data-entity-metadata>",
                        )]),
                    ),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("entity_links")),
                            ("plugins", List(&[Str("ckeditor5_link")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_linkImage",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("link.LinkImage")])),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[("toolbar", List(&[Str("|"), Str("linkImage")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Linked Image")),
                    ("elements", Bool(false)),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[Str("ckeditor5_link"), Str("ckeditor5_image")]),
                        )]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_entityLinkImage",
        def: &[
            ("ckeditor5", Map(&[("plugins", List(&[]))])),
            (
                "drupal",
                Map(&[
                    ("label", Str("Entity-Linked Image")),
                    (
                        "elements",
                        List(&[Str("<img data-link-entity-type data-link-entity-uuid>")]),
                    ),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[
                                Str("ckeditor5_link_entity_suggestions"),
                                Str("ckeditor5_image"),
                            ]),
                        )]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_linkMedia",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("drupalMedia.DrupalLinkMedia")])),
                    (
                        "config",
                        Map(&[(
                            "drupalMedia",
                            Map(&[("toolbar", List(&[Str("drupalLinkMedia")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Linked Media")),
                    ("elements", Bool(false)),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[Str("ckeditor5_link"), Str("media_media")]),
                        )]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_list",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[Str("list.List"), Str("list.ListProperties")]),
                    ),
                    ("config", List(&[])),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("List")),
                    ("admin_library", Str("ckeditor5/internal.admin.list")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\ListPlugin"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[
                            ("bulletedList", Map(&[("label", Str("Bulleted list"))])),
                            ("numberedList", Map(&[("label", Str("Numbered list"))])),
                        ]),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<ul>"),
                            Str("<ol>"),
                            Str("<ol reversed start>"),
                            Str("<li>"),
                            Str("<ol type>"),
                            Str("<ul type>"),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_horizontalLine",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("horizontalLine.HorizontalLine")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Horizontal line")),
                    (
                        "admin_library",
                        Str("ckeditor5/internal.admin.horizontalLine"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("horizontalLine", Map(&[("label", Str("Horizontal line"))]))]),
                    ),
                    ("elements", List(&[Str("<hr>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_alignment",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("alignment.Alignment")])),
                    (
                        "config",
                        Map(&[(
                            "alignment",
                            Map(&[(
                                "options",
                                List(&[
                                    Map(&[
                                        ("name", Str("left")),
                                        ("className", Str("text-align-left")),
                                    ]),
                                    Map(&[
                                        ("name", Str("center")),
                                        ("className", Str("text-align-center")),
                                    ]),
                                    Map(&[
                                        ("name", Str("right")),
                                        ("className", Str("text-align-right")),
                                    ]),
                                    Map(&[
                                        ("name", Str("justify")),
                                        ("className", Str("text-align-justify")),
                                    ]),
                                ]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Alignment")),
                    ("admin_library", Str("ckeditor5/internal.admin.alignment")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\Alignment"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("alignment", Map(&[("label", Str("Text alignment"))]))]),
                    ),
                    (
                        "elements",
                        List(&[Str(
                            "<$text-container class=\"text-align-left text-align-center text-align-right text-align-justify\">",
                        )]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_autoformat",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("autoformat.Autoformat")]))]),
            ),
            (
                "drupal",
                Map(&[("label", Str("Autoformat")), ("elements", Bool(false))]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_removeFormat",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("removeFormat.RemoveFormat")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Remove Format")),
                    (
                        "admin_library",
                        Str("ckeditor5/internal.admin.removeFormat"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("removeFormat", Map(&[("label", Str("Remove Format"))]))]),
                    ),
                    ("elements", Bool(false)),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_pasteFromOffice",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("pasteFromOffice.PasteFromOffice")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Paste From Office")),
                    ("elements", Bool(false)),
                    ("conditions", List(&[])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_table",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[
                            Str("table.Table"),
                            Str("table.TableToolbar"),
                            Str("table.TableCaption"),
                            Str("table.PlainTableOutput"),
                        ]),
                    ),
                    (
                        "config",
                        Map(&[(
                            "table",
                            Map(&[(
                                "contentToolbar",
                                List(&[
                                    Str("tableColumn"),
                                    Str("tableRow"),
                                    Str("mergeTableCells"),
                                    Str("toggleTableCaption"),
                                ]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Table")),
                    ("admin_library", Str("ckeditor5/internal.admin.table")),
                    (
                        "toolbar_items",
                        Map(&[("insertTable", Map(&[("label", Str("table"))]))]),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<table>"),
                            Str("<tr>"),
                            Str("<td>"),
                            Str("<td rowspan colspan>"),
                            Str("<th>"),
                            Str("<th rowspan colspan>"),
                            Str("<thead>"),
                            Str("<tbody>"),
                            Str("<tfoot>"),
                            Str("<caption>"),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_table_properties",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("table.TableProperties")])),
                    (
                        "config",
                        Map(&[(
                            "table",
                            Map(&[("contentToolbar", List(&[Str("tableProperties")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Table properties")),
                    ("library", Str("ckeditor5/internal.drupal.ckeditor5.table")),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[
                                Str("ckeditor5_table"),
                                Str("ckeditor5_arbitraryHtmlSupport"),
                            ]),
                        )]),
                    ),
                    ("elements", List(&[Str("<table style>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_table_cell_properties",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("table.TableCellProperties")])),
                    (
                        "config",
                        Map(&[(
                            "table",
                            Map(&[("contentToolbar", List(&[Str("tableCellProperties")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Table cell properties")),
                    ("library", Str("ckeditor5/internal.drupal.ckeditor5.table")),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[
                                Str("ckeditor5_table"),
                                Str("ckeditor5_arbitraryHtmlSupport"),
                            ]),
                        )]),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<td style>"),
                            Str("<td rowspan colspan style>"),
                            Str("<th style>"),
                            Str("<th rowspan colspan style>"),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_image",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[
                            Str("image.Image"),
                            Str("image.ImageToolbar"),
                            Str("drupalImage.DrupalImage"),
                            Str("drupalImage.DrupalInsertImage"),
                        ]),
                    ),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[
                                ("toolbar", List(&[Str("drupalImageAlternativeText")])),
                                (
                                    "insert",
                                    Map(&[("type", Str("auto")), ("integrations", List(&[]))]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\Image"),
                    ),
                    ("library", Str("ckeditor5/internal.drupal.ckeditor5.image")),
                    ("admin_library", Str("ckeditor5/internal.admin.image")),
                    (
                        "elements",
                        List(&[Str("<img>"), Str("<img src alt height width>")]),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("drupalInsertImage", Map(&[("label", Str("Image"))]))]),
                    ),
                    (
                        "conditions",
                        Map(&[("toolbarItem", Str("drupalInsertImage"))]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_imageUpload",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[
                            Str("image.ImageUpload"),
                            Str("drupalImage.DrupalImageUpload"),
                        ]),
                    ),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[(
                                "upload",
                                Map(&[("types", List(&[Str("jpeg"), Str("png"), Str("gif")]))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image Upload")),
                    (
                        "elements",
                        List(&[Str("<img data-entity-uuid data-entity-type>")]),
                    ),
                    (
                        "conditions",
                        Map(&[
                            ("imageUploadStatus", Bool(true)),
                            ("plugins", List(&[Str("ckeditor5_image")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_imageUrl",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("image.ImageInsertViaUrl")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image URL")),
                    ("elements", Bool(false)),
                    (
                        "conditions",
                        Map(&[
                            ("imageUploadStatus", Bool(false)),
                            ("plugins", List(&[Str("ckeditor5_image")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_imageResize",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("image.ImageResize")])),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[
                                ("resizeUnit", Str("px")),
                                (
                                    "resizeOptions",
                                    List(&[Map(&[
                                        ("name", Str("resizeImage:original")),
                                        ("value", Null),
                                    ])]),
                                ),
                                ("toolbar", List(&[Str("resizeImage")])),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image resize")),
                    (
                        "class",
                        Str(r"\Drupal\ckeditor5\Plugin\CKEditor5Plugin\ImageResize"),
                    ),
                    ("elements", Bool(false)),
                    (
                        "conditions",
                        Map(&[
                            (
                                "requiresConfiguration",
                                Map(&[("allow_resize", Bool(true))]),
                            ),
                            ("plugins", List(&[Str("ckeditor5_image")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_imageCaption",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("image.ImageCaption")])),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[("toolbar", List(&[Str("toggleImageCaption")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image caption")),
                    ("elements", List(&[Str("<img data-caption>")])),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("filter_caption")),
                            ("plugins", List(&[Str("ckeditor5_image")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_imageAlign",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("image.ImageStyle")])),
                    (
                        "config",
                        Map(&[(
                            "image",
                            Map(&[
                                (
                                    "toolbar",
                                    List(&[
                                        Str("|"),
                                        Str("imageStyle:block"),
                                        Str("imageStyle:alignLeft"),
                                        Str("imageStyle:alignCenter"),
                                        Str("imageStyle:alignRight"),
                                        Str("imageStyle:inline"),
                                        Str("|"),
                                    ]),
                                ),
                                (
                                    "styles",
                                    Map(&[(
                                        "options",
                                        List(&[
                                            Str("inline"),
                                            Map(&[
                                                ("name", Str("block")),
                                                ("icon", Str("left")),
                                                ("title", Str("Break text")),
                                            ]),
                                            Map(&[
                                                ("name", Str("alignLeft")),
                                                ("title", Str("Align left and wrap text")),
                                            ]),
                                            Map(&[
                                                ("name", Str("alignCenter")),
                                                ("title", Str("Align center and break text")),
                                            ]),
                                            Map(&[
                                                ("name", Str("alignRight")),
                                                ("title", Str("Align right and wrap text")),
                                            ]),
                                        ]),
                                    )]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Image align")),
                    ("elements", List(&[Str("<img data-align>")])),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("filter_align")),
                            ("plugins", List(&[Str("ckeditor5_image")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_indent",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("indent.Indent")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Indent")),
                    ("elements", Bool(false)),
                    ("admin_library", Str("ckeditor5/internal.admin.indent")),
                    (
                        "toolbar_items",
                        Map(&[
                            ("indent", Map(&[("label", Str("Indent"))])),
                            ("outdent", Map(&[("label", Str("Outdent"))])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_language",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("language.TextPartLanguage")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Language")),
                    ("library", Str("ckeditor5/internal.ckeditor5.language")),
                    ("admin_library", Str("ckeditor5/internal.admin.language")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\Language"),
                    ),
                    (
                        "toolbar_items",
                        Map(&[("textPartLanguage", Map(&[("label", Str("Language"))]))]),
                    ),
                    ("elements", List(&[Str("<span lang dir>")])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_showBlocks",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("showBlocks.ShowBlocks")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Show blocks")),
                    ("admin_library", Str("ckeditor5/internal.admin.showBlocks")),
                    (
                        "toolbar_items",
                        Map(&[("showBlocks", Map(&[("label", Str("Show blocks"))]))]),
                    ),
                    ("elements", Bool(false)),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_fullscreen",
        def: &[
            (
                "ckeditor5",
                Map(&[("plugins", List(&[Str("fullscreen.Fullscreen")]))]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Fullscreen")),
                    ("admin_library", Str("ckeditor5/internal.admin.fullscreen")),
                    (
                        "toolbar_items",
                        Map(&[("fullscreen", Map(&[("label", Str("Fullscreen"))]))]),
                    ),
                    ("elements", Bool(false)),
                ]),
            ),
        ],
    },
    Definition {
        id: "media_media",
        def: &[
            ("provider", Str("media")),
            (
                "ckeditor5",
                Map(&[
                    (
                        "plugins",
                        List(&[
                            Str("drupalMedia.DrupalMedia"),
                            Str("drupalMedia.DrupalElementStyle"),
                        ]),
                    ),
                    (
                        "config",
                        Map(&[(
                            "drupalMedia",
                            Map(&[
                                ("toolbar", List(&[Str("mediaImageTextAlternative")])),
                                (
                                    "themeError",
                                    Map(&[(
                                        "func",
                                        Map(&[
                                            ("name", Str("Drupal.theme")),
                                            ("args", List(&[Str("mediaEmbedPreviewError")])),
                                            ("invoke", Bool(true)),
                                        ]),
                                    )]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Media")),
                    ("library", Str("ckeditor5/internal.drupal.ckeditor5.media")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\Media"),
                    ),
                    (
                        "elements",
                        List(&[
                            Str("<drupal-media>"),
                            Str("<drupal-media data-entity-type data-entity-uuid alt>"),
                            Str("<drupal-media data-view-mode>"),
                        ]),
                    ),
                    ("conditions", Map(&[("filter", Str("media_embed"))])),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_drupalMediaCaption",
        def: &[
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("drupalMedia.DrupalMediaCaption")])),
                    (
                        "config",
                        Map(&[(
                            "drupalMedia",
                            Map(&[("toolbar", List(&[Str("toggleDrupalMediaCaption")]))]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Media caption")),
                    ("elements", List(&[Str("<drupal-media data-caption>")])),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("filter_caption")),
                            ("plugins", List(&[Str("media_media")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "media_mediaAlign",
        def: &[
            ("provider", Str("media")),
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[Str("drupalMedia.DrupalElementStyle")])),
                    (
                        "config",
                        Map(&[
                            (
                                "drupalElementStyles",
                                Map(&[(
                                    "align",
                                    List(&[
                                        Map(&[
                                            ("name", Str("right")),
                                            ("title", Str("Align right and wrap text")),
                                            ("icon", Str("IconObjectInlineRight")),
                                            ("attributeName", Str("data-align")),
                                            ("attributeValue", Str("right")),
                                            ("modelElements", List(&[Str("drupalMedia")])),
                                        ]),
                                        Map(&[
                                            ("name", Str("left")),
                                            ("title", Str("Align left and wrap text")),
                                            ("icon", Str("IconObjectInlineLeft")),
                                            ("attributeName", Str("data-align")),
                                            ("attributeValue", Str("left")),
                                            ("modelElements", List(&[Str("drupalMedia")])),
                                        ]),
                                        Map(&[
                                            ("name", Str("center")),
                                            ("title", Str("Align center and break text")),
                                            ("icon", Str("IconObjectCenter")),
                                            ("attributeName", Str("data-align")),
                                            ("attributeValue", Str("center")),
                                            ("modelElements", List(&[Str("drupalMedia")])),
                                        ]),
                                        Map(&[
                                            ("name", Str("breakText")),
                                            ("title", Str("Break text")),
                                            ("icon", Str("IconObjectLeft")),
                                            ("isDefault", Bool(true)),
                                            ("modelElements", List(&[Str("drupalMedia")])),
                                        ]),
                                    ]),
                                )]),
                            ),
                            (
                                "drupalMedia",
                                Map(&[(
                                    "toolbar",
                                    List(&[
                                        Str("|"),
                                        Str("drupalElementStyle:align:breakText"),
                                        Str("drupalElementStyle:align:left"),
                                        Str("drupalElementStyle:align:center"),
                                        Str("drupalElementStyle:align:right"),
                                        Str("|"),
                                    ]),
                                )]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Media align")),
                    (
                        "library",
                        Str("ckeditor5/internal.drupal.ckeditor5.mediaAlign"),
                    ),
                    ("elements", List(&[Str("<drupal-media data-align>")])),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("filter_align")),
                            ("plugins", List(&[Str("media_media")])),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "media_library_mediaLibrary",
        def: &[
            ("provider", Str("media_library")),
            (
                "ckeditor5",
                Map(&[
                    ("plugins", List(&[])),
                    (
                        "config",
                        Map(&[(
                            "drupalMedia",
                            Map(&[
                                (
                                    "openDialog",
                                    Map(&[(
                                        "func",
                                        Map(&[
                                            ("name", Str("Drupal.ckeditor5.openDialog")),
                                            ("invoke", Bool(false)),
                                        ]),
                                    )]),
                                ),
                                (
                                    "dialogSettings",
                                    Map(&[
                                        (
                                            "classes",
                                            Map(&[(
                                                "ui-dialog",
                                                Str("media-library-widget-modal"),
                                            )]),
                                        ),
                                        ("height", Str("75%")),
                                    ]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "drupal",
                Map(&[
                    ("label", Str("Media Library")),
                    ("elements", Bool(false)),
                    ("admin_library", Str("ckeditor5/internal.admin.drupalmedia")),
                    (
                        "class",
                        Str(r"Drupal\ckeditor5\Plugin\CKEditor5Plugin\MediaLibrary"),
                    ),
                    ("library", Str("editor/drupal.editor.dialog")),
                    (
                        "toolbar_items",
                        Map(&[("drupalMedia", Map(&[("label", Str("Drupal media"))]))]),
                    ),
                    (
                        "conditions",
                        Map(&[
                            ("filter", Str("media_embed")),
                            ("toolbarItem", Str("drupalMedia")),
                        ]),
                    ),
                ]),
            ),
        ],
    },
    Definition {
        id: "ckeditor5_entityLinkMedia",
        def: &[
            ("ckeditor5", Map(&[("plugins", List(&[]))])),
            (
                "drupal",
                Map(&[
                    ("label", Str("Entity-Linked Media")),
                    (
                        "elements",
                        List(&[Str(
                            "<drupal-media data-link-entity-type data-link-entity-uuid data-link-entity-metadata>",
                        )]),
                    ),
                    (
                        "conditions",
                        Map(&[(
                            "plugins",
                            List(&[Str("ckeditor5_link_entity_suggestions"), Str("media_media")]),
                        )]),
                    ),
                ]),
            ),
        ],
    },
];
