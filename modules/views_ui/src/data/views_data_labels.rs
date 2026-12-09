//! Labels of the views data tables and fields (group, base title, field
//! titles, help, handler IDs per handler type) that the Views UI shows.
//! Rupal's declaration: drafted once from PHP Drupal
//! 12.0.0-rc1's views data (`tests/fixtures/views_data_labels.php`) and
//! maintained here.

use rupal_php_compat::val::Val::{self, Bool, List, Map, Str};

pub(crate) static VIEWS_DATA_LABELS: Val = Map(&[
    ("watchdog", WATCHDOG),
    ("user__user_picture", USER_USER_PICTURE),
    // the multiple value field of the standard profile.
    ("node__field_tags", NODE_FIELD_TAGS),
    ("block_content__body", BLOCK_CONTENT_BODY),
    ("block_content_revision__body", BLOCK_CONTENT_REVISION_BODY),
    ("views", VIEWS),
    ("block_content", BLOCK_CONTENT),
    ("file_managed", FILE_MANAGED),
    ("menu_link_content", MENU_LINK_CONTENT),
    ("node", NODE),
    ("path_alias", PATH_ALIAS),
    ("taxonomy_term_data", TAXONOMY_TERM_DATA),
    ("users", USERS),
    ("block_content_field_data", BLOCK_CONTENT_FIELD_DATA),
    ("block_content_revision", BLOCK_CONTENT_REVISION),
    ("block_content_field_revision", BLOCK_CONTENT_FIELD_REVISION),
    ("file_usage", FILE_USAGE),
    ("node_field_data", NODE_FIELD_DATA),
    ("node_revision", NODE_REVISION),
    ("node_field_revision", NODE_FIELD_REVISION),
    ("node_access", NODE_ACCESS),
    ("taxonomy_term_field_data", TAXONOMY_TERM_FIELD_DATA),
    ("taxonomy_term_revision", TAXONOMY_TERM_REVISION),
    ("taxonomy_term_field_revision", TAXONOMY_TERM_FIELD_REVISION),
    ("taxonomy_term__parent", TAXONOMY_TERM_PARENT),
    (
        "taxonomy_term_revision__parent",
        TAXONOMY_TERM_REVISION_PARENT,
    ),
    ("taxonomy_index", TAXONOMY_INDEX),
    ("users_field_data", USERS_FIELD_DATA),
    ("user__roles", USER_ROLES),
    ("views_entity_block_content", VIEWS_ENTITY_BLOCK_CONTENT),
    ("views_entity_file", VIEWS_ENTITY_FILE),
    ("views_entity_node", VIEWS_ENTITY_NODE),
    ("views_entity_taxonomy_term", VIEWS_ENTITY_TAXONOMY_TERM),
    ("views_entity_user", VIEWS_ENTITY_USER),
]);

