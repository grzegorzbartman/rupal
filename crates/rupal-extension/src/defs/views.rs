//! `views` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/views`.

use crate::Val::{List, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Route, RouteSource};

pub(crate) const EXTENSION: Extension = Extension::new(
    "views",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/views"),
    INFO,
)
.with_routes(ROUTES)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_help(HelpHook::Class("ViewsHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Views")),
    ("type", Str("module")),
    (
        "description",
        Str(
            "Provides a framework to fetch information from the database and to display it in different formats.",
        ),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:filter")])),
];

const ROUTES: &[Route] = &[Route {
    name: "views.ajax",
    path: "/views/ajax",
    defaults: &[(
        "_controller",
        Str(r"Drupal\views\Controller\ViewAjaxController::ajaxView"),
    )],
    requirements: &[("_access", "TRUE")],
    source: RouteSource::Attribute,
    ..Route::DEFAULT
}];

const MENU_LINKS: &[Definition] = &[Definition {
    id: "views_view",
    def: &[
        ("class", Str(r"Drupal\views\Plugin\Menu\ViewsMenuLink")),
        (
            "form_class",
            Str(r"Drupal\views\Plugin\Menu\Form\ViewsMenuLinkForm"),
        ),
        (
            "deriver",
            Str(r"\Drupal\views\Plugin\Derivative\ViewsMenuLink"),
        ),
    ],
}];

const LOCAL_TASKS: &[Definition] = &[Definition {
    id: "views_view",
    def: &[
        ("class", Str(r"Drupal\Core\Menu\LocalTaskDefault")),
        (
            "deriver",
            Str(r"\Drupal\views\Plugin\Derivative\ViewsLocalTask"),
        ),
    ],
}];
