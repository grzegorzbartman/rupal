//! The `hook_schema()` arrays of the modules that the installer creates
//! tables for (module name => tables) and the `schemaDefinition()` arrays of
//! `MenuTreeStorage` (`menu_tree`) and `MatcherDumper` (`router`). Rupal's
//! declaration of the tables that PHP Drupal
//! 12.0.0-rc1 creates (data compatibility): drafted once from PHP's
//! arrays and maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Str};

pub(crate) static HOOK_SCHEMA: Val = Map(&[
    ("node", Map(&[("node_access", NODE_NODE_ACCESS)])),
    ("user", Map(&[("users_data", USER_USERS_DATA)])),
    ("file", Map(&[("file_usage", FILE_FILE_USAGE)])),
    (
        "layout_builder",
        Map(&[("inline_block_usage", LAYOUT_BUILDER_INLINE_BLOCK_USAGE)]),
    ),
    (
        "menu_tree",
        Map(&[
            ("description", Str("Contains the menu tree hierarchy.")),
            ("fields", MENU_TREE_FIELDS),
            ("indexes", MENU_TREE_INDEXES),
            ("primary key", MENU_TREE_PRIMARY_KEY),
            ("unique keys", MENU_TREE_UNIQUE_KEYS),
        ]),
    ),
    (
        "router",
        Map(&[
            (
                "description",
                Str("Maps paths to various callbacks (access, page and title)"),
            ),
            ("fields", ROUTER_FIELDS),
            ("indexes", ROUTER_INDEXES),
            ("primary key", ROUTER_PRIMARY_KEY),
        ]),
    ),
    (
        "comment",
        Map(&[(
            "comment_entity_statistics",
            COMMENT_COMMENT_ENTITY_STATISTICS,
        )]),
    ),
    (
        "locale",
        Map(&[
            ("locales_source", LOCALE_LOCALES_SOURCE),
            ("locales_target", LOCALE_LOCALES_TARGET),
            ("locales_location", LOCALE_LOCALES_LOCATION),
            ("locale_file", LOCALE_LOCALE_FILE),
        ]),
    ),
    (
        "workspaces",
        Map(&[
            ("workspace_association", WORKSPACES_WORKSPACE_ASSOCIATION),
            (
                "workspace_association_revision",
                WORKSPACES_WORKSPACE_ASSOCIATION_REVISION,
            ),
        ]),
    ),
]);

