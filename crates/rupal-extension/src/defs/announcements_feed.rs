//! `announcements_feed` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/announcements_feed`.

use crate::Val::{Int, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "announcements_feed",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/announcements_feed"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_help(HelpHook::Class("AnnouncementsFeedHelpHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Announcements")),
    ("type", Str("module")),
    (
        "description",
        Str("Displays announcements from the Drupal community."),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
];

const ROUTES: &[Route] = &[Route {
    name: "announcements_feed.announcement",
    path: "/admin/announcements_feed",
    defaults: &[
        (
            "_controller",
            Str(r"\Drupal\announcements_feed\Controller\AnnounceController::getAnnouncements"),
        ),
        ("_title", Str("Community announcements")),
    ],
    requirements: &[("_permission", "access announcements")],
    ..Route::DEFAULT
}];

const PERMISSIONS: &[Permission] = &[Permission {
    name: "access announcements",
    title: "View official announcements related to Drupal",
    description: None,
    restrict_access: false,
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "announcements_feed.announcement",
    def: &[
        ("title", Str("Announcements")),
        (
            "description",
            Str("Displays announcements from the Drupal community."),
        ),
        ("route_name", Str("announcements_feed.announcement")),
        ("weight", Int(10)),
        ("parent", Str("system.admin")),
    ],
}];
