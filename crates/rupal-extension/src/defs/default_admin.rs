//! `default_admin` (theme): the definitions of Drupal 12.0.0-rc1 `core/themes/default_admin`.

use crate::Val::{Bool, List, Map, Str};
use crate::{Extension, ExtensionKind, ExtensionPath};

pub(crate) const EXTENSION: Extension = Extension::new(
    "default_admin",
    ExtensionKind::Theme,
    ExtensionPath::Core("themes/default_admin"),
    INFO,
);

const INFO: crate::Pairs = &[
    ("name", Str("Default Admin")),
    ("type", Str("theme")),
    ("base theme", Bool(false)),
    (
        "description",
        Str(
            "A clean, accessible and powerful Drupal administration theme with a strong focus on improving the editorial experience.",
        ),
    ),
    (
        "alt text",
        Str("Screenshot of Default Admin, the Drupal administration theme."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries",
        List(&[
            Str("core/drupal.message"),
            Str("core/normalize"),
            Str("default_admin/global-styling"),
        ]),
    ),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries-override",
        Map(&[
            (
                "core/drupal.tabledrag",
                Str("default_admin/admin.tabledrag"),
            ),
            (
                "core/drupal.ajax",
                Map(&[(
                    "css",
                    Map(&[(
                        "component",
                        Map(&[(
                            "misc/components/ajax-progress.module.css",
                            Str("css/components/ajax-progress.module.css"),
                        )]),
                    )]),
                )]),
            ),
            (
                "core/drupal.autocomplete",
                Map(&[(
                    "css",
                    Map(&[(
                        "component",
                        Map(&[(
                            "misc/components/autocomplete-loading.module.css",
                            Bool(false),
                        )]),
                    )]),
                )]),
            ),
            ("system/status.report", Str("default_admin/status.report")),
            (
                "system/admin",
                Map(&[(
                    "css",
                    Map(&[("theme", Map(&[("css/system.admin.css", Bool(false))]))]),
                )]),
            ),
            (
                "contextual/drupal.contextual-links",
                Map(&[(
                    "css",
                    Map(&[(
                        "theme",
                        Map(&[("css/contextual.icons.theme.css", Bool(false))]),
                    )]),
                )]),
            ),
            (
                "core/drupal.dropbutton",
                Map(&[(
                    "css",
                    Map(&[(
                        "component",
                        Map(&[(
                            "misc/dropbutton/dropbutton.css",
                            Str("css/components/dropbutton.css"),
                        )]),
                    )]),
                )]),
            ),
            (
                "core/drupal.vertical-tabs",
                Map(&[(
                    "css",
                    Map(&[("component", Map(&[("misc/vertical-tabs.css", Bool(false))]))]),
                )]),
            ),
            (
                "core/internal.jquery_ui",
                Map(&[(
                    "css",
                    Map(&[(
                        "theme",
                        Map(&[("assets/vendor/jquery.ui/themes/base/theme.css", Bool(false))]),
                    )]),
                )]),
            ),
            (
                "core/drupal.dialog",
                Map(&[(
                    "css",
                    Map(&[(
                        "component",
                        Map(&[(
                            "assets/vendor/jquery.ui/themes/base/dialog.css",
                            Bool(false),
                        )]),
                    )]),
                )]),
            ),
            (
                "user/drupal.user",
                Map(&[(
                    "css",
                    Map(&[("component", Map(&[("css/user.module.css", Bool(false))]))]),
                )]),
            ),
            (
                "field_ui/drupal.field_ui",
                Map(&[(
                    "css",
                    Map(&[(
                        "theme",
                        Map(&[(
                            "css/field_ui.admin.css",
                            Str("css/theme/field-ui.admin.css"),
                        )]),
                    )]),
                )]),
            ),
            (
                "views_ui/admin.styling",
                Map(&[(
                    "css",
                    Map(&[
                        ("component", Map(&[("css/views_ui.admin.css", Bool(false))])),
                        (
                            "theme",
                            Map(&[("css/views_ui.admin.theme.css", Bool(false))]),
                        ),
                    ]),
                )]),
            ),
            (
                "media_library/view",
                Map(&[(
                    "js",
                    Map(&[(
                        "js/media_library.view.js",
                        Str("migration/js/media_library.view.js"),
                    )]),
                )]),
            ),
            (
                "core/drupal.tableselect",
                Map(&[(
                    "js",
                    Map(&[("misc/tableselect.js", Str("migration/js/tableselect.js"))]),
                )]),
            ),
            (
                "default_admin/global-styling",
                Map(&[(
                    "css",
                    Map(&[
                        (
                            "layout",
                            Map(&[("css/layout/local-actions.css", Bool(false))]),
                        ),
                        ("theme", Map(&[("css/theme/colors.css", Bool(false))])),
                    ]),
                )]),
            ),
            (
                "core/drupal.tableheader",
                Map(&[
                    ("js", Map(&[("misc/tableheader.js", Bool(false))])),
                    (
                        "css",
                        Map(&[(
                            "component",
                            Map(&[
                                ("css/components/sticky-header.module.css", Bool(false)),
                                ("misc/components/sticky-header.module.css", Bool(false)),
                            ]),
                        )]),
                    ),
                ]),
            ),
        ]),
    ),
    #[cfg(feature = "drupal-themes")]
    (
        "libraries-extend",
        Map(&[
            (
                "core/drupal.collapse",
                List(&[Str("default_admin/details-focus")]),
            ),
            (
                "core/drupal.dialog",
                List(&[Str("default_admin/admin.drupal.dialog")]),
            ),
            (
                "core/drupal.dropbutton",
                List(&[Str("default_admin/dropbutton")]),
            ),
            (
                "core/drupal.checkbox",
                List(&[Str("default_admin/checkbox")]),
            ),
            (
                "core/drupal.message",
                List(&[Str("default_admin/messages")]),
            ),
            (
                "core/drupal.progress",
                List(&[Str("default_admin/progress")]),
            ),
            (
                "core/drupal.tabbingmanager",
                List(&[Str("default_admin/tabbingmanager")]),
            ),
            (
                "core/drupal.tableselect",
                List(&[Str("default_admin/tableselect")]),
            ),
            (
                "core/drupal.tablesort",
                List(&[Str("default_admin/drupal.tablesort")]),
            ),
            (
                "core/drupal.vertical-tabs",
                List(&[Str("default_admin/vertical-tabs")]),
            ),
            ("file/drupal.file", List(&[Str("default_admin/file")])),
            (
                "filter/drupal.filter.admin",
                List(&[Str("default_admin/filter")]),
            ),
            ("filter/drupal.filter", List(&[Str("default_admin/filter")])),
            (
                "dblog/drupal.dblog",
                List(&[Str("default_admin/drupal.dblog")]),
            ),
            ("system/admin", List(&[Str("default_admin/system.admin")])),
            (
                "core/drupal.autocomplete",
                List(&[Str("default_admin/autocomplete")]),
            ),
            ("core/drupal.ajax", List(&[Str("default_admin/ajax")])),
            (
                "update/drupal.update.admin",
                List(&[Str("default_admin/drupal.update.admin")]),
            ),
            (
                "user/drupal.user",
                List(&[Str("default_admin/form.password-confirm")]),
            ),
            (
                "user/drupal.user.admin",
                List(&[Str("default_admin/drupal.user.admin")]),
            ),
            (
                "node/drupal.node.preview",
                List(&[Str("default_admin/drupal.node.preview")]),
            ),
            (
                "system/status.report",
                List(&[Str("default_admin/status.report")]),
            ),
            ("views/views.module", List(&[Str("default_admin/views")])),
            (
                "views_ui/admin.styling",
                List(&[Str("default_admin/views_ui")]),
            ),
            (
                "media/media_embed_ckeditor_theme",
                List(&[Str("default_admin/media_embed_ckeditor_theme")]),
            ),
            (
                "media_library/ui",
                List(&[Str("default_admin/media_library")]),
            ),
            (
                "media_library/view",
                List(&[Str("default_admin/media_library")]),
            ),
            (
                "media_library/widget",
                List(&[Str("default_admin/media_library")]),
            ),
            ("image/admin", List(&[Str("default_admin/image.admin")])),
            (
                "core/drupal.tableheader",
                List(&[Str("default_admin/tableheader")]),
            ),
            (
                "contextual/drupal.contextual-links",
                List(&[Str("default_admin/contextual_links")]),
            ),
        ]),
    ),
    ("ckeditor5-stylesheets", Bool(false)),
    (
        "regions",
        Map(&[
            ("header", Str("Header")),
            ("pre_content", Str("Pre-content")),
            ("breadcrumb", Str("Breadcrumb")),
            ("highlighted", Str("Highlighted")),
            ("help", Str("Help")),
            ("content", Str("Content")),
            ("page_top", Str("Page top")),
            ("page_bottom", Str("Page bottom")),
            ("sidebar_first", Str("First sidebar")),
        ]),
    ),
    ("regions_hidden", List(&[Str("sidebar_first")])),
];
