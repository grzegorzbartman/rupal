//! `demo_umami` (profile): the definitions of Drupal 12.0.0-rc1 `core/profiles/demo_umami`.

use crate::Val::{Bool, List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "demo_umami",
    ExtensionKind::Profile,
    ExtensionPath::Core("profiles/demo_umami"),
    INFO,
)
.with_menu_links(MENU_LINKS)
.with_help(HelpHook::Class("DemoUmamiHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Demo: Umami Food Magazine (Experimental)")),
    ("type", Str("profile")),
    (
        "description",
        Str("Install an example site that shows off some of Drupal’s capabilities."),
    ),
    ("version", Str("VERSION")),
    ("hidden", Bool(true)),
    (
        "install",
        List(&[
            Str("node"),
            Str("big_pipe"),
            Str("block"),
            Str("breakpoint"),
            Str("ckeditor5"),
            Str("config"),
            Str("contextual"),
            Str("menu_link_content"),
            Str("datetime"),
            Str("block_content"),
            Str("editor"),
            Str("help"),
            Str("image"),
            Str("media"),
            Str("media_library"),
            Str("menu_ui"),
            Str("options"),
            Str("path"),
            Str("page_cache"),
            Str("dynamic_page_cache"),
            Str("taxonomy"),
            Str("dblog"),
            Str("navigation"),
            Str("field_ui"),
            Str("file"),
            Str("views"),
            Str("views_ui"),
            Str("automated_cron"),
            Str("responsive_image"),
            Str("content_moderation"),
            Str("workflows"),
            Str("language"),
            Str("locale"),
            Str("config_translation"),
            Str("content_translation"),
            Str("announcements_feed"),
        ]),
    ),
    ("themes", List(&[Str("default_admin"), Str("umami")])),
    ("keep_english", Bool(true)),
];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "standard.front_page",
    def: &[
        ("title", Str("Home")),
        ("route_name", Str("<front>")),
        ("menu_name", Str("main")),
    ],
}];
