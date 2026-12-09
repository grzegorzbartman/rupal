//! `comment` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/comment`.

use crate::Val::{Bool, Int, List, Map, Null, Str};
use crate::{Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route};

pub(crate) const EXTENSION: Extension = Extension::new(
    "comment",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/comment"),
    INFO,
)
.with_routes(ROUTES)
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("CommentHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("Comment")),
    ("type", Str("module")),
    ("description", Str("Allows users to comment on content.")),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("dependencies", List(&[Str("drupal:text")])),
    ("configure", Str("comment.admin")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "comment.admin",
        path: "/admin/content/comment",
        defaults: &[
            ("_title", Str("Comments")),
            ("_form", Str(r"\Drupal\comment\Form\CommentAdminOverview")),
            ("type", Str("new")),
        ],
        requirements: &[("_permission", "administer comments")],
        ..Route::DEFAULT
    },
    Route {
        name: "comment.admin_approval",
        path: "/admin/content/comment/approval",
        defaults: &[
            ("_title", Str("Unapproved comments")),
            ("_form", Str(r"\Drupal\comment\Form\CommentAdminOverview")),
            ("type", Str("approval")),
        ],
        requirements: &[("_permission", "administer comments")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment.edit_form",
        path: "/comment/{comment}/edit",
        defaults: &[
            ("_title", Str("Edit")),
            ("_entity_form", Str("comment.default")),
        ],
        requirements: &[("_entity_access", "comment.update"), ("comment", r"\d+")],
        ..Route::DEFAULT
    },
    Route {
        name: "comment.approve",
        path: "/comment/{comment}/approve",
        defaults: &[
            ("_title", Str("Approve")),
            (
                "_controller",
                Str(r"\Drupal\comment\Controller\CommentController::commentApprove"),
            ),
            ("entity_type", Str("comment")),
        ],
        requirements: &[
            ("_entity_access", "comment.approve"),
            ("_csrf_token", "TRUE"),
            ("comment", r"\d+"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment.canonical",
        path: "/comment/{comment}",
        defaults: &[
            (
                "_title_callback",
                Str(r"\Drupal\comment\Controller\CommentController::commentPermalinkTitle"),
            ),
            (
                "_controller",
                Str(r"\Drupal\comment\Controller\CommentController::commentPermalink"),
            ),
        ],
        requirements: &[("_entity_access", "comment.view"), ("comment", r"\d+")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment.delete_form",
        path: "/comment/{comment}/delete",
        defaults: &[
            ("_title", Str("Delete")),
            ("_entity_form", Str("comment.delete")),
        ],
        requirements: &[("_entity_access", "comment.delete"), ("comment", r"\d+")],
        ..Route::DEFAULT
    },
    Route {
        name: "comment.multiple_delete_confirm",
        path: "/admin/content/comment/delete",
        defaults: &[
            ("_title", Str("Delete")),
            ("_form", Str(r"\Drupal\comment\Form\ConfirmDeleteMultiple")),
            ("entity_type_id", Str("comment")),
        ],
        requirements: &[("_entity_delete_multiple_access", "comment")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment.delete_multiple_form",
        path: "/admin/content/comment/delete",
        defaults: &[
            ("_title", Str("Delete")),
            ("_form", Str(r"\Drupal\comment\Form\ConfirmDeleteMultiple")),
            ("entity_type_id", Str("comment")),
        ],
        requirements: &[("_entity_delete_multiple_access", "comment")],
        ..Route::DEFAULT
    },
    Route {
        name: "comment.reply",
        path: "/comment/reply/{entity_type}/{entity}/{field_name}/{pid}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\comment\Controller\CommentController::getReplyForm"),
            ),
            ("_title", Str("Add new comment")),
            (
                "_title_callback",
                Str(r"\Drupal\comment\Controller\CommentController::replyFormTitle"),
            ),
            ("pid", Null),
        ],
        requirements: &[(
            "_custom_access",
            r"\Drupal\comment\Controller\CommentController::replyFormAccess",
        )],
        options: &[(
            "parameters",
            Map(&[("entity", Map(&[("type", Str("entity:{entity_type}"))]))]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "comment.node_redirect",
        path: "/comment/{node}/reply",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\comment\Controller\CommentController::redirectNode"),
        )],
        requirements: &[
            ("_entity_access", "node.view"),
            ("_module_dependencies", "node"),
            ("node", r"\d+"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment_type.collection",
        path: "/admin/structure/comment",
        defaults: &[
            ("_entity_list", Str("comment_type")),
            ("_title", Str("Comment types")),
        ],
        requirements: &[("_permission", "administer comment types")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment_type.delete_form",
        path: "/admin/structure/comment/manage/{comment_type}/delete",
        defaults: &[
            ("_entity_form", Str("comment_type.delete")),
            ("_title", Str("Delete")),
        ],
        requirements: &[("_entity_access", "comment_type.delete")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment_type.add_form",
        path: "/admin/structure/comment/types/add",
        defaults: &[
            ("_entity_form", Str("comment_type.add")),
            ("_title", Str("Add comment type")),
        ],
        requirements: &[("_permission", "administer comment types")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.comment_type.edit_form",
        path: "/admin/structure/comment/manage/{comment_type}",
        defaults: &[
            ("_entity_form", Str("comment_type.edit")),
            (
                "_title_callback",
                Str(r"\Drupal\Core\Entity\Controller\EntityController::title"),
            ),
        ],
        requirements: &[("_entity_access", "comment_type.update")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer comments",
        title: "Administer comments and comment settings",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "administer comment types",
        title: "Administer comment types and settings",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "access comments",
        title: "View comments",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "post comments",
        title: "Post comments",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "skip comment approval",
        title: "Skip comment approval",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "edit own comments",
        title: "Edit own comments",
        description: None,
        restrict_access: false,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "comment.admin",
        def: &[
            ("title", Str("Comments")),
            ("route_name", Str("comment.admin")),
            ("parent", Str("system.admin_content")),
            (
                "description",
                Str("List and edit site comments and the comment approval queue."),
            ),
        ],
    },
    Definition {
        id: "entity.comment_type.collection",
        def: &[
            ("title", Str("Comment types")),
            ("route_name", Str("entity.comment_type.collection")),
            ("parent", Str("system.admin_structure")),
            (
                "description",
                Str("Manage form and displays settings of comments."),
            ),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "entity.comment.canonical_tab",
        def: &[
            ("route_name", Str("entity.comment.canonical")),
            ("title", Str("View comment")),
            ("base_route", Str("entity.comment.canonical")),
        ],
    },
    Definition {
        id: "entity.comment.edit_form_tab",
        def: &[
            ("route_name", Str("entity.comment.edit_form")),
            ("title", Str("Edit")),
            ("base_route", Str("entity.comment.canonical")),
            ("weight", Int(0)),
        ],
    },
    Definition {
        id: "entity.comment.delete_form_tab",
        def: &[
            ("route_name", Str("entity.comment.delete_form")),
            ("title", Str("Delete")),
            ("base_route", Str("entity.comment.canonical")),
            ("weight", Int(10)),
        ],
    },
    Definition {
        id: "comment.admin",
        def: &[
            ("title", Str("Comments")),
            ("route_name", Str("comment.admin")),
            ("base_route", Str("system.admin_content")),
        ],
    },
    Definition {
        id: "comment.admin_new",
        def: &[
            ("title", Str("Published comments")),
            ("route_name", Str("comment.admin")),
            ("parent_id", Str("comment.admin")),
        ],
    },
    Definition {
        id: "comment.admin_approval",
        def: &[
            ("title", Str("Unapproved comments")),
            ("route_name", Str("comment.admin_approval")),
            (
                "class",
                Str(r"Drupal\comment\Plugin\Menu\LocalTask\UnapprovedComments"),
            ),
            ("parent_id", Str("comment.admin")),
            ("weight", Int(1)),
            ("cache_tags", List(&[Str("comment_list")])),
        ],
    },
    Definition {
        id: "entity.comment_type.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.comment_type.edit_form")),
            ("base_route", Str("entity.comment_type.edit_form")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "comment_type_add",
    def: &[
        ("route_name", Str("entity.comment_type.add_form")),
        ("title", Str("Add comment type")),
        ("appears_on", List(&[Str("entity.comment_type.collection")])),
    ],
}];
