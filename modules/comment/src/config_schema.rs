//! Config schema of `comment` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "comment",
    kind: Module,
    file: "comment.schema",
    types: {
        "comment.settings": {
            type: "config_object",
            label: "Comment settings",
            constraints: { FullyValidatable: null },
            mapping: {
                log_ip_addresses: {
                    type: "boolean",
                    label: "Whether to log IP addresses with comments or not.",
                },
            },
        },
        "field.formatter.settings.comment_default": {
            type: "mapping",
            label: "Comment display format settings",
            mapping: {
                view_mode: {
                    type: "string",
                    label: "The comment entity view mode to be used in this formatter",
                },
                pager_id: { type: "integer", label: "Pager ID" },
            },
        },
        "field.widget.settings.comment_default": { type: "mapping", label: "Comment display format settings" },
        "comment.type.*": {
            type: "config_entity",
            label: "Comment type settings",
            mapping: {
                id: { type: "machine_name", label: "ID" },
                label: { type: "required_label", label: "Label" },
                target_entity_type_id: { type: "string", label: "Target Entity Type ID" },
                description: { type: "text", label: "Description" },
            },
        },
        "field.storage_settings.comment": {
            type: "mapping",
            label: "Comment settings",
            mapping: {
                comment_type: { label: "Comment type", type: "string" },
            },
        },
        "field.value.comment": {
            type: "mapping",
            label: "Default value",
            mapping: {
                status: { type: "integer", label: "Comment status" },
                cid: { type: "integer", label: "Last comment ID" },
                last_comment_timestamp: { type: "integer", label: "Last comment timestamp" },
                last_comment_name: { type: "integer", label: "Last comment name" },
                last_comment_uid: { type: "integer", label: "Last comment user ID" },
                comment_count: { type: "integer", label: "Number of comments" },
            },
        },
        "field.field_settings.comment": {
            type: "mapping",
            label: "Comment settings",
            mapping: {
                default_mode: { type: "integer", label: "Threading" },
                per_page: { type: "integer", label: "Comments per page" },
                anonymous: { type: "integer", label: "Mode" },
                form_location: { type: "boolean", label: "Allow comment title" },
                preview: { type: "integer", label: "Preview comment" },
            },
        },
        "field.formatter.settings.comment_permalink": { type: "field.formatter.settings.string" },
    },
}

rupal_config::config_schema! {
    provider: "comment",
    kind: Module,
    file: "comment.views.schema",
    types: {
        "views.argument.argument_comment_user_uid": { type: "views_argument", label: "Commented user ID" },
        "views.field.comment_depth": { type: "views_field", label: "Comment depth" },
        "views.field.comment_entity_link": {
            type: "views_field",
            label: "Comment link",
            mapping: {
                teaser: { type: "boolean", label: "Show teaser-style link" },
            },
        },
        "views.field.comment_bulk_form": { type: "views_field_bulk_form", label: "Comment bulk form" },
        "views.field.commented_entity": { type: "views.field.field", label: "Commented entity" },
        "views.field.comment_last_timestamp": { type: "views.field.date", label: "Last comment date" },
        "views.field.comment_link_approve": {
            type: "views.field.comment_link",
            label: "Comment approve link",
            mapping: {
                text: { type: "label", label: "Text to display" },
            },
        },
        "views.field.comment_link_reply": { type: "views.field.comment_link", label: "Comment reply link" },
        "views.field.node_new_comments": {
            type: "views.field.numeric",
            label: "Number of new comments",
            mapping: {
                link_to_comment: { type: "boolean", label: "Link this field to new comments" },
            },
        },
        "views.field.comment_ces_last_comment_name": { type: "views_field", label: "Name of last comment poster" },
        "views.field.comment_ces_last_updated": { type: "views.field.date", label: "Newer of last comment / node updated" },
        "views.filter.node_comment": { type: "views.filter.in_operator", label: "Comment node status" },
        "views.filter.comment_ces_last_updated": {
            type: "views.filter.date",
            label: "Newer of last comment / node updated",
        },
        "views.filter.comment_user_uid": { type: "views_filter", label: "Node user posted comment" },
        "views.row.comment_rss": {
            type: "views_row",
            label: "Comment",
            mapping: {
                view_mode: { type: "string", label: "Display type" },
            },
        },
        "views.sort.comment_ces_last_comment_name": { type: "views_sort", label: "Last comment name" },
        "views.sort.comment_ces_last_updated": {
            type: "views.sort.date",
            label: "Newer of last comment / entity updated",
        },
        "views.sort.comment_thread": { type: "views_sort", label: "Thread" },
    },
}