const NODE_NODE_ACCESS: Val = Map(&[
    (
        "description",
        Str(
            "Identifies which realm/grant pairs a user must possess in order to view, update, or delete specific nodes.",
        ),
    ),
    (
        "fields",
        Map(&[
            (
                "nid",
                Map(&[
                    ("description", Str("The {node}.nid this record affects.")),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("description", Str("The {language}.langcode of this node.")),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(12)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "fallback",
                Map(&[
                    (
                        "description",
                        Str(
                            "Boolean indicating whether this record should be used as a fallback if a language condition is not provided.",
                        ),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(1)),
                    ("size", Str("tiny")),
                ]),
            ),
            (
                "gid",
                Map(&[
                    (
                        "description",
                        Str(
                            "The grant ID a user must possess in the specified realm to gain this row's privileges on the node.",
                        ),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "realm",
                Map(&[
                    (
                        "description",
                        Str(
                            "The realm in which the user must possess the grant ID. Modules can define one or more realms by implementing hook_node_grants().",
                        ),
                    ),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(255)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "grant_view",
                Map(&[
                    (
                        "description",
                        Str(
                            "Boolean indicating whether a user with the realm/grant pair can view this node.",
                        ),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("size", Str("tiny")),
                ]),
            ),
            (
                "grant_update",
                Map(&[
                    (
                        "description",
                        Str(
                            "Boolean indicating whether a user with the realm/grant pair can edit this node.",
                        ),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("size", Str("tiny")),
                ]),
            ),
            (
                "grant_delete",
                Map(&[
                    (
                        "description",
                        Str(
                            "Boolean indicating whether a user with the realm/grant pair can delete this node.",
                        ),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("size", Str("tiny")),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[Str("nid"), Str("gid"), Str("realm"), Str("langcode")]),
    ),
    (
        "foreign keys",
        Map(&[(
            "affected_node",
            Map(&[
                ("table", Str("node")),
                ("columns", Map(&[("nid", Str("nid"))])),
            ]),
        )]),
    ),
]);

const USER_USERS_DATA: Val = Map(&[
    (
        "description",
        Str("Stores module data as key/value pairs per user."),
    ),
    (
        "fields",
        Map(&[
            (
                "uid",
                Map(&[
                    ("description", Str("The {users}.uid this record affects.")),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "module",
                Map(&[
                    (
                        "description",
                        Str("The name of the module declaring the variable."),
                    ),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(50)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "name",
                Map(&[
                    ("description", Str("The identifier of the data.")),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "value",
                Map(&[
                    ("description", Str("The value.")),
                    ("type", Str("blob")),
                    ("not null", Bool(false)),
                    ("size", Str("big")),
                ]),
            ),
            (
                "serialized",
                Map(&[
                    ("description", Str("Whether value is serialized.")),
                    ("type", Str("int")),
                    ("size", Str("tiny")),
                    ("unsigned", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[Str("uid"), Str("module"), Str("name")]),
    ),
    (
        "indexes",
        Map(&[
            ("module", List(&[Str("module")])),
            ("name", List(&[Str("name")])),
        ]),
    ),
    (
        "foreign keys",
        Map(&[(
            "data_user",
            Map(&[
                ("table", Str("users")),
                ("columns", Map(&[("uid", Str("uid"))])),
            ]),
        )]),
    ),
]);

const FILE_FILE_USAGE: Val = Map(&[
    ("description", Str("Track where a file is used.")),
    (
        "fields",
        Map(&[
            (
                "fid",
                Map(&[
                    ("description", Str("File ID.")),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                ]),
            ),
            (
                "module",
                Map(&[
                    (
                        "description",
                        Str("The name of the module that is using the file."),
                    ),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(50)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "type",
                Map(&[
                    (
                        "description",
                        Str("The name of the object type in which the file is used."),
                    ),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(64)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                ]),
            ),
            (
                "id",
                Map(&[
                    (
                        "description",
                        Str("The primary key of the object using the file."),
                    ),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(64)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "count",
                Map(&[
                    (
                        "description",
                        Str("The number of times this file is used by this object."),
                    ),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[Str("fid"), Str("type"), Str("id"), Str("module")]),
    ),
    (
        "indexes",
        Map(&[
            ("type_id", List(&[Str("type"), Str("id")])),
            ("fid_count", List(&[Str("fid"), Str("count")])),
            ("fid_module", List(&[Str("fid"), Str("module")])),
        ]),
    ),
]);

const LAYOUT_BUILDER_INLINE_BLOCK_USAGE: Val = Map(&[
    (
        "description",
        Str("Track where a block_content entity is used."),
    ),
    (
        "fields",
        Map(&[
            (
                "block_content_id",
                Map(&[
                    ("description", Str("The block_content entity ID.")),
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                ]),
            ),
            (
                "layout_entity_type",
                Map(&[
                    ("description", Str("The entity type of the parent entity.")),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(32)),
                    ("not null", Bool(false)),
                    ("default", Str("")),
                ]),
            ),
            (
                "layout_entity_id",
                Map(&[
                    ("description", Str("The ID of the parent entity.")),
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(false)),
                    ("default", Int(0)),
                ]),
            ),
        ]),
    ),
    ("primary key", List(&[Str("block_content_id")])),
    (
        "indexes",
        Map(&[(
            "type_id",
            List(&[Str("layout_entity_type"), Str("layout_entity_id")]),
        )]),
    ),
]);

const MENU_TREE_FIELDS: Val = Map(&[
    (
        "menu_name",
        Map(&[
            (
                "description",
                Str(
                    "The menu name. All links with the same menu name (such as 'tools') are part of the same menu.",
                ),
            ),
            ("type", Str("varchar_ascii")),
            ("length", Int(32)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "mlid",
        Map(&[
            (
                "description",
                Str("The menu link ID (mlid) is the integer primary key."),
            ),
            ("type", Str("serial")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
        ]),
    ),
    (
        "id",
        Map(&[
            ("description", Str("Unique machine name: the plugin ID.")),
            ("type", Str("varchar_ascii")),
            ("length", Int(255)),
            ("not null", Bool(true)),
        ]),
    ),
    (
        "parent",
        Map(&[
            (
                "description",
                Str("The plugin ID for the parent of this link."),
            ),
            ("type", Str("varchar_ascii")),
            ("length", Int(255)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "route_name",
        Map(&[
            (
                "description",
                Str("The machine name of a defined Symfony Route this menu link represents."),
            ),
            ("type", Str("varchar_ascii")),
            ("length", Int(255)),
        ]),
    ),
    (
        "route_param_key",
        Map(&[
            (
                "description",
                Str("An encoded string of route parameters for loading by route."),
            ),
            ("type", Str("varchar")),
            ("length", Int(2048)),
        ]),
    ),
    (
        "route_parameters",
        Map(&[
            (
                "description",
                Str("Serialized array of route parameters of this menu link."),
            ),
            ("type", Str("blob")),
            ("size", Str("big")),
            ("not null", Bool(false)),
            ("serialize", Bool(true)),
        ]),
    ),
    (
        "url",
        Map(&[
            (
                "description",
                Str("The external path this link points to (when not using a route)."),
            ),
            ("type", Str("varchar")),
            ("length", Int(2048)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "title",
        Map(&[
            (
                "description",
                Str("The serialized title for the link. May be a TranslatableMarkup."),
            ),
            ("type", Str("blob")),
            ("size", Str("big")),
            ("not null", Bool(false)),
            ("serialize", Bool(true)),
        ]),
    ),
    (
        "description",
        Map(&[
            (
                "description",
                Str(
                    "The serialized description of this link - used for admin pages and title attribute. May be a TranslatableMarkup.",
                ),
            ),
            ("type", Str("blob")),
            ("size", Str("big")),
            ("not null", Bool(false)),
            ("serialize", Bool(true)),
        ]),
    ),
    (
        "class",
        Map(&[
            ("description", Str("The class for this link plugin.")),
            ("type", Str("text")),
            ("not null", Bool(false)),
        ]),
    ),
    (
        "options",
        Map(&[
            (
                "description",
                Str(
                    "A serialized array of URL options, such as a query string or HTML attributes.",
                ),
            ),
            ("type", Str("blob")),
            ("size", Str("big")),
            ("not null", Bool(false)),
            ("serialize", Bool(true)),
        ]),
    ),
    (
        "provider",
        Map(&[
            (
                "description",
                Str("The name of the module that generated this link."),
            ),
            ("type", Str("varchar_ascii")),
            ("length", Int(50)),
            ("not null", Bool(true)),
            ("default", Str("system")),
        ]),
    ),
    (
        "enabled",
        Map(&[
            (
                "description",
                Str(
                    "A flag for whether the link should be rendered in menus. (0 = a disabled menu link that may be shown on admin screens, 1 = a normal, visible link)",
                ),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(1)),
            ("size", Str("small")),
        ]),
    ),
    (
        "discovered",
        Map(&[
            (
                "description",
                Str("A flag for whether the link was discovered, so can be purged on rebuild"),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
            ("size", Str("small")),
        ]),
    ),
    (
        "expanded",
        Map(&[
            (
                "description",
                Str(
                    "Flag for whether this link should be rendered as expanded in menus - expanded links always have their child links displayed, instead of only when the link is in the active trail (1 = expanded, 0 = not expanded)",
                ),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
            ("size", Str("small")),
        ]),
    ),
    (
        "weight",
        Map(&[
            (
                "description",
                Str("Link weight among links in the same menu at the same depth."),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "metadata",
        Map(&[
            (
                "description",
                Str("A serialized array of data that may be used by the plugin instance."),
            ),
            ("type", Str("blob")),
            ("size", Str("big")),
            ("not null", Bool(false)),
            ("serialize", Bool(true)),
        ]),
    ),
    (
        "has_children",
        Map(&[
            (
                "description",
                Str(
                    "Flag indicating whether any enabled links have this link as a parent (1 = enabled children exist, 0 = no enabled children).",
                ),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
            ("size", Str("small")),
        ]),
    ),
    (
        "depth",
        Map(&[
            (
                "description",
                Str(
                    "The depth relative to the top level. A link with empty parent will have depth == 1.",
                ),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
            ("size", Str("small")),
        ]),
    ),
    (
        "p1",
        Map(&[
            (
                "description",
                Str(
                    "The first mlid in the materialized path. If N = depth, then pN must equal the mlid. If depth > 1 then p(N-1) must equal the parent link mlid. All pX where X > depth must equal zero. The columns p1 .. p9 are also called the parents.",
                ),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p2",
        Map(&[
            (
                "description",
                Str("The second mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p3",
        Map(&[
            (
                "description",
                Str("The third mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p4",
        Map(&[
            (
                "description",
                Str("The fourth mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p5",
        Map(&[
            (
                "description",
                Str("The fifth mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p6",
        Map(&[
            (
                "description",
                Str("The sixth mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p7",
        Map(&[
            (
                "description",
                Str("The seventh mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p8",
        Map(&[
            (
                "description",
                Str("The eighth mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "p9",
        Map(&[
            (
                "description",
                Str("The ninth mlid in the materialized path. See p1."),
            ),
            ("type", Str("int")),
            ("unsigned", Bool(true)),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "form_class",
        Map(&[
            ("description", Str("meh")),
            ("type", Str("varchar")),
            ("length", Int(255)),
        ]),
    ),
]);

const MENU_TREE_INDEXES: Val = Map(&[
    (
        "menu_parents",
        List(&[
            Str("menu_name"),
            Str("p1"),
            Str("p2"),
            Str("p3"),
            Str("p4"),
            Str("p5"),
            Str("p6"),
            Str("p7"),
            Str("p8"),
            Str("p9"),
        ]),
    ),
    (
        "menu_parent_expand_child",
        List(&[
            Str("menu_name"),
            Str("expanded"),
            Str("has_children"),
            List(&[Str("parent"), Int(16)]),
        ]),
    ),
    (
        "route_values",
        List(&[
            List(&[Str("route_name"), Int(32)]),
            List(&[Str("route_param_key"), Int(16)]),
        ]),
    ),
]);

const MENU_TREE_PRIMARY_KEY: Val = List(&[Str("mlid")]);

const MENU_TREE_UNIQUE_KEYS: Val = Map(&[("id", List(&[Str("id")]))]);

const ROUTER_FIELDS: Val = Map(&[
    (
        "name",
        Map(&[
            (
                "description",
                Str("Primary Key: Machine name of this route"),
            ),
            ("type", Str("varchar_ascii")),
            ("length", Int(255)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "path",
        Map(&[
            ("description", Str("The path for this URI")),
            ("type", Str("varchar")),
            ("length", Int(255)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "pattern_outline",
        Map(&[
            ("description", Str("The pattern")),
            ("type", Str("varchar")),
            ("length", Int(255)),
            ("not null", Bool(true)),
            ("default", Str("")),
        ]),
    ),
    (
        "fit",
        Map(&[
            (
                "description",
                Str("A numeric representation of how specific the path is."),
            ),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
        ]),
    ),
    (
        "route",
        Map(&[
            ("description", Str("A serialized Route object")),
            ("type", Str("blob")),
            ("size", Str("big")),
        ]),
    ),
    (
        "number_parts",
        Map(&[
            ("description", Str("Number of parts in this router path.")),
            ("type", Str("int")),
            ("not null", Bool(true)),
            ("default", Int(0)),
            ("size", Str("small")),
        ]),
    ),
    (
        "alias",
        Map(&[
            ("description", Str("The alias of the route, if applicable.")),
            ("type", Str("varchar_ascii")),
            ("length", Int(255)),
        ]),
    ),
]);

const ROUTER_INDEXES: Val = Map(&[
    (
        "pattern_outline_parts",
        List(&[Str("pattern_outline"), Str("number_parts")]),
    ),
    ("alias", List(&[Str("alias")])),
]);

const ROUTER_PRIMARY_KEY: Val = List(&[Str("name")]);

const COMMENT_COMMENT_ENTITY_STATISTICS: Val = Map(&[
    (
        "description",
        Str(
            "Maintains statistics of entity and comments posts to show \"new\" and \"updated\" flags.",
        ),
    ),
    (
        "fields",
        Map(&[
            (
                "entity_id",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    (
                        "description",
                        Str("The entity_id of the entity for which the statistics are compiled."),
                    ),
                ]),
            ),
            (
                "entity_type",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("not null", Bool(true)),
                    ("default", Str("node")),
                    ("length", Int(32)),
                    (
                        "description",
                        Str("The entity_type of the entity to which this comment is a reply."),
                    ),
                ]),
            ),
            (
                "field_name",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(32)),
                    (
                        "description",
                        Str("The field_name of the field that was used to add this comment."),
                    ),
                ]),
            ),
            (
                "cid",
                Map(&[
                    ("type", Str("int")),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("description", Str("The {comment}.cid of the last comment.")),
                ]),
            ),
            (
                "last_comment_timestamp",
                Map(&[
                    ("type", Str("int")),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    (
                        "description",
                        Str(
                            "The Unix timestamp of the last comment that was posted within this node, from {comment}.changed.",
                        ),
                    ),
                    ("size", Str("big")),
                ]),
            ),
            (
                "last_comment_name",
                Map(&[
                    ("type", Str("varchar")),
                    ("length", Int(60)),
                    ("not null", Bool(false)),
                    (
                        "description",
                        Str(
                            "The name of the latest author to post a comment on this node, from {comment}.name.",
                        ),
                    ),
                ]),
            ),
            (
                "last_comment_uid",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    (
                        "description",
                        Str(
                            "The user ID of the latest author to post a comment on this node, from {comment}.uid.",
                        ),
                    ),
                ]),
            ),
            (
                "comment_count",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    (
                        "description",
                        Str("The total number of comments on this entity."),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[Str("entity_id"), Str("entity_type"), Str("field_name")]),
    ),
    (
        "indexes",
        Map(&[
            (
                "last_comment_timestamp",
                List(&[Str("last_comment_timestamp")]),
            ),
            ("comment_count", List(&[Str("comment_count")])),
            ("last_comment_uid", List(&[Str("last_comment_uid")])),
        ]),
    ),
    (
        "foreign keys",
        Map(&[(
            "last_comment_author",
            Map(&[
                ("table", Str("users")),
                ("columns", Map(&[("last_comment_uid", Str("uid"))])),
            ]),
        )]),
    ),
]);

const LOCALE_LOCALES_SOURCE: Val = Map(&[
    ("description", Str("List of English source strings.")),
    (
        "fields",
        Map(&[
            (
                "lid",
                Map(&[
                    ("type", Str("serial")),
                    ("not null", Bool(true)),
                    ("unsigned", Bool(true)),
                    ("description", Str("Unique identifier of this string.")),
                ]),
            ),
            (
                "source",
                Map(&[
                    ("type", Str("text")),
                    ("description", Str("The original string in English.")),
                    ("not null", Bool(true)),
                    ("mysql_type", Str("blob")),
                ]),
            ),
            (
                "context",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("description", Str("The context this string applies to.")),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(255)),
                ]),
            ),
            (
                "version",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str(
                            "Version of Drupal where the string was last used (for locales optimization).",
                        ),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("none")),
                    ("length", Int(20)),
                ]),
            ),
        ]),
    ),
    ("primary key", List(&[Str("lid")])),
    (
        "indexes",
        Map(&[(
            "source_context",
            List(&[List(&[Str("source"), Int(30)]), Str("context")]),
        )]),
    ),
]);

const LOCALE_LOCALES_TARGET: Val = Map(&[
    ("description", Str("Stores translated versions of strings.")),
    (
        "fields",
        Map(&[
            (
                "lid",
                Map(&[
                    ("type", Str("int")),
                    (
                        "description",
                        Str("Source string ID. References {locales_source}.lid."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "translation",
                Map(&[
                    ("type", Str("text")),
                    (
                        "description",
                        Str("Translation string value in this language."),
                    ),
                    ("not null", Bool(true)),
                    ("mysql_type", Str("blob")),
                ]),
            ),
            (
                "language",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str("Language code. References {language}.langcode."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(12)),
                ]),
            ),
            (
                "customized",
                Map(&[
                    ("type", Str("int")),
                    (
                        "description",
                        Str("Boolean indicating whether the translation is custom to this site."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                ]),
            ),
        ]),
    ),
    ("primary key", List(&[Str("language"), Str("lid")])),
    ("indexes", Map(&[("lid", List(&[Str("lid")]))])),
    (
        "foreign keys",
        Map(&[(
            "locales_source",
            Map(&[
                ("table", Str("locales_source")),
                ("columns", Map(&[("lid", Str("lid"))])),
            ]),
        )]),
    ),
]);

const LOCALE_LOCALES_LOCATION: Val = Map(&[
    (
        "description",
        Str("Location information for source strings."),
    ),
    (
        "fields",
        Map(&[
            (
                "lid",
                Map(&[
                    ("type", Str("serial")),
                    ("not null", Bool(true)),
                    ("unsigned", Bool(true)),
                    ("description", Str("Unique identifier of this location.")),
                ]),
            ),
            (
                "sid",
                Map(&[
                    ("type", Str("int")),
                    ("description", Str("Unique identifier of this string.")),
                    ("not null", Bool(true)),
                ]),
            ),
            (
                "type",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str("The location type (file, config, path, etc)."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(50)),
                ]),
            ),
            (
                "name",
                Map(&[
                    ("type", Str("varchar")),
                    (
                        "description",
                        Str("Type dependent location information (file name, path, etc)."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(255)),
                ]),
            ),
            (
                "version",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str("Version of Drupal where the location was found."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("none")),
                    ("length", Int(20)),
                ]),
            ),
        ]),
    ),
    ("primary key", List(&[Str("lid")])),
    (
        "indexes",
        Map(&[
            ("string_type", List(&[Str("sid"), Str("type")])),
            ("type_name", List(&[Str("type"), Str("name")])),
        ]),
    ),
    (
        "foreign keys",
        Map(&[(
            "locales_source",
            Map(&[
                ("table", Str("locales_source")),
                ("columns", Map(&[("sid", Str("lid"))])),
            ]),
        )]),
    ),
]);

const LOCALE_LOCALE_FILE: Val = Map(&[
    (
        "description",
        Str("File import status information for interface translation files."),
    ),
    (
        "fields",
        Map(&[
            (
                "project",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str("A unique short name to identify the project the file belongs to."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(255)),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    (
                        "description",
                        Str("Language code of this translation. References {language}.langcode."),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(12)),
                ]),
            ),
            (
                "filename",
                Map(&[
                    ("type", Str("varchar")),
                    ("description", Str("Filename of the imported file.")),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(255)),
                ]),
            ),
            (
                "version",
                Map(&[
                    ("type", Str("varchar")),
                    ("description", Str("Version tag of the imported file.")),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(128)),
                ]),
            ),
            (
                "uri",
                Map(&[
                    ("type", Str("varchar")),
                    (
                        "description",
                        Str(
                            "URI of the remote file, the resulting local file or the locally imported file.",
                        ),
                    ),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(255)),
                ]),
            ),
            (
                "timestamp",
                Map(&[
                    ("type", Str("int")),
                    ("description", Str("Unix timestamp of the imported file.")),
                    ("size", Str("big")),
                    ("not null", Bool(false)),
                    ("default", Int(0)),
                ]),
            ),
            (
                "hash",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("description", Str("The hash of the imported file.")),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("length", Int(32)),
                ]),
            ),
            (
                "last_checked",
                Map(&[
                    ("type", Str("int")),
                    (
                        "description",
                        Str(
                            "Unix timestamp of the last time this translation was confirmed to be the most recent release available.",
                        ),
                    ),
                    ("size", Str("big")),
                    ("not null", Bool(false)),
                    ("default", Int(0)),
                ]),
            ),
        ]),
    ),
    ("primary key", List(&[Str("project"), Str("langcode")])),
]);

const WORKSPACES_WORKSPACE_ASSOCIATION: Val = Map(&[
    (
        "description",
        Str("Stores the latest entity revisions tracked by a workspace."),
    ),
    (
        "fields",
        Map(&[
            (
                "workspace",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("description", Str("The workspace ID.")),
                ]),
            ),
            (
                "target_entity_type_id",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(32)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("description", Str("The ID of the associated entity type.")),
                ]),
            ),
            (
                "target_entity_id",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("description", Str("The ID of the associated entity.")),
                ]),
            ),
            (
                "target_entity_id_string",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    (
                        "description",
                        Str("The string ID of the associated entity."),
                    ),
                ]),
            ),
            (
                "target_entity_revision_id",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    (
                        "description",
                        Str("The revision ID of the associated entity."),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[
            Str("workspace"),
            Str("target_entity_type_id"),
            Str("target_entity_id"),
            Str("target_entity_id_string"),
        ]),
    ),
    (
        "indexes",
        Map(&[(
            "target_entity_revision_id",
            List(&[Str("target_entity_revision_id")]),
        )]),
    ),
]);

const WORKSPACES_WORKSPACE_ASSOCIATION_REVISION: Val = Map(&[
    (
        "description",
        Str("Stores all entity revisions tracked by a workspace."),
    ),
    (
        "fields",
        Map(&[
            (
                "workspace",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("description", Str("The workspace ID.")),
                ]),
            ),
            (
                "target_entity_type_id",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(32)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    ("description", Str("The ID of the associated entity type.")),
                ]),
            ),
            (
                "target_entity_id",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    ("description", Str("The ID of the associated entity.")),
                ]),
            ),
            (
                "target_entity_id_string",
                Map(&[
                    ("type", Str("varchar_ascii")),
                    ("length", Int(128)),
                    ("not null", Bool(true)),
                    ("default", Str("")),
                    (
                        "description",
                        Str("The string ID of the associated entity."),
                    ),
                ]),
            ),
            (
                "target_entity_revision_id",
                Map(&[
                    ("type", Str("int")),
                    ("unsigned", Bool(true)),
                    ("not null", Bool(true)),
                    (
                        "description",
                        Str("The revision ID of the associated entity."),
                    ),
                ]),
            ),
            (
                "initial_revision",
                Map(&[
                    ("type", Str("int")),
                    ("size", Str("tiny")),
                    ("not null", Bool(true)),
                    ("default", Int(0)),
                    (
                        "description",
                        Str("Whether this entity was created in the workspace."),
                    ),
                ]),
            ),
        ]),
    ),
    (
        "primary key",
        List(&[
            Str("workspace"),
            Str("target_entity_type_id"),
            Str("target_entity_id"),
            Str("target_entity_id_string"),
            Str("target_entity_revision_id"),
        ]),
    ),
    (
        "indexes",
        Map(&[("initial_revision", List(&[Str("initial_revision")]))]),
    ),
]);