const WATCHDOG: Val = Map(&[
    ("group", Str("Watchdog")),
    ("base_title", Str("Log entries")),
    (
        "fields",
        Map(&[
            (
                "wid",
                Map(&[
                    ("title", Str("WID")),
                    ("help", Str("Unique watchdog event ID.")),
                    ("field id", Str("standard")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid",
                Map(&[
                    ("title", Str("UID")),
                    (
                        "help",
                        Str("The user ID of the user on which the log entry was written."),
                    ),
                    ("field id", Str("standard")),
                    ("filter id", Str("numeric")),
                    ("argument id", Str("numeric")),
                    ("relationship title", Str("User")),
                    (
                        "relationship help",
                        Str("The user on which the log entry as written."),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "type",
                Map(&[
                    ("title", Str("Type")),
                    (
                        "help",
                        Str(
                            "The type of the log entry, for example \"user\" or \"page not found\".",
                        ),
                    ),
                    ("field id", Str("standard")),
                    ("filter id", Str("dblog_types")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "message",
                Map(&[
                    ("title", Str("Message")),
                    ("help", Str("The actual message of the log entry.")),
                    ("field id", Str("dblog_message")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "variables",
                Map(&[
                    ("title", Str("Variables")),
                    (
                        "help",
                        Str("The variables of the log entry in a serialized format."),
                    ),
                    ("field id", Str("serialized")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "severity",
                Map(&[
                    ("title", Str("Severity level")),
                    (
                        "help",
                        Str(
                            "The severity level of the event; ranges from 0 (Emergency) to 7 (Debug).",
                        ),
                    ),
                    ("field id", Str("machine_name")),
                    ("filter id", Str("in_operator")),
                    ("sort id", Str("standard")),
                    ("types", List(&[Str("field"), Str("filter"), Str("sort")])),
                ]),
            ),
            (
                "link",
                Map(&[
                    ("title", Str("Operations")),
                    ("help", Str("Operation links for the event.")),
                    ("field id", Str("dblog_operations")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "location",
                Map(&[
                    ("title", Str("Location")),
                    ("help", Str("URL of the origin of the event.")),
                    ("field id", Str("standard")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "referer",
                Map(&[
                    ("title", Str("Referer")),
                    ("help", Str("URL of the previous page.")),
                    ("field id", Str("standard")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "hostname",
                Map(&[
                    ("title", Str("Hostname")),
                    ("help", Str("Hostname of the user who triggered the event.")),
                    ("field id", Str("standard")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "timestamp",
                Map(&[
                    ("title", Str("Timestamp")),
                    ("help", Str("Date when the event occurred.")),
                    ("field id", Str("date")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const USER_USER_PICTURE: Val = Map(&[
    ("join", List(&[Str("users_field_data")])),
    (
        "fields",
        Map(&[
            (
                "user_picture",
                Map(&[
                    ("title", Str("Picture")),
                    ("title short", Str("Picture")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("field id", Str("field")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "user_picture_target_id",
                Map(&[
                    ("title", Str("Picture (user_picture:target_id)")),
                    ("title short", Str("Picture:target_id")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    ("relationship label", Str("image from user_picture")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_managed")),
                    (
                        "types",
                        List(&[
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "user_picture_alt",
                Map(&[
                    ("title", Str("Picture (user_picture:alt)")),
                    ("title short", Str("Picture:alt")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "user_picture_title",
                Map(&[
                    ("title", Str("Picture (user_picture:title)")),
                    ("title short", Str("Picture:title")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "user_picture_width",
                Map(&[
                    ("title", Str("Picture (user_picture:width)")),
                    ("title short", Str("Picture:width")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "user_picture_height",
                Map(&[
                    ("title", Str("Picture (user_picture:height)")),
                    ("title short", Str("Picture:height")),
                    ("group", Str("User")),
                    ("help", Str("Appears in: user.")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT_BODY: Val = Map(&[
    ("join", List(&[Str("block_content_field_data")])),
    (
        "fields",
        Map(&[
            (
                "body",
                Map(&[
                    ("title", Str("Body")),
                    ("title short", Str("Body")),
                    ("group", Str("Content block")),
                    ("help", Str("Appears in: basic.")),
                    ("field id", Str("field")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "body_value",
                Map(&[
                    ("title", Str("Body (body)")),
                    ("title short", Str("Body")),
                    ("group", Str("Content block")),
                    ("help", Str("Appears in: basic.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "body_format",
                Map(&[
                    ("title", Str("Body (body:format)")),
                    ("title short", Str("Body:format")),
                    ("group", Str("Content block")),
                    ("help", Str("Appears in: basic.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT_REVISION_BODY: Val = Map(&[
    ("join", List(&[Str("block_content_field_revision")])),
    (
        "fields",
        Map(&[
            (
                "body__revision_id",
                Map(&[
                    ("title", Str("Body")),
                    ("title short", Str("Body")),
                    ("group", Str("Content block (historical data)")),
                    ("help", Str("Appears in: basic.")),
                    ("field id", Str("field")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "body_value",
                Map(&[
                    ("title", Str("Body (body)")),
                    ("title short", Str("Body")),
                    ("group", Str("Content block (historical data)")),
                    ("help", Str("Appears in: basic.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "body_format",
                Map(&[
                    ("title", Str("Body (body:format)")),
                    ("title short", Str("Body:format")),
                    ("group", Str("Content block (historical data)")),
                    ("help", Str("Appears in: basic.")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const VIEWS: Val = Map(&[
    ("group", Str("Global")),
    ("join", List(&[Str("#global")])),
    (
        "fields",
        Map(&[
            (
                "random",
                Map(&[
                    ("title", Str("Random")),
                    ("help", Str("Randomize the display order.")),
                    ("sort id", Str("random")),
                    ("types", List(&[Str("sort")])),
                ]),
            ),
            (
                "null",
                Map(&[
                    ("title", Str("Null")),
                    (
                        "help",
                        Str(
                            "Allow a contextual filter value to be ignored. The query will not be altered by this contextual filter value. Can be used when contextual filter values come from the URL, and a part of the URL needs to be ignored.",
                        ),
                    ),
                    ("argument id", Str("null")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "nothing",
                Map(&[
                    ("title", Str("Custom text")),
                    ("help", Str("Provide custom text or link.")),
                    ("field id", Str("custom")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "counter",
                Map(&[
                    ("title", Str("View result counter")),
                    (
                        "help",
                        Str("Displays the actual position of the view result"),
                    ),
                    ("field id", Str("counter")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "area",
                Map(&[
                    ("title", Str("Text area")),
                    (
                        "help",
                        Str("Provide markup for the area using any available text format."),
                    ),
                    ("area id", Str("text")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "area_text_custom",
                Map(&[
                    ("title", Str("Unfiltered text")),
                    (
                        "help",
                        Str("Provide markup for the area with minimal filtering."),
                    ),
                    ("area id", Str("text_custom")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "title",
                Map(&[
                    ("title", Str("Title override")),
                    (
                        "help",
                        Str(
                            "Override the default view title for this view. This is useful to display an alternative title when a view is empty.",
                        ),
                    ),
                    ("area id", Str("title")),
                    ("area sub_type", Str("empty")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "view",
                Map(&[
                    ("title", Str("View area")),
                    ("help", Str("Insert a view inside an area.")),
                    ("area id", Str("view")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "result",
                Map(&[
                    ("title", Str("Result summary")),
                    (
                        "help",
                        Str("Shows result summary, for example the items per page."),
                    ),
                    ("area id", Str("result")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "messages",
                Map(&[
                    ("title", Str("Messages")),
                    ("help", Str("Displays messages in an area.")),
                    ("area id", Str("messages")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "http_status_code",
                Map(&[
                    ("title", Str("Response status code")),
                    (
                        "help",
                        Str(
                            "Alter the HTTP response status code used by this view, mostly helpful for empty results.",
                        ),
                    ),
                    ("area id", Str("http_status_code")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "combine",
                Map(&[
                    ("title", Str("Combine fields filter")),
                    (
                        "help",
                        Str("Combine multiple fields together and search by them."),
                    ),
                    ("filter id", Str("combine")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "dropbutton",
                Map(&[
                    ("title", Str("Dropbutton")),
                    ("help", Str("Display fields in a dropbutton.")),
                    ("field id", Str("dropbutton")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "display_link",
                Map(&[
                    ("title", Str("Link to display")),
                    (
                        "help",
                        Str(
                            "Displays a link to a path-based display of this view while keeping the filter criteria, sort criteria, pager settings and contextual filters.",
                        ),
                    ),
                    ("area id", Str("display_link")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_block",
                Map(&[
                    ("title", Str("Rendered entity - Block")),
                    ("help", Str("Displays a rendered Block entity in an area.")),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_block_content",
                Map(&[
                    ("title", Str("Rendered entity - Content block")),
                    (
                        "help",
                        Str("Displays a rendered Content block entity in an area."),
                    ),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_file",
                Map(&[
                    ("title", Str("Rendered entity - File")),
                    ("help", Str("Displays a rendered File entity in an area.")),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_menu_link_content",
                Map(&[
                    ("title", Str("Rendered entity - Custom menu link")),
                    (
                        "help",
                        Str("Displays a rendered Custom menu link entity in an area."),
                    ),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_node",
                Map(&[
                    ("title", Str("Rendered entity - Content")),
                    (
                        "help",
                        Str("Displays a rendered Content entity in an area."),
                    ),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_path_alias",
                Map(&[
                    ("title", Str("Rendered entity - URL alias")),
                    (
                        "help",
                        Str("Displays a rendered URL alias entity in an area."),
                    ),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_taxonomy_term",
                Map(&[
                    ("title", Str("Rendered entity - Taxonomy term")),
                    (
                        "help",
                        Str("Displays a rendered Taxonomy term entity in an area."),
                    ),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "entity_user",
                Map(&[
                    ("title", Str("Rendered entity - User")),
                    ("help", Str("Displays a rendered User entity in an area.")),
                    ("area id", Str("entity")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
            (
                "contextual_links",
                Map(&[
                    ("title", Str("Contextual Links")),
                    ("help", Str("Display fields in a contextual links menu.")),
                    ("field id", Str("contextual_links")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT: Val = Map(&[
    ("group", Str("Content block")),
    ("join", List(&[Str("block_content_field_data")])),
    ("table entity type", Str("block_content")),
    (
        "fields",
        Map(&[
            (
                "block_content_bulk_form",
                Map(&[
                    ("title", Str("Bulk update")),
                    (
                        "help",
                        Str("Allows users to apply an action to one or more items."),
                    ),
                    ("field id", Str("bulk_form")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "rendered_entity",
                Map(&[
                    ("field title", Str("Rendered entity")),
                    ("field help", Str("Renders an entity in a view mode.")),
                    ("field id", Str("rendered_entity")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "view_block_content",
                Map(&[
                    ("field title", Str("Link to Content block")),
                    (
                        "field help",
                        Str("Provide a view link to the Content block."),
                    ),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_block_content",
                Map(&[
                    ("field title", Str("Link to edit Content block")),
                    (
                        "field help",
                        Str("Provide an edit link to the Content block."),
                    ),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_block_content",
                Map(&[
                    ("field title", Str("Link to delete Content block")),
                    (
                        "field help",
                        Str("Provide a delete link to the Content block."),
                    ),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "uuid",
                Map(&[
                    ("title", Str("UUID")),
                    ("help", Str("The content block UUID.")),
                    ("entity field", Str("uuid")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The content block language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const FILE_MANAGED: Val = Map(&[
    ("group", Str("File")),
    ("base_title", Str("File")),
    ("table entity type", Str("file")),
    (
        "fields",
        Map(&[
            (
                "file_bulk_form",
                Map(&[
                    ("title", Str("Bulk update")),
                    (
                        "help",
                        Str("Allows users to apply an action to one or more items."),
                    ),
                    ("field id", Str("bulk_form")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "rendered_entity",
                Map(&[
                    ("field title", Str("Rendered entity")),
                    ("field help", Str("Renders an entity in a view mode.")),
                    ("field id", Str("rendered_entity")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_file",
                Map(&[
                    ("field title", Str("Link to delete File")),
                    ("field help", Str("Provide a delete link to the File.")),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "fid",
                Map(&[
                    ("title", Str("File ID")),
                    ("help", Str("The file ID.")),
                    ("entity field", Str("fid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("file_fid")),
                    ("relationship title", Str("File usage")),
                    (
                        "relationship help",
                        Str("Relate file entities to their usage."),
                    ),
                    ("relationship label", Str("File usage")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_usage")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "uuid",
                Map(&[
                    ("title", Str("UUID")),
                    ("help", Str("The file UUID.")),
                    ("entity field", Str("uuid")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The file language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid",
                Map(&[
                    ("title", Str("User ID")),
                    ("help", Str("The user ID of the file.")),
                    ("entity field", Str("uid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User who uploaded")),
                    ("relationship label", Str("User who uploaded")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "filename",
                Map(&[
                    ("title", Str("Filename")),
                    ("help", Str("Name of the file with no path components.")),
                    ("entity field", Str("filename")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uri",
                Map(&[
                    ("title", Str("URI")),
                    (
                        "help",
                        Str("The URI to access the file (either local or remote)."),
                    ),
                    ("entity field", Str("uri")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "filemime",
                Map(&[
                    ("title", Str("File MIME type")),
                    ("help", Str("The file's MIME type.")),
                    ("entity field", Str("filemime")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "filesize",
                Map(&[
                    ("title", Str("File size")),
                    ("help", Str("The size of the file in bytes.")),
                    ("entity field", Str("filesize")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Status")),
                    (
                        "help",
                        Str("The status of the file, temporary (FALSE) and permanent (TRUE)."),
                    ),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter id", Str("file_status")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("title", Str("Created")),
                    ("help", Str("The timestamp that the file was created.")),
                    ("entity field", Str("created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    ("help", Str("The timestamp that the file was last changed.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "extension",
                Map(&[
                    ("title", Str("Extension")),
                    ("help", Str("The extension of the file.")),
                    ("field id", Str("field")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "reverse_user_picture_user",
                Map(&[
                    ("relationship title", Str("User using Picture")),
                    (
                        "relationship help",
                        Str("Relate each User with a Picture set to the image."),
                    ),
                    ("relationship label", Str("user_picture")),
                    ("relationship id", Str("entity_reverse")),
                    ("relationship group", Str("User")),
                    ("relationship base", Str("users_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
        ]),
    ),
]);

const MENU_LINK_CONTENT: Val = Map(&[(
    "fields",
    Map(&[(
        "menu_link_content_bulk_form",
        Map(&[
            ("title", Str("Bulk update")),
            (
                "help",
                Str("Allows users to apply an action to one or more items."),
            ),
            ("field id", Str("bulk_form")),
            ("types", List(&[Str("field")])),
        ]),
    )]),
)]);

const NODE: Val = Map(&[
    ("group", Str("Content")),
    ("join", List(&[Str("node_field_data")])),
    ("table entity type", Str("node")),
    (
        "fields",
        Map(&[
            (
                "node_bulk_form",
                Map(&[
                    ("title", Str("Node operations bulk form")),
                    (
                        "help",
                        Str("Add a form element that lets you run operations on multiple nodes."),
                    ),
                    ("field id", Str("node_bulk_form")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "rendered_entity",
                Map(&[
                    ("field title", Str("Rendered entity")),
                    ("field help", Str("Renders an entity in a view mode.")),
                    ("field id", Str("rendered_entity")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "view_node",
                Map(&[
                    ("field title", Str("Link to Content")),
                    ("field help", Str("Provide a view link to the Content.")),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_node",
                Map(&[
                    ("field title", Str("Link to edit Content")),
                    ("field help", Str("Provide an edit link to the Content.")),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_node",
                Map(&[
                    ("field title", Str("Link to delete Content")),
                    ("field help", Str("Provide a delete link to the Content.")),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "uuid",
                Map(&[
                    ("title", Str("UUID")),
                    ("entity field", Str("uuid")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "node_listing_empty",
                Map(&[
                    ("title", Str("Empty Node Frontpage behavior")),
                    (
                        "help",
                        Str("Provides a link to the node add overview page."),
                    ),
                    ("area id", Str("node_listing_empty")),
                    ("types", List(&[Str("area")])),
                ]),
            ),
        ]),
    ),
]);

const PATH_ALIAS: Val = Map(&[(
    "fields",
    Map(&[(
        "path_alias_bulk_form",
        Map(&[
            ("title", Str("Bulk update")),
            (
                "help",
                Str("Allows users to apply an action to one or more items."),
            ),
            ("field id", Str("bulk_form")),
            ("types", List(&[Str("field")])),
        ]),
    )]),
)]);

const TAXONOMY_TERM_DATA: Val = Map(&[
    ("group", Str("Taxonomy term")),
    ("join", List(&[Str("taxonomy_term_field_data")])),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[
            (
                "taxonomy_term_bulk_form",
                Map(&[
                    ("title", Str("Bulk update")),
                    (
                        "help",
                        Str("Allows users to apply an action to one or more items."),
                    ),
                    ("field id", Str("bulk_form")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "rendered_entity",
                Map(&[
                    ("field title", Str("Rendered entity")),
                    ("field help", Str("Renders an entity in a view mode.")),
                    ("field id", Str("rendered_entity")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "view_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to Taxonomy term")),
                    (
                        "field help",
                        Str("Provide a view link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to edit Taxonomy term")),
                    (
                        "field help",
                        Str("Provide an edit link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to delete Taxonomy term")),
                    (
                        "field help",
                        Str("Provide a delete link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "uuid",
                Map(&[
                    ("title", Str("UUID")),
                    ("help", Str("The term UUID.")),
                    ("entity field", Str("uuid")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The term language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const USERS: Val = Map(&[
    ("group", Str("User")),
    ("join", List(&[Str("users_field_data")])),
    ("table entity type", Str("user")),
    (
        "fields",
        Map(&[
            (
                "user_bulk_form",
                Map(&[
                    ("title", Str("Bulk update")),
                    (
                        "help",
                        Str("Add a form element that lets you run operations on multiple users."),
                    ),
                    ("field id", Str("user_bulk_form")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "rendered_entity",
                Map(&[
                    ("field title", Str("Rendered entity")),
                    ("field help", Str("Renders an entity in a view mode.")),
                    ("field id", Str("rendered_entity")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "view_user",
                Map(&[
                    ("field title", Str("Link to User")),
                    ("field help", Str("Provide a view link to the User.")),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_user",
                Map(&[
                    ("field title", Str("Link to edit User")),
                    ("field help", Str("Provide an edit link to the User.")),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "uuid",
                Map(&[
                    ("title", Str("UUID")),
                    ("help", Str("The user UUID.")),
                    ("entity field", Str("uuid")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The user language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid_current",
                Map(&[
                    ("title", Str("Current")),
                    (
                        "help",
                        Str("Filter the view to the currently logged in user."),
                    ),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("user_current")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "data",
                Map(&[
                    ("title", Str("Data")),
                    ("help", Str("Provides access to the user data service.")),
                    ("field id", Str("user_data")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT_FIELD_DATA: Val = Map(&[
    ("group", Str("Content block")),
    ("base_title", Str("Content block")),
    ("table entity type", Str("block_content")),
    (
        "fields",
        Map(&[
            (
                "id",
                Map(&[
                    ("title", Str("Content block ID")),
                    ("help", Str("The content block ID.")),
                    ("entity field", Str("id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_id",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("help", Str("The revision ID.")),
                    ("entity field", Str("revision_id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "type",
                Map(&[
                    ("title", Str("Block type")),
                    ("help", Str("The block type.")),
                    ("entity field", Str("type")),
                    ("field id", Str("field")),
                    ("filter id", Str("bundle")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("help", Str("The content block language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "info",
                Map(&[
                    ("title", Str("Block description")),
                    ("help", Str("A brief description of your block.")),
                    ("entity field", Str("info")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    (
                        "help",
                        Str("The time that the content block was last edited."),
                    ),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "reusable",
                Map(&[
                    ("title", Str("Reusable")),
                    (
                        "help",
                        Str("A boolean indicating whether this block is reusable."),
                    ),
                    ("entity field", Str("reusable")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT_REVISION: Val = Map(&[
    ("group", Str("Content block revision")),
    (
        "join",
        List(&[
            Str("block_content_field_revision"),
            Str("block_content_field_data"),
        ]),
    ),
    ("table entity type", Str("block_content")),
    (
        "fields",
        Map(&[
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "latest_revision",
                Map(&[
                    ("title", Str("Is Latest Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "latest_translation_affected_revision",
                Map(&[
                    ("title", Str("Is Latest Translation Affected Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest translation affected revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_translation_affected_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The content block language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_user",
                Map(&[
                    ("title", Str("Revision user")),
                    (
                        "help",
                        Str("The user ID of the author of the current revision."),
                    ),
                    ("entity field", Str("revision_user")),
                    ("field id", Str("field")),
                    ("filter id", Str("user_name")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_created",
                Map(&[
                    ("title", Str("Revision create time")),
                    (
                        "help",
                        Str("The time that the current revision was created."),
                    ),
                    ("entity field", Str("revision_created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_log",
                Map(&[
                    ("title", Str("Revision log message")),
                    (
                        "help",
                        Str("The log entry explaining the changes in this revision."),
                    ),
                    ("entity field", Str("revision_log")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_default",
                Map(&[
                    ("title", Str("Default revision")),
                    (
                        "help",
                        Str(
                            "A flag indicating whether this was a default revision when it was saved.",
                        ),
                    ),
                    ("entity field", Str("revision_default")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const BLOCK_CONTENT_FIELD_REVISION: Val = Map(&[
    ("group", Str("Content block revision")),
    ("base_title", Str("Content block revisions")),
    ("join", List(&[Str("block_content_field_data")])),
    ("table entity type", Str("block_content")),
    (
        "fields",
        Map(&[
            (
                "id",
                Map(&[
                    ("title", Str("Content block ID")),
                    ("help", Str("The content block ID.")),
                    ("entity field", Str("id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    ("relationship title", Str("Content block")),
                    (
                        "relationship help",
                        Str("Get the actual Content block from a Content block revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("block_content_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_id",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("help", Str("The revision ID.")),
                    ("entity field", Str("revision_id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    ("relationship title", Str("Content block revision")),
                    (
                        "relationship help",
                        Str("Get the actual Content block from a Content block revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("block_content_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "view_block_content",
                Map(&[
                    ("field title", Str("Link to Content block")),
                    (
                        "field help",
                        Str("Provide a view link to the Content block."),
                    ),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_block_content",
                Map(&[
                    ("field title", Str("Link to edit Content block")),
                    (
                        "field help",
                        Str("Provide an edit link to the Content block."),
                    ),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_block_content",
                Map(&[
                    ("field title", Str("Link to delete Content block")),
                    (
                        "field help",
                        Str("Provide a delete link to the Content block."),
                    ),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("help", Str("The content block language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "info",
                Map(&[
                    ("title", Str("Block description")),
                    ("help", Str("A brief description of your block.")),
                    ("entity field", Str("info")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    (
                        "help",
                        Str("The time that the content block was last edited."),
                    ),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const FILE_USAGE: Val = Map(&[
    ("group", Str("File Usage")),
    (
        "join",
        List(&[
            Str("file_managed"),
            Str("node_field_data"),
            Str("users_field_data"),
            Str("comment"),
            Str("taxonomy_term_data"),
        ]),
    ),
    (
        "fields",
        Map(&[
            (
                "file_to_node",
                Map(&[
                    ("title", Str("Content")),
                    (
                        "help",
                        Str(
                            "Content that is associated with this file, usually because this file is in a field on the content.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("Content")),
                    ("relationship label", Str("Content")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("node_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "node_to_file",
                Map(&[
                    ("title", Str("File")),
                    (
                        "help",
                        Str(
                            "A file that is associated with this node, usually because it is in a field on the node.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("file_managed"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("File")),
                    ("relationship label", Str("File")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_managed")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "file_to_user",
                Map(&[
                    ("title", Str("User")),
                    (
                        "help",
                        Str(
                            "A user that is associated with this file, usually because this file is in a field on the user.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "user_to_file",
                Map(&[
                    ("title", Str("File")),
                    (
                        "help",
                        Str(
                            "A file that is associated with this user, usually because it is in a field on the user.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("file_managed"),
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("File")),
                    ("relationship label", Str("File")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_managed")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "file_to_comment",
                Map(&[
                    ("title", Str("Comment")),
                    (
                        "help",
                        Str(
                            "A comment that is associated with this file, usually because this file is in a field on the comment.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("Comment")),
                    ("relationship label", Str("Comment")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("comment_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "comment_to_file",
                Map(&[
                    ("title", Str("File")),
                    (
                        "help",
                        Str(
                            "A file that is associated with this comment, usually because it is in a field on the comment.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("file_managed"),
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("File")),
                    ("relationship label", Str("File")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_managed")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "file_to_taxonomy_term",
                Map(&[
                    ("title", Str("Taxonomy Term")),
                    (
                        "help",
                        Str(
                            "A taxonomy term that is associated with this file, usually because this file is in a field on the taxonomy term.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                            Str("taxonomy_term_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("Taxonomy Term")),
                    ("relationship label", Str("Taxonomy Term")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("taxonomy_term_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "taxonomy_term_to_file",
                Map(&[
                    ("title", Str("File")),
                    (
                        "help",
                        Str(
                            "A file that is associated with this taxonomy term, usually because it is in a field on the taxonomy term.",
                        ),
                    ),
                    (
                        "skip base",
                        List(&[
                            Str("file_managed"),
                            Str("node_field_data"),
                            Str("node_field_revision"),
                            Str("users_field_data"),
                            Str("comment_field_data"),
                        ]),
                    ),
                    ("relationship title", Str("File")),
                    ("relationship label", Str("File")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("file_managed")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "module",
                Map(&[
                    ("title", Str("Module")),
                    ("help", Str("The module managing this file relationship.")),
                    ("field id", Str("standard")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "type",
                Map(&[
                    ("title", Str("Entity type")),
                    (
                        "help",
                        Str("The type of entity that is related to the file."),
                    ),
                    ("field id", Str("standard")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "id",
                Map(&[
                    ("title", Str("Entity ID")),
                    (
                        "help",
                        Str("The ID of the entity that is related to the file."),
                    ),
                    ("field id", Str("numeric")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "count",
                Map(&[
                    ("title", Str("Use count")),
                    (
                        "help",
                        Str("The number of times the file is used by this entity."),
                    ),
                    ("field id", Str("numeric")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("types", List(&[Str("field"), Str("filter"), Str("sort")])),
                ]),
            ),
            (
                "entity_label",
                Map(&[
                    ("title", Str("Entity label")),
                    (
                        "help",
                        Str("The label of the entity that is related to the file."),
                    ),
                    ("field id", Str("entity_label")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
        ]),
    ),
]);

const NODE_FIELD_DATA: Val = Map(&[
    ("group", Str("Content")),
    ("base_title", Str("Content")),
    ("table entity type", Str("node")),
    (
        "fields",
        Map(&[
            (
                "nid",
                Map(&[
                    ("title", Str("ID")),
                    ("entity field", Str("nid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("node_nid")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "vid",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("entity field", Str("vid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "type",
                Map(&[
                    ("title", Str("Content type")),
                    ("entity field", Str("type")),
                    ("field id", Str("field")),
                    ("filter id", Str("bundle")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("node_type")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter label", Str("Published status")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid",
                Map(&[
                    ("title", Str("Authored by")),
                    ("help", Str("The username of the content author.")),
                    ("entity field", Str("uid")),
                    ("field id", Str("field")),
                    ("filter id", Str("user_name")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "title",
                Map(&[
                    ("title", Str("Title")),
                    ("entity field", Str("title")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("title", Str("Authored on")),
                    (
                        "help",
                        Str("The date and time that the content was created."),
                    ),
                    ("entity field", Str("created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    ("help", Str("The time that the node was last edited.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "promote",
                Map(&[
                    ("title", Str("Promoted")),
                    (
                        "help",
                        Str("A boolean indicating whether the node is promoted."),
                    ),
                    ("entity field", Str("promote")),
                    ("field id", Str("field")),
                    ("filter label", Str("Promoted status")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "sticky",
                Map(&[
                    ("title", Str("Sticky at top of lists")),
                    (
                        "help",
                        Str(
                            "A boolean indicating whether the node should sort to the top of content lists.",
                        ),
                    ),
                    ("entity field", Str("sticky")),
                    ("field id", Str("field")),
                    ("filter label", Str("Sticky status")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    (
                        "sort help",
                        Str(
                            "Whether or not the content is sticky. To list sticky content first, set this to descending.",
                        ),
                    ),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status_extra",
                Map(&[
                    ("title", Str("Published status or admin user")),
                    (
                        "help",
                        Str("Filters out unpublished content if the current user cannot view it."),
                    ),
                    ("filter label", Str("Published status or admin user")),
                    ("filter id", Str("node_status")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "created_fulldate",
                Map(&[
                    ("title", Str("Created date")),
                    ("help", Str("Date in the form of CCYYMMDD.")),
                    ("argument id", Str("date_fulldate")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_year_month",
                Map(&[
                    ("title", Str("Created year + month")),
                    ("help", Str("Date in the form of YYYYMM.")),
                    ("argument id", Str("date_year_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_year",
                Map(&[
                    ("title", Str("Created year")),
                    ("help", Str("Date in the form of YYYY.")),
                    ("argument id", Str("date_year")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_month",
                Map(&[
                    ("title", Str("Created month")),
                    ("help", Str("Date in the form of MM (01 - 12).")),
                    ("argument id", Str("date_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_day",
                Map(&[
                    ("title", Str("Created day")),
                    ("help", Str("Date in the form of DD (01 - 31).")),
                    ("argument id", Str("date_day")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_week",
                Map(&[
                    ("title", Str("Created week")),
                    ("help", Str("Date in the form of WW (01 - 53).")),
                    ("argument id", Str("date_week")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_fulldate",
                Map(&[
                    ("title", Str("Updated date")),
                    ("help", Str("Date in the form of CCYYMMDD.")),
                    ("argument id", Str("date_fulldate")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year_month",
                Map(&[
                    ("title", Str("Updated year + month")),
                    ("help", Str("Date in the form of YYYYMM.")),
                    ("argument id", Str("date_year_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year",
                Map(&[
                    ("title", Str("Updated year")),
                    ("help", Str("Date in the form of YYYY.")),
                    ("argument id", Str("date_year")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_month",
                Map(&[
                    ("title", Str("Updated month")),
                    ("help", Str("Date in the form of MM (01 - 12).")),
                    ("argument id", Str("date_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_day",
                Map(&[
                    ("title", Str("Updated day")),
                    ("help", Str("Date in the form of DD (01 - 31).")),
                    ("argument id", Str("date_day")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_week",
                Map(&[
                    ("title", Str("Updated week")),
                    ("help", Str("Date in the form of WW (01 - 53).")),
                    ("argument id", Str("date_week")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "uid_revision",
                Map(&[
                    ("title", Str("User has a revision")),
                    ("help", Str("All nodes where a certain user has a revision")),
                    ("filter id", Str("node_uid_revision")),
                    ("argument id", Str("node_uid_revision")),
                    ("types", List(&[Str("filter"), Str("argument")])),
                ]),
            ),
            (
                "term_node_tid",
                Map(&[
                    ("title", Str("Taxonomy terms on node")),
                    (
                        "help",
                        Str(
                            "Relate nodes to taxonomy terms, specifying which vocabulary or vocabularies to use. This relationship will cause duplicated records if there are multiple terms.",
                        ),
                    ),
                    ("field title", Str("All taxonomy terms")),
                    (
                        "field help",
                        Str(
                            "Display all taxonomy terms associated with a node from specified vocabularies.",
                        ),
                    ),
                    ("field id", Str("taxonomy_index_tid")),
                    ("field no group by", Bool(true)),
                    ("relationship label", Str("term")),
                    ("relationship id", Str("node_term_data")),
                    ("relationship base", Str("taxonomy_term_field_data")),
                    ("types", List(&[Str("field"), Str("relationship")])),
                ]),
            ),
            (
                "term_node_tid_depth",
                Map(&[
                    (
                        "help",
                        Str(
                            "Display content if it has the selected taxonomy terms, or children of the selected terms. Due to additional complexity, this has fewer options than the versions without depth.",
                        ),
                    ),
                    ("filter title", Str("Has taxonomy terms (with depth)")),
                    ("filter id", Str("taxonomy_index_tid_depth")),
                    ("argument title", Str("Has taxonomy term ID (with depth)")),
                    ("argument id", Str("taxonomy_index_tid_depth")),
                    ("types", List(&[Str("filter"), Str("argument")])),
                ]),
            ),
            (
                "term_node_tid_depth_modifier",
                Map(&[
                    ("title", Str("Has taxonomy term ID depth modifier")),
                    (
                        "help",
                        Str(
                            "Allows the \"depth\" for Taxonomy: Term ID (with depth) to be modified via an additional contextual filter value.",
                        ),
                    ),
                    ("argument id", Str("taxonomy_index_tid_depth_modifier")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
        ]),
    ),
]);

const NODE_REVISION: Val = Map(&[
    ("group", Str("Content revision")),
    (
        "join",
        List(&[Str("node_field_revision"), Str("node_field_data")]),
    ),
    ("table entity type", Str("node")),
    (
        "fields",
        Map(&[
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "latest_revision",
                Map(&[
                    ("title", Str("Is Latest Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "latest_translation_affected_revision",
                Map(&[
                    ("title", Str("Is Latest Translation Affected Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest translation affected revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_translation_affected_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_uid",
                Map(&[
                    ("title", Str("Revision user")),
                    (
                        "help",
                        Str("The user ID of the author of the current revision."),
                    ),
                    ("entity field", Str("revision_uid")),
                    ("field id", Str("field")),
                    ("filter id", Str("user_name")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_timestamp",
                Map(&[
                    ("title", Str("Revision create time")),
                    (
                        "help",
                        Str("The time that the current revision was created."),
                    ),
                    ("entity field", Str("revision_timestamp")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_log",
                Map(&[
                    ("title", Str("Revision log message")),
                    ("help", Str("Briefly describe the changes you have made.")),
                    ("entity field", Str("revision_log")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_default",
                Map(&[
                    ("title", Str("Default revision")),
                    (
                        "help",
                        Str(
                            "A flag indicating whether this was a default revision when it was saved.",
                        ),
                    ),
                    ("entity field", Str("revision_default")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const NODE_FIELD_REVISION: Val = Map(&[
    ("group", Str("Content revision")),
    ("base_title", Str("Content revisions")),
    ("join", List(&[Str("node_field_data")])),
    ("table entity type", Str("node")),
    (
        "fields",
        Map(&[
            (
                "nid",
                Map(&[
                    ("title", Str("ID")),
                    ("entity field", Str("nid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("node_nid")),
                    ("relationship title", Str("Content")),
                    (
                        "relationship help",
                        Str("Get the actual Content from a Content revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("node_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "vid",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("entity field", Str("vid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("node_vid")),
                    ("relationship title", Str("Content revision")),
                    (
                        "relationship help",
                        Str("Get the actual Content from a Content revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("node_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "view_node",
                Map(&[
                    ("field title", Str("Link to Content")),
                    ("field help", Str("Provide a view link to the Content.")),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_node",
                Map(&[
                    ("field title", Str("Link to edit Content")),
                    ("field help", Str("Provide an edit link to the Content.")),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_node",
                Map(&[
                    ("field title", Str("Link to delete Content")),
                    ("field help", Str("Provide a delete link to the Content.")),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("help", Str("The language of the content or translation.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter label", Str("Published")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid",
                Map(&[
                    ("title", Str("Authored by")),
                    ("help", Str("The username of the content author.")),
                    ("entity field", Str("uid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "title",
                Map(&[
                    ("title", Str("Title")),
                    ("entity field", Str("title")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("title", Str("Authored on")),
                    (
                        "help",
                        Str("The date and time that the content was created."),
                    ),
                    ("entity field", Str("created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    ("help", Str("The time that the node was last edited.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "promote",
                Map(&[
                    ("title", Str("Promoted")),
                    (
                        "help",
                        Str("A boolean indicating whether the node is promoted."),
                    ),
                    ("entity field", Str("promote")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "sticky",
                Map(&[
                    ("title", Str("Sticky at top of lists")),
                    (
                        "help",
                        Str(
                            "A boolean indicating whether the node should sort to the top of content lists.",
                        ),
                    ),
                    ("entity field", Str("sticky")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "link_to_revision",
                Map(&[
                    ("field title", Str("Link to revision")),
                    ("field help", Str("Provide a simple link to the revision.")),
                    ("field id", Str("node_revision_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "revert_revision",
                Map(&[
                    ("field title", Str("Link to revert revision")),
                    (
                        "field help",
                        Str("Provide a simple link to revert to the revision."),
                    ),
                    ("field id", Str("node_revision_link_revert")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_revision",
                Map(&[
                    ("field title", Str("Link to delete revision")),
                    (
                        "field help",
                        Str("Provide a simple link to delete the content revision."),
                    ),
                    ("field id", Str("node_revision_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
        ]),
    ),
]);

const NODE_ACCESS: Val = Map(&[
    ("group", Str("Content access")),
    ("join", List(&[Str("node_field_data")])),
    (
        "fields",
        Map(&[(
            "nid",
            Map(&[
                ("title", Str("Access")),
                ("help", Str("Filter by access.")),
                (
                    "filter help",
                    Str(
                        "Filter for content by view access. <strong>Not necessary if you are using node as your base table.</strong>",
                    ),
                ),
                ("filter id", Str("node_access")),
                ("types", List(&[Str("filter")])),
            ]),
        )]),
    ),
]);

const TAXONOMY_TERM_FIELD_DATA: Val = Map(&[
    ("group", Str("Taxonomy term")),
    ("base_title", Str("Taxonomy term")),
    ("join", List(&[Str("taxonomy_index")])),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[
            (
                "tid",
                Map(&[
                    ("title", Str("Term ID")),
                    ("help", Str("The tid of a taxonomy term.")),
                    ("entity field", Str("tid")),
                    ("field id", Str("field")),
                    ("filter title", Str("Term")),
                    (
                        "filter help",
                        Str("Taxonomy term chosen from autocomplete or select widget."),
                    ),
                    ("filter id", Str("taxonomy_index_tid")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("taxonomy")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_id",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("entity field", Str("revision_id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "vid",
                Map(&[
                    ("title", Str("Vocabulary")),
                    (
                        "help",
                        Str("Filter the results of \"Taxonomy: Term\" to a particular vocabulary."),
                    ),
                    ("entity field", Str("vid")),
                    ("field help", Str("The vocabulary name.")),
                    ("field id", Str("field")),
                    ("filter id", Str("bundle")),
                    ("sort title", Str("Vocabulary ID")),
                    ("sort help", Str("The raw vocabulary ID.")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("vocabulary_vid")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("help", Str("The term language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "name",
                Map(&[
                    ("title", Str("Name")),
                    ("entity field", Str("name")),
                    ("field id", Str("term_name")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "description__value",
                Map(&[
                    ("title", Str("Description")),
                    ("entity field", Str("description")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "description__format",
                Map(&[
                    ("title", Str("Description (format)")),
                    ("entity field", Str("description")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "weight",
                Map(&[
                    ("title", Str("Weight")),
                    (
                        "help",
                        Str("The weight of this term in relation to other terms."),
                    ),
                    ("entity field", Str("weight")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Updated date")),
                    ("help", Str("The date the term was last updated.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "tid_raw",
                Map(&[
                    ("title", Str("Term ID")),
                    ("help", Str("The tid of a taxonomy term.")),
                    ("filter id", Str("numeric")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "tid_representative",
                Map(&[
                    ("relationship title", Str("Representative node")),
                    (
                        "relationship help",
                        Str(
                            "Obtains a single representative node for each term, according to a chosen sort criterion.",
                        ),
                    ),
                    ("relationship label", Str("Representative node")),
                    ("relationship id", Str("groupwise_max")),
                    ("relationship base", Str("node_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "changed_fulldate",
                Map(&[
                    ("title", Str("Updated date")),
                    ("help", Str("Date in the form of CCYYMMDD.")),
                    ("argument id", Str("date_fulldate")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year_month",
                Map(&[
                    ("title", Str("Updated year + month")),
                    ("help", Str("Date in the form of YYYYMM.")),
                    ("argument id", Str("date_year_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year",
                Map(&[
                    ("title", Str("Updated year")),
                    ("help", Str("Date in the form of YYYY.")),
                    ("argument id", Str("date_year")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_month",
                Map(&[
                    ("title", Str("Updated month")),
                    ("help", Str("Date in the form of MM (01 - 12).")),
                    ("argument id", Str("date_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_day",
                Map(&[
                    ("title", Str("Updated day")),
                    ("help", Str("Date in the form of DD (01 - 31).")),
                    ("argument id", Str("date_day")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_week",
                Map(&[
                    ("title", Str("Updated week")),
                    ("help", Str("Date in the form of WW (01 - 53).")),
                    ("argument id", Str("date_week")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
        ]),
    ),
]);

const TAXONOMY_TERM_REVISION: Val = Map(&[
    ("group", Str("Taxonomy term revision")),
    (
        "join",
        List(&[
            Str("taxonomy_term_field_revision"),
            Str("taxonomy_term_field_data"),
        ]),
    ),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[
            (
                "operations",
                Map(&[
                    ("field title", Str("Operations links")),
                    (
                        "field help",
                        Str("Provides links to perform entity operations."),
                    ),
                    ("field id", Str("entity_operations")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "latest_revision",
                Map(&[
                    ("title", Str("Is Latest Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "latest_translation_affected_revision",
                Map(&[
                    ("title", Str("Is Latest Translation Affected Revision")),
                    (
                        "help",
                        Str(
                            "Restrict the view to only revisions that are the latest translation affected revision of their entity.",
                        ),
                    ),
                    ("filter id", Str("latest_translation_affected_revision")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Original language")),
                    ("help", Str("The term language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_user",
                Map(&[
                    ("title", Str("Revision user")),
                    (
                        "help",
                        Str("The user ID of the author of the current revision."),
                    ),
                    ("entity field", Str("revision_user")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("User")),
                    ("relationship label", Str("User")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("users_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_created",
                Map(&[
                    ("title", Str("Revision create time")),
                    (
                        "help",
                        Str("The time that the current revision was created."),
                    ),
                    ("entity field", Str("revision_created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_log_message",
                Map(&[
                    ("title", Str("Revision log message")),
                    ("help", Str("Briefly describe the changes you have made.")),
                    ("entity field", Str("revision_log_message")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_default",
                Map(&[
                    ("title", Str("Default revision")),
                    (
                        "help",
                        Str(
                            "A flag indicating whether this was a default revision when it was saved.",
                        ),
                    ),
                    ("entity field", Str("revision_default")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const TAXONOMY_TERM_FIELD_REVISION: Val = Map(&[
    ("group", Str("Taxonomy term revision")),
    ("base_title", Str("Taxonomy term revisions")),
    ("join", List(&[Str("taxonomy_term_field_data")])),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[
            (
                "tid",
                Map(&[
                    ("title", Str("Term ID")),
                    ("help", Str("The term ID.")),
                    ("entity field", Str("tid")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    ("relationship title", Str("Taxonomy term")),
                    (
                        "relationship help",
                        Str("Get the actual Taxonomy term from a Taxonomy term revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("taxonomy_term_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_id",
                Map(&[
                    ("title", Str("Revision ID")),
                    ("entity field", Str("revision_id")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    ("relationship title", Str("Taxonomy term revision")),
                    (
                        "relationship help",
                        Str("Get the actual Taxonomy term from a Taxonomy term revision"),
                    ),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("taxonomy_term_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "view_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to Taxonomy term")),
                    (
                        "field help",
                        Str("Provide a view link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "edit_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to edit Taxonomy term")),
                    (
                        "field help",
                        Str("Provide an edit link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link_edit")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "delete_taxonomy_term",
                Map(&[
                    ("field title", Str("Link to delete Taxonomy term")),
                    (
                        "field help",
                        Str("Provide a delete link to the Taxonomy term."),
                    ),
                    ("field id", Str("entity_link_delete")),
                    ("types", List(&[Str("field")])),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    ("help", Str("The term language code.")),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Published")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "name",
                Map(&[
                    ("title", Str("Name")),
                    ("entity field", Str("name")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "description__value",
                Map(&[
                    ("title", Str("Description")),
                    ("entity field", Str("description")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "description__format",
                Map(&[
                    ("title", Str("Description (format)")),
                    ("entity field", Str("description")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Changed")),
                    ("help", Str("The time that the term was last edited.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "revision_translation_affected",
                Map(&[
                    ("title", Str("Revision translation affected")),
                    (
                        "help",
                        Str(
                            "Indicates if the last edit of a translation belongs to current revision.",
                        ),
                    ),
                    ("entity field", Str("revision_translation_affected")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);

const TAXONOMY_TERM_PARENT: Val = Map(&[
    ("group", Str("Taxonomy term")),
    (
        "join",
        List(&[
            Str("taxonomy_term_field_data"),
            Str("taxonomy_term__parent"),
        ]),
    ),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[(
            "parent_target_id",
            Map(&[
                ("title", Str("Term Parents")),
                (
                    "help",
                    Str(
                        "The parent term of the term. This can produce duplicate entries if you are using a vocabulary that allows multiple parents.",
                    ),
                ),
                ("entity field", Str("parent")),
                ("field id", Str("field")),
                ("filter id", Str("numeric")),
                ("sort id", Str("standard")),
                ("argument id", Str("taxonomy")),
                ("relationship title", Str("Taxonomy term")),
                ("relationship label", Str("Parent")),
                ("relationship id", Str("standard")),
                ("relationship base", Str("taxonomy_term_field_data")),
                (
                    "types",
                    List(&[
                        Str("field"),
                        Str("filter"),
                        Str("sort"),
                        Str("argument"),
                        Str("relationship"),
                    ]),
                ),
            ]),
        )]),
    ),
]);

const TAXONOMY_TERM_REVISION_PARENT: Val = Map(&[
    ("group", Str("Taxonomy term revision")),
    ("join", List(&[Str("taxonomy_term_field_revision")])),
    ("table entity type", Str("taxonomy_term")),
    (
        "fields",
        Map(&[
            (
                "parent_target_id",
                Map(&[
                    ("title", Str("Term Parents")),
                    ("help", Str("The parents of this term.")),
                    ("entity field", Str("parent")),
                    ("field id", Str("field")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    ("relationship title", Str("Taxonomy term")),
                    ("relationship label", Str("Taxonomy term")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("taxonomy_term_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "revision_user",
                Map(&[
                    ("filter id", Str("user_name")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
        ]),
    ),
]);

const TAXONOMY_INDEX: Val = Map(&[
    ("group", Str("Taxonomy term")),
    (
        "join",
        List(&[
            Str("taxonomy_term_field_data"),
            Str("node_field_data"),
            Str("taxonomy_term__parent"),
        ]),
    ),
    (
        "fields",
        Map(&[
            (
                "nid",
                Map(&[
                    ("title", Str("Content with term")),
                    ("help", Str("Relate all content tagged with a term.")),
                    ("relationship label", Str("node")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("node_field_data")),
                    ("relationship skip base", Str("node_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
            (
                "tid",
                Map(&[
                    ("title", Str("Has taxonomy term ID")),
                    ("group", Str("Content")),
                    (
                        "help",
                        Str("Display content if it has the selected taxonomy terms."),
                    ),
                    ("filter title", Str("Has taxonomy term")),
                    ("filter id", Str("taxonomy_index_tid")),
                    ("filter skip base", Str("taxonomy_term_field_data")),
                    ("argument id", Str("taxonomy_index_tid")),
                    ("argument skip base", Str("taxonomy_term_field_data")),
                    ("types", List(&[Str("filter"), Str("argument")])),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("Publish status")),
                    (
                        "help",
                        Str("Whether or not the content related to a term is published."),
                    ),
                    ("filter label", Str("Published status")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "sticky",
                Map(&[
                    ("title", Str("Sticky status")),
                    (
                        "help",
                        Str("Whether or not the content related to a term is sticky."),
                    ),
                    ("filter label", Str("Sticky status")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    (
                        "sort help",
                        Str(
                            "Whether or not the content related to a term is sticky. To list sticky content first, set this to descending.",
                        ),
                    ),
                    ("sort id", Str("standard")),
                    ("types", List(&[Str("filter"), Str("sort")])),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("title", Str("Post date")),
                    (
                        "help",
                        Str("The date the content related to a term was posted."),
                    ),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("types", List(&[Str("filter"), Str("sort")])),
                ]),
            ),
        ]),
    ),
]);

const USERS_FIELD_DATA: Val = Map(&[
    ("group", Str("User")),
    ("base_title", Str("User")),
    ("table entity type", Str("user")),
    (
        "fields",
        Map(&[
            (
                "uid",
                Map(&[
                    ("title", Str("User ID")),
                    ("help", Str("The user ID.")),
                    ("entity field", Str("uid")),
                    ("field id", Str("field")),
                    ("filter title", Str("Name (autocomplete)")),
                    (
                        "filter help",
                        Str(
                            "The user or author name. Uses an autocomplete widget to find a user name, the actual filter uses the resulting user ID.",
                        ),
                    ),
                    ("filter id", Str("user_name")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("user_uid")),
                    ("relationship title", Str("Content authored")),
                    (
                        "relationship help",
                        Str(
                            "Relate content to the user who created it. This relationship will create one record for each content item created by the user.",
                        ),
                    ),
                    ("relationship label", Str("nodes")),
                    ("relationship id", Str("standard")),
                    ("relationship base", Str("node_field_data")),
                    (
                        "types",
                        List(&[
                            Str("field"),
                            Str("filter"),
                            Str("sort"),
                            Str("argument"),
                            Str("relationship"),
                        ]),
                    ),
                ]),
            ),
            (
                "langcode",
                Map(&[
                    ("title", Str("Translation language")),
                    (
                        "help",
                        Str("Language of the translation of user information"),
                    ),
                    ("entity field", Str("langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "preferred_langcode",
                Map(&[
                    ("title", Str("Preferred language")),
                    ("help", Str("Preferred language of the user")),
                    ("entity field", Str("preferred_langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "preferred_admin_langcode",
                Map(&[
                    ("title", Str("Preferred admin language")),
                    ("help", Str("Preferred administrative language of the user")),
                    ("entity field", Str("preferred_admin_langcode")),
                    ("field id", Str("field_language")),
                    ("filter id", Str("language")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("language")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "name",
                Map(&[
                    ("title", Str("Name")),
                    ("help", Str("The user or author name.")),
                    ("entity field", Str("name")),
                    ("field id", Str("field")),
                    ("filter title", Str("Name (raw)")),
                    (
                        "filter help",
                        Str(
                            "The user or author name. This filter does not check if the user exists and allows partial matching. Does not use autocomplete.",
                        ),
                    ),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "mail",
                Map(&[
                    ("title", Str("Email")),
                    (
                        "help",
                        Str(
                            "Email address for a given user. This field is normally not shown to users, so be cautious when using it.",
                        ),
                    ),
                    ("entity field", Str("mail")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "timezone",
                Map(&[
                    ("title", Str("Timezone")),
                    ("help", Str("The timezone of this user.")),
                    ("entity field", Str("timezone")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "status",
                Map(&[
                    ("title", Str("User status")),
                    ("help", Str("Whether the user is active or blocked.")),
                    ("entity field", Str("status")),
                    ("field id", Str("field")),
                    ("filter label", Str("Active")),
                    ("filter type", Str("yes-no")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("title", Str("Created")),
                    ("help", Str("The time that the user was created.")),
                    ("entity field", Str("created")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("title", Str("Updated date")),
                    ("help", Str("The time that the user was last edited.")),
                    ("entity field", Str("changed")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "access",
                Map(&[
                    ("title", Str("Last access")),
                    (
                        "help",
                        Str("The time that the user last accessed the site."),
                    ),
                    ("entity field", Str("access")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "login",
                Map(&[
                    ("title", Str("Last login")),
                    ("help", Str("The time that the user last logged in.")),
                    ("entity field", Str("login")),
                    ("field id", Str("field")),
                    ("filter id", Str("date")),
                    ("sort id", Str("date")),
                    ("argument id", Str("date")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "init",
                Map(&[
                    ("title", Str("Initial email")),
                    (
                        "help",
                        Str("The email address used for initial account creation."),
                    ),
                    ("entity field", Str("init")),
                    ("field id", Str("field")),
                    ("filter id", Str("string")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("string")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "default_langcode",
                Map(&[
                    ("title", Str("Default translation")),
                    (
                        "help",
                        Str("A flag indicating whether this is the default translation."),
                    ),
                    ("entity field", Str("default_langcode")),
                    ("field id", Str("field")),
                    ("filter id", Str("boolean")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "uid_raw",
                Map(&[
                    ("help", Str("The raw numeric user ID.")),
                    ("filter title", Str("The user ID")),
                    ("filter id", Str("numeric")),
                    ("types", List(&[Str("filter")])),
                ]),
            ),
            (
                "created_fulldate",
                Map(&[
                    ("title", Str("Created date")),
                    ("help", Str("Date in the form of CCYYMMDD.")),
                    ("argument id", Str("date_fulldate")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_year_month",
                Map(&[
                    ("title", Str("Created year + month")),
                    ("help", Str("Date in the form of YYYYMM.")),
                    ("argument id", Str("date_year_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_year",
                Map(&[
                    ("title", Str("Created year")),
                    ("help", Str("Date in the form of YYYY.")),
                    ("argument id", Str("date_year")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_month",
                Map(&[
                    ("title", Str("Created month")),
                    ("help", Str("Date in the form of MM (01 - 12).")),
                    ("argument id", Str("date_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_day",
                Map(&[
                    ("title", Str("Created day")),
                    ("help", Str("Date in the form of DD (01 - 31).")),
                    ("argument id", Str("date_day")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "created_week",
                Map(&[
                    ("title", Str("Created week")),
                    ("help", Str("Date in the form of WW (01 - 53).")),
                    ("argument id", Str("date_week")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_fulldate",
                Map(&[
                    ("title", Str("Updated date")),
                    ("help", Str("Date in the form of CCYYMMDD.")),
                    ("argument id", Str("date_fulldate")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year_month",
                Map(&[
                    ("title", Str("Updated year + month")),
                    ("help", Str("Date in the form of YYYYMM.")),
                    ("argument id", Str("date_year_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_year",
                Map(&[
                    ("title", Str("Updated year")),
                    ("help", Str("Date in the form of YYYY.")),
                    ("argument id", Str("date_year")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_month",
                Map(&[
                    ("title", Str("Updated month")),
                    ("help", Str("Date in the form of MM (01 - 12).")),
                    ("argument id", Str("date_month")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_day",
                Map(&[
                    ("title", Str("Updated day")),
                    ("help", Str("Date in the form of DD (01 - 31).")),
                    ("argument id", Str("date_day")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "changed_week",
                Map(&[
                    ("title", Str("Updated week")),
                    ("help", Str("Date in the form of WW (01 - 53).")),
                    ("argument id", Str("date_week")),
                    ("types", List(&[Str("argument")])),
                ]),
            ),
            (
                "uid_representative",
                Map(&[
                    ("relationship title", Str("Representative node")),
                    (
                        "relationship help",
                        Str(
                            "Obtains a single representative node for each user, according to a chosen sort criterion.",
                        ),
                    ),
                    ("relationship label", Str("Representative node")),
                    ("relationship id", Str("groupwise_max")),
                    ("relationship base", Str("node_field_data")),
                    ("types", List(&[Str("relationship")])),
                ]),
            ),
        ]),
    ),
]);

const USER_ROLES: Val = Map(&[
    ("group", Str("User")),
    ("join", List(&[Str("users_field_data")])),
    ("table entity type", Str("user")),
    (
        "fields",
        Map(&[
            (
                "roles_target_id",
                Map(&[
                    ("title", Str("Roles")),
                    ("help", Str("The roles the user has.")),
                    ("entity field", Str("roles")),
                    ("field id", Str("user_roles")),
                    ("field no group by", Bool(true)),
                    ("filter id", Str("user_roles")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("user__roles_rid")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "permission",
                Map(&[
                    ("title", Str("Permission")),
                    ("help", Str("The user permissions.")),
                    ("field id", Str("user_permissions")),
                    ("field no group by", Bool(true)),
                    ("filter id", Str("user_permissions")),
                    ("types", List(&[Str("field"), Str("filter")])),
                ]),
            ),
        ]),
    ),
]);

const VIEWS_ENTITY_BLOCK_CONTENT: Val = Map(&[
    ("group", Str("Content block")),
    (
        "join",
        List(&[
            Str("block_content"),
            Str("block_content_field_data"),
            Str("block_content_revision"),
            Str("block_content_field_revision"),
        ]),
    ),
    ("table entity type", Str("block_content")),
    ("fields", List(&[])),
]);

const VIEWS_ENTITY_FILE: Val = Map(&[
    ("group", Str("File")),
    ("join", List(&[Str("file_managed")])),
    ("table entity type", Str("file")),
    ("fields", List(&[])),
]);

const VIEWS_ENTITY_NODE: Val = Map(&[
    ("group", Str("Content")),
    (
        "join",
        List(&[
            Str("node"),
            Str("node_field_data"),
            Str("node_revision"),
            Str("node_field_revision"),
        ]),
    ),
    ("table entity type", Str("node")),
    ("fields", List(&[])),
]);

const VIEWS_ENTITY_TAXONOMY_TERM: Val = Map(&[
    ("group", Str("Taxonomy term")),
    (
        "join",
        List(&[
            Str("taxonomy_term_data"),
            Str("taxonomy_term_field_data"),
            Str("taxonomy_term_revision"),
            Str("taxonomy_term_field_revision"),
            Str("taxonomy_term__parent"),
            Str("taxonomy_term_revision__parent"),
        ]),
    ),
    ("table entity type", Str("taxonomy_term")),
    ("fields", List(&[])),
]);

const VIEWS_ENTITY_USER: Val = Map(&[
    ("group", Str("User")),
    (
        "join",
        List(&[Str("users"), Str("users_field_data"), Str("user__roles")]),
    ),
    ("table entity type", Str("user")),
    ("fields", List(&[])),
]);

// the table of the Tags field (tests/fixtures/views_data_labels.php).

const NODE_FIELD_TAGS: Val = Map(&[
    ("join", List(&[Str("node_field_data")])),
    (
        "fields",
        Map(&[
            (
                "field_tags",
                Map(&[
                    ("title", Str("Tags")),
                    ("title short", Str("Tags")),
                    ("group", Str("Content")),
                    ("help", Str("Appears in: article.")),
                    ("field id", Str("field")),
                    (
                        "relationship title",
                        Str("Taxonomy term referenced from field_tags"),
                    ),
                    ("relationship help", Str("Appears in: article.")),
                    ("relationship label", Str("field_tags: Taxonomy term")),
                    ("relationship id", Str("standard")),
                    ("relationship group", Str("Content")),
                    ("relationship base", Str("taxonomy_term_field_data")),
                    ("types", List(&[Str("field"), Str("relationship")])),
                ]),
            ),
            (
                "field_tags_target_id",
                Map(&[
                    ("title", Str("Tags (field_tags)")),
                    ("title short", Str("Tags")),
                    ("group", Str("Content")),
                    ("help", Str("Appears in: article.")),
                    ("filter id", Str("taxonomy_index_tid")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("entity_target_id")),
                    (
                        "types",
                        List(&[Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
            (
                "delta",
                Map(&[
                    ("title", Str("Tags (field_tags:delta)")),
                    ("title short", Str("Tags:delta")),
                    ("group", Str("Content")),
                    ("help", Str("Delta - Appears in: article.")),
                    ("field id", Str("numeric")),
                    ("filter id", Str("numeric")),
                    ("sort id", Str("standard")),
                    ("argument id", Str("numeric")),
                    (
                        "types",
                        List(&[Str("field"), Str("filter"), Str("sort"), Str("argument")]),
                    ),
                ]),
            ),
        ]),
    ),
]);
