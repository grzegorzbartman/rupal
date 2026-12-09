//! Handler option defaults and handler metadata of the Views UI (per handler
//! type and plugin). Rupal's declaration: drafted once
//! from PHP Drupal 12.0.0-rc1 (standard profile + the article type;
//! `tests/fixtures/handler_info.php`) and maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Null, Str};

pub(crate) static HANDLER_INFO: Val = Map(&[
    (
        "defaults",
        Map(&[
            (
                "field",
                Map(&[
                    ("field", DEFAULTS_FIELD_FIELD),
                    ("field_language", DEFAULTS_FIELD_FIELD_LANGUAGE),
                    ("taxonomy_index_tid", DEFAULTS_FIELD_TAXONOMY_INDEX_TID),
                    ("custom", DEFAULTS_FIELD_CUSTOM),
                    ("counter", DEFAULTS_FIELD_COUNTER),
                    ("dropbutton", DEFAULTS_FIELD_DROPBUTTON),
                    ("contextual_links", DEFAULTS_FIELD_CONTEXTUAL_LINKS),
                    // tests/fixtures/field_forms.php.
                    ("standard", DEFAULTS_FIELD_STANDARD),
                    ("entity_link", DEFAULTS_FIELD_ENTITY_LINK),
                    ("entity_link_edit", DEFAULTS_FIELD_ENTITY_LINK_EDIT),
                    ("entity_link_delete", DEFAULTS_FIELD_ENTITY_LINK_DELETE),
                    ("entity_operations", DEFAULTS_FIELD_ENTITY_OPERATIONS),
                    ("boolean", DEFAULTS_FIELD_BOOLEAN),
                    ("markup", DEFAULTS_FIELD_MARKUP),
                    ("url", DEFAULTS_FIELD_URL),
                    ("date", DEFAULTS_FIELD_DATE),
                    ("numeric", DEFAULTS_FIELD_NUMERIC),
                ]),
            ),
            (
                "filter",
                Map(&[
                    ("numeric", DEFAULTS_FILTER_NUMERIC),
                    ("bundle", DEFAULTS_FILTER_BUNDLE),
                    ("language", DEFAULTS_FILTER_LANGUAGE),
                    ("boolean", DEFAULTS_FILTER_BOOLEAN),
                    ("user_name", DEFAULTS_FILTER_USER_NAME),
                    ("string", DEFAULTS_FILTER_STRING),
                    ("date", DEFAULTS_FILTER_DATE),
                    ("node_status", DEFAULTS_FILTER_NODE_STATUS),
                    ("node_uid_revision", DEFAULTS_FILTER_NODE_UID_REVISION),
                    (
                        "taxonomy_index_tid_depth",
                        DEFAULTS_FILTER_TAXONOMY_INDEX_TID_DEPTH,
                    ),
                    ("combine", DEFAULTS_FILTER_COMBINE),
                    // tests/fixtures/handler_info13.php.
                    ("groupby_numeric", DEFAULTS_FILTER_GROUPBY_NUMERIC),
                    ("taxonomy_index_tid", DEFAULTS_FILTER_TAXONOMY_INDEX_TID),
                ]),
            ),
            (
                "argument",
                Map(&[
                    ("node_nid", DEFAULTS_ARGUMENT_NODE_NID),
                    ("numeric", DEFAULTS_ARGUMENT_NUMERIC),
                    ("node_type", DEFAULTS_ARGUMENT_NODE_TYPE),
                    ("language", DEFAULTS_ARGUMENT_LANGUAGE),
                    ("entity_target_id", DEFAULTS_ARGUMENT_ENTITY_TARGET_ID),
                    ("string", DEFAULTS_ARGUMENT_STRING),
                    ("date", DEFAULTS_ARGUMENT_DATE),
                    ("date_fulldate", DEFAULTS_ARGUMENT_DATE_FULLDATE),
                    ("date_year_month", DEFAULTS_ARGUMENT_DATE_YEAR_MONTH),
                    ("date_year", DEFAULTS_ARGUMENT_DATE_YEAR),
                    ("date_month", DEFAULTS_ARGUMENT_DATE_MONTH),
                    ("date_day", DEFAULTS_ARGUMENT_DATE_DAY),
                    ("date_week", DEFAULTS_ARGUMENT_DATE_WEEK),
                    ("node_uid_revision", DEFAULTS_ARGUMENT_NODE_UID_REVISION),
                    (
                        "taxonomy_index_tid_depth",
                        DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH,
                    ),
                    (
                        "taxonomy_index_tid_depth_modifier",
                        DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH_MODIFIER,
                    ),
                    ("user_uid", DEFAULTS_ARGUMENT_USER_UID),
                    ("null", DEFAULTS_ARGUMENT_NULL),
                    // tests/fixtures/field_forms.php.
                    ("taxonomy_index_tid", DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID),
                    ("many_to_one", DEFAULTS_ARGUMENT_MANY_TO_ONE),
                    ("groupby_numeric", DEFAULTS_ARGUMENT_GROUPBY_NUMERIC),
                ]),
            ),
            (
                "sort",
                Map(&[
                    ("standard", DEFAULTS_SORT_STANDARD),
                    ("date", DEFAULTS_SORT_DATE),
                    ("random", DEFAULTS_SORT_RANDOM),
                    ("groupby_numeric", DEFAULTS_SORT_GROUPBY_NUMERIC),
                ]),
            ),
            (
                "relationship",
                Map(&[
                    ("standard", DEFAULTS_RELATIONSHIP_STANDARD),
                    ("node_term_data", DEFAULTS_RELATIONSHIP_NODE_TERM_DATA),
                    ("groupwise_max", DEFAULTS_RELATIONSHIP_GROUPWISE_MAX),
                    ("entity_reverse", DEFAULTS_RELATIONSHIP_ENTITY_REVERSE),
                ]),
            ),
            (
                "area",
                Map(&[
                    ("text", DEFAULTS_AREA_TEXT),
                    ("text_custom", DEFAULTS_AREA_TEXT_CUSTOM),
                    ("title", DEFAULTS_AREA_TITLE),
                    ("view", DEFAULTS_AREA_VIEW),
                    ("result", DEFAULTS_AREA_RESULT),
                    ("messages", DEFAULTS_AREA_MESSAGES),
                    ("http_status_code", DEFAULTS_AREA_HTTP_STATUS_CODE),
                    ("display_link", DEFAULTS_AREA_DISPLAY_LINK),
                    ("entity", DEFAULTS_AREA_ENTITY),
                ]),
            ),
        ]),
    ),
    (
        "definitions",
        Map(&[
            (
                "field",
                Map(&[
                    ("field", DEFINITIONS_FIELD_FIELD),
                    ("field_language", DEFINITIONS_FIELD_FIELD_LANGUAGE),
                    ("taxonomy_index_tid", DEFINITIONS_FIELD_TAXONOMY_INDEX_TID),
                    ("custom", DEFINITIONS_FIELD_CUSTOM),
                    ("counter", DEFINITIONS_FIELD_COUNTER),
                    ("dropbutton", DEFINITIONS_FIELD_DROPBUTTON),
                    ("contextual_links", DEFINITIONS_FIELD_CONTEXTUAL_LINKS),
                    // tests/fixtures/field_forms.php.
                    ("standard", DEFINITIONS_FIELD_STANDARD),
                    ("entity_link", DEFINITIONS_FIELD_ENTITY_LINK),
                    ("entity_link_edit", DEFINITIONS_FIELD_ENTITY_LINK_EDIT),
                    ("entity_link_delete", DEFINITIONS_FIELD_ENTITY_LINK_DELETE),
                    ("entity_operations", DEFINITIONS_FIELD_ENTITY_OPERATIONS),
                    ("boolean", DEFINITIONS_FIELD_BOOLEAN),
                    ("markup", DEFINITIONS_FIELD_MARKUP),
                    ("url", DEFINITIONS_FIELD_URL),
                    ("date", DEFINITIONS_FIELD_DATE),
                    ("numeric", DEFINITIONS_FIELD_NUMERIC),
                ]),
            ),
            (
                "filter",
                Map(&[
                    ("numeric", DEFINITIONS_FILTER_NUMERIC),
                    ("bundle", DEFINITIONS_FILTER_BUNDLE),
                    ("language", DEFINITIONS_FILTER_LANGUAGE),
                    ("boolean", DEFINITIONS_FILTER_BOOLEAN),
                    ("user_name", DEFINITIONS_FILTER_USER_NAME),
                    ("string", DEFINITIONS_FILTER_STRING),
                    ("date", DEFINITIONS_FILTER_DATE),
                    ("node_status", DEFINITIONS_FILTER_NODE_STATUS),
                    ("node_uid_revision", DEFINITIONS_FILTER_NODE_UID_REVISION),
                    (
                        "taxonomy_index_tid_depth",
                        DEFINITIONS_FILTER_TAXONOMY_INDEX_TID_DEPTH,
                    ),
                    ("combine", DEFINITIONS_FILTER_COMBINE),
                    // tests/fixtures/handler_info13.php.
                    ("groupby_numeric", DEFINITIONS_FILTER_GROUPBY_NUMERIC),
                    ("taxonomy_index_tid", DEFINITIONS_FILTER_TAXONOMY_INDEX_TID),
                ]),
            ),
            (
                "argument",
                Map(&[
                    ("node_nid", DEFINITIONS_ARGUMENT_NODE_NID),
                    ("numeric", DEFINITIONS_ARGUMENT_NUMERIC),
                    ("node_type", DEFINITIONS_ARGUMENT_NODE_TYPE),
                    ("language", DEFINITIONS_ARGUMENT_LANGUAGE),
                    ("entity_target_id", DEFINITIONS_ARGUMENT_ENTITY_TARGET_ID),
                    ("string", DEFINITIONS_ARGUMENT_STRING),
                    ("date", DEFINITIONS_ARGUMENT_DATE),
                    ("date_fulldate", DEFINITIONS_ARGUMENT_DATE_FULLDATE),
                    ("date_year_month", DEFINITIONS_ARGUMENT_DATE_YEAR_MONTH),
                    ("date_year", DEFINITIONS_ARGUMENT_DATE_YEAR),
                    ("date_month", DEFINITIONS_ARGUMENT_DATE_MONTH),
                    ("date_day", DEFINITIONS_ARGUMENT_DATE_DAY),
                    ("date_week", DEFINITIONS_ARGUMENT_DATE_WEEK),
                    ("node_uid_revision", DEFINITIONS_ARGUMENT_NODE_UID_REVISION),
                    (
                        "taxonomy_index_tid_depth",
                        DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH,
                    ),
                    (
                        "taxonomy_index_tid_depth_modifier",
                        DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH_MODIFIER,
                    ),
                    ("user_uid", DEFINITIONS_ARGUMENT_USER_UID),
                    ("null", DEFINITIONS_ARGUMENT_NULL),
                    // tests/fixtures/field_forms.php.
                    (
                        "taxonomy_index_tid",
                        DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID,
                    ),
                    ("many_to_one", DEFINITIONS_ARGUMENT_MANY_TO_ONE),
                    ("groupby_numeric", DEFINITIONS_ARGUMENT_GROUPBY_NUMERIC),
                ]),
            ),
            (
                "sort",
                Map(&[
                    ("standard", DEFINITIONS_SORT_STANDARD),
                    ("date", DEFINITIONS_SORT_DATE),
                    ("random", DEFINITIONS_SORT_RANDOM),
                    ("groupby_numeric", DEFINITIONS_SORT_GROUPBY_NUMERIC),
                ]),
            ),
            (
                "relationship",
                Map(&[
                    ("standard", DEFINITIONS_RELATIONSHIP_STANDARD),
                    ("node_term_data", DEFINITIONS_RELATIONSHIP_NODE_TERM_DATA),
                    ("groupwise_max", DEFINITIONS_RELATIONSHIP_GROUPWISE_MAX),
                    ("entity_reverse", DEFINITIONS_RELATIONSHIP_ENTITY_REVERSE),
                ]),
            ),
            (
                "area",
                Map(&[
                    ("text", DEFINITIONS_AREA_TEXT),
                    ("text_custom", DEFINITIONS_AREA_TEXT_CUSTOM),
                    ("title", DEFINITIONS_AREA_TITLE),
                    ("view", DEFINITIONS_AREA_VIEW),
                    ("result", DEFINITIONS_AREA_RESULT),
                    ("messages", DEFINITIONS_AREA_MESSAGES),
                    ("http_status_code", DEFINITIONS_AREA_HTTP_STATUS_CODE),
                    ("display_link", DEFINITIONS_AREA_DISPLAY_LINK),
                    ("entity", DEFINITIONS_AREA_ENTITY),
                ]),
            ),
        ]),
    ),
    (
        "handlers",
        Map(&[
            (
                "field",
                Map(&[
                    ("node_field_data.nid", HANDLERS_FIELD_NODE_FIELD_DATA_NID),
                    // tests/fixtures/handler_info13.php.
                    (
                        "node__field_tags.field_tags",
                        HANDLERS_FIELD_NODE_FIELD_TAGS_FIELD_TAGS,
                    ),
                    ("node_field_data.vid", HANDLERS_FIELD_NODE_FIELD_DATA_VID),
                    ("node_field_data.type", HANDLERS_FIELD_NODE_FIELD_DATA_TYPE),
                    (
                        "node_field_data.langcode",
                        HANDLERS_FIELD_NODE_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "node_field_data.status",
                        HANDLERS_FIELD_NODE_FIELD_DATA_STATUS,
                    ),
                    ("node_field_data.uid", HANDLERS_FIELD_NODE_FIELD_DATA_UID),
                    (
                        "node_field_data.title",
                        HANDLERS_FIELD_NODE_FIELD_DATA_TITLE,
                    ),
                    (
                        "node_field_data.created",
                        HANDLERS_FIELD_NODE_FIELD_DATA_CREATED,
                    ),
                    (
                        "node_field_data.changed",
                        HANDLERS_FIELD_NODE_FIELD_DATA_CHANGED,
                    ),
                    (
                        "node_field_data.promote",
                        HANDLERS_FIELD_NODE_FIELD_DATA_PROMOTE,
                    ),
                    (
                        "node_field_data.sticky",
                        HANDLERS_FIELD_NODE_FIELD_DATA_STICKY,
                    ),
                    (
                        "node_field_data.default_langcode",
                        HANDLERS_FIELD_NODE_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "node_field_data.revision_translation_affected",
                        HANDLERS_FIELD_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED,
                    ),
                    (
                        "node_field_data.term_node_tid",
                        HANDLERS_FIELD_NODE_FIELD_DATA_TERM_NODE_TID,
                    ),
                    ("users_field_data.uid", HANDLERS_FIELD_USERS_FIELD_DATA_UID),
                    (
                        "users_field_data.langcode",
                        HANDLERS_FIELD_USERS_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_langcode",
                        HANDLERS_FIELD_USERS_FIELD_DATA_PREFERRED_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_admin_langcode",
                        HANDLERS_FIELD_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE,
                    ),
                    (
                        "users_field_data.name",
                        HANDLERS_FIELD_USERS_FIELD_DATA_NAME,
                    ),
                    (
                        "users_field_data.mail",
                        HANDLERS_FIELD_USERS_FIELD_DATA_MAIL,
                    ),
                    (
                        "users_field_data.timezone",
                        HANDLERS_FIELD_USERS_FIELD_DATA_TIMEZONE,
                    ),
                    (
                        "users_field_data.status",
                        HANDLERS_FIELD_USERS_FIELD_DATA_STATUS,
                    ),
                    (
                        "users_field_data.created",
                        HANDLERS_FIELD_USERS_FIELD_DATA_CREATED,
                    ),
                    (
                        "users_field_data.changed",
                        HANDLERS_FIELD_USERS_FIELD_DATA_CHANGED,
                    ),
                    (
                        "users_field_data.access",
                        HANDLERS_FIELD_USERS_FIELD_DATA_ACCESS,
                    ),
                    (
                        "users_field_data.login",
                        HANDLERS_FIELD_USERS_FIELD_DATA_LOGIN,
                    ),
                    (
                        "users_field_data.init",
                        HANDLERS_FIELD_USERS_FIELD_DATA_INIT,
                    ),
                    (
                        "users_field_data.default_langcode",
                        HANDLERS_FIELD_USERS_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    ("views.nothing", HANDLERS_FIELD_VIEWS_NOTHING),
                    ("views.counter", HANDLERS_FIELD_VIEWS_COUNTER),
                    ("views.dropbutton", HANDLERS_FIELD_VIEWS_DROPBUTTON),
                    (
                        "views.contextual_links",
                        HANDLERS_FIELD_VIEWS_CONTEXTUAL_LINKS,
                    ),
                ]),
            ),
            (
                "filter",
                Map(&[
                    ("node_field_data.nid", HANDLERS_FILTER_NODE_FIELD_DATA_NID),
                    // tests/fixtures/handler_info13.php.
                    ("taxonomy_index.tid", HANDLERS_FILTER_TAXONOMY_INDEX_TID),
                    ("node_field_data.vid", HANDLERS_FILTER_NODE_FIELD_DATA_VID),
                    ("node_field_data.type", HANDLERS_FILTER_NODE_FIELD_DATA_TYPE),
                    (
                        "node_field_data.langcode",
                        HANDLERS_FILTER_NODE_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "node_field_data.status",
                        HANDLERS_FILTER_NODE_FIELD_DATA_STATUS,
                    ),
                    ("node_field_data.uid", HANDLERS_FILTER_NODE_FIELD_DATA_UID),
                    (
                        "node_field_data.title",
                        HANDLERS_FILTER_NODE_FIELD_DATA_TITLE,
                    ),
                    (
                        "node_field_data.created",
                        HANDLERS_FILTER_NODE_FIELD_DATA_CREATED,
                    ),
                    (
                        "node_field_data.changed",
                        HANDLERS_FILTER_NODE_FIELD_DATA_CHANGED,
                    ),
                    (
                        "node_field_data.promote",
                        HANDLERS_FILTER_NODE_FIELD_DATA_PROMOTE,
                    ),
                    (
                        "node_field_data.sticky",
                        HANDLERS_FILTER_NODE_FIELD_DATA_STICKY,
                    ),
                    (
                        "node_field_data.default_langcode",
                        HANDLERS_FILTER_NODE_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "node_field_data.revision_translation_affected",
                        HANDLERS_FILTER_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED,
                    ),
                    (
                        "node_field_data.status_extra",
                        HANDLERS_FILTER_NODE_FIELD_DATA_STATUS_EXTRA,
                    ),
                    (
                        "node_field_data.uid_revision",
                        HANDLERS_FILTER_NODE_FIELD_DATA_UID_REVISION,
                    ),
                    (
                        "node_field_data.term_node_tid_depth",
                        HANDLERS_FILTER_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH,
                    ),
                    ("users_field_data.uid", HANDLERS_FILTER_USERS_FIELD_DATA_UID),
                    (
                        "users_field_data.langcode",
                        HANDLERS_FILTER_USERS_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_langcode",
                        HANDLERS_FILTER_USERS_FIELD_DATA_PREFERRED_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_admin_langcode",
                        HANDLERS_FILTER_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE,
                    ),
                    (
                        "users_field_data.name",
                        HANDLERS_FILTER_USERS_FIELD_DATA_NAME,
                    ),
                    (
                        "users_field_data.mail",
                        HANDLERS_FILTER_USERS_FIELD_DATA_MAIL,
                    ),
                    (
                        "users_field_data.timezone",
                        HANDLERS_FILTER_USERS_FIELD_DATA_TIMEZONE,
                    ),
                    (
                        "users_field_data.status",
                        HANDLERS_FILTER_USERS_FIELD_DATA_STATUS,
                    ),
                    (
                        "users_field_data.created",
                        HANDLERS_FILTER_USERS_FIELD_DATA_CREATED,
                    ),
                    (
                        "users_field_data.changed",
                        HANDLERS_FILTER_USERS_FIELD_DATA_CHANGED,
                    ),
                    (
                        "users_field_data.access",
                        HANDLERS_FILTER_USERS_FIELD_DATA_ACCESS,
                    ),
                    (
                        "users_field_data.login",
                        HANDLERS_FILTER_USERS_FIELD_DATA_LOGIN,
                    ),
                    (
                        "users_field_data.init",
                        HANDLERS_FILTER_USERS_FIELD_DATA_INIT,
                    ),
                    (
                        "users_field_data.default_langcode",
                        HANDLERS_FILTER_USERS_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "users_field_data.uid_raw",
                        HANDLERS_FILTER_USERS_FIELD_DATA_UID_RAW,
                    ),
                    ("views.combine", HANDLERS_FILTER_VIEWS_COMBINE),
                ]),
            ),
            (
                "argument",
                Map(&[
                    ("node_field_data.nid", HANDLERS_ARGUMENT_NODE_FIELD_DATA_NID),
                    ("node_field_data.vid", HANDLERS_ARGUMENT_NODE_FIELD_DATA_VID),
                    (
                        "node_field_data.type",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_TYPE,
                    ),
                    (
                        "node_field_data.langcode",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "node_field_data.status",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_STATUS,
                    ),
                    ("node_field_data.uid", HANDLERS_ARGUMENT_NODE_FIELD_DATA_UID),
                    (
                        "node_field_data.title",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_TITLE,
                    ),
                    (
                        "node_field_data.created",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED,
                    ),
                    (
                        "node_field_data.changed",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED,
                    ),
                    (
                        "node_field_data.promote",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_PROMOTE,
                    ),
                    (
                        "node_field_data.sticky",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_STICKY,
                    ),
                    (
                        "node_field_data.default_langcode",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "node_field_data.revision_translation_affected",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED,
                    ),
                    (
                        "node_field_data.created_fulldate",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_FULLDATE,
                    ),
                    (
                        "node_field_data.created_year_month",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_YEAR_MONTH,
                    ),
                    (
                        "node_field_data.created_year",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_YEAR,
                    ),
                    (
                        "node_field_data.created_month",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_MONTH,
                    ),
                    (
                        "node_field_data.created_day",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_DAY,
                    ),
                    (
                        "node_field_data.created_week",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_WEEK,
                    ),
                    (
                        "node_field_data.changed_fulldate",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_FULLDATE,
                    ),
                    (
                        "node_field_data.changed_year_month",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_YEAR_MONTH,
                    ),
                    (
                        "node_field_data.changed_year",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_YEAR,
                    ),
                    (
                        "node_field_data.changed_month",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_MONTH,
                    ),
                    (
                        "node_field_data.changed_day",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_DAY,
                    ),
                    (
                        "node_field_data.changed_week",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_WEEK,
                    ),
                    (
                        "node_field_data.uid_revision",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_UID_REVISION,
                    ),
                    (
                        "node_field_data.term_node_tid_depth",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH,
                    ),
                    (
                        "node_field_data.term_node_tid_depth_modifier",
                        HANDLERS_ARGUMENT_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH_MODIFIER,
                    ),
                    (
                        "users_field_data.uid",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_UID,
                    ),
                    (
                        "users_field_data.langcode",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_langcode",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_PREFERRED_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_admin_langcode",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE,
                    ),
                    (
                        "users_field_data.name",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_NAME,
                    ),
                    (
                        "users_field_data.mail",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_MAIL,
                    ),
                    (
                        "users_field_data.timezone",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_TIMEZONE,
                    ),
                    (
                        "users_field_data.status",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_STATUS,
                    ),
                    (
                        "users_field_data.created",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED,
                    ),
                    (
                        "users_field_data.changed",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED,
                    ),
                    (
                        "users_field_data.access",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_ACCESS,
                    ),
                    (
                        "users_field_data.login",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_LOGIN,
                    ),
                    (
                        "users_field_data.init",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_INIT,
                    ),
                    (
                        "users_field_data.default_langcode",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "users_field_data.created_fulldate",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_FULLDATE,
                    ),
                    (
                        "users_field_data.created_year_month",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_YEAR_MONTH,
                    ),
                    (
                        "users_field_data.created_year",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_YEAR,
                    ),
                    (
                        "users_field_data.created_month",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_MONTH,
                    ),
                    (
                        "users_field_data.created_day",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_DAY,
                    ),
                    (
                        "users_field_data.created_week",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_WEEK,
                    ),
                    (
                        "users_field_data.changed_fulldate",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_FULLDATE,
                    ),
                    (
                        "users_field_data.changed_year_month",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_YEAR_MONTH,
                    ),
                    (
                        "users_field_data.changed_year",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_YEAR,
                    ),
                    (
                        "users_field_data.changed_month",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_MONTH,
                    ),
                    (
                        "users_field_data.changed_day",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_DAY,
                    ),
                    (
                        "users_field_data.changed_week",
                        HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_WEEK,
                    ),
                    ("views.null", HANDLERS_ARGUMENT_VIEWS_NULL),
                ]),
            ),
            (
                "sort",
                Map(&[
                    ("node_field_data.nid", HANDLERS_SORT_NODE_FIELD_DATA_NID),
                    ("node_field_data.vid", HANDLERS_SORT_NODE_FIELD_DATA_VID),
                    ("node_field_data.type", HANDLERS_SORT_NODE_FIELD_DATA_TYPE),
                    (
                        "node_field_data.langcode",
                        HANDLERS_SORT_NODE_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "node_field_data.status",
                        HANDLERS_SORT_NODE_FIELD_DATA_STATUS,
                    ),
                    ("node_field_data.uid", HANDLERS_SORT_NODE_FIELD_DATA_UID),
                    ("node_field_data.title", HANDLERS_SORT_NODE_FIELD_DATA_TITLE),
                    (
                        "node_field_data.created",
                        HANDLERS_SORT_NODE_FIELD_DATA_CREATED,
                    ),
                    (
                        "node_field_data.changed",
                        HANDLERS_SORT_NODE_FIELD_DATA_CHANGED,
                    ),
                    (
                        "node_field_data.promote",
                        HANDLERS_SORT_NODE_FIELD_DATA_PROMOTE,
                    ),
                    (
                        "node_field_data.sticky",
                        HANDLERS_SORT_NODE_FIELD_DATA_STICKY,
                    ),
                    (
                        "node_field_data.default_langcode",
                        HANDLERS_SORT_NODE_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    (
                        "node_field_data.revision_translation_affected",
                        HANDLERS_SORT_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED,
                    ),
                    ("users_field_data.uid", HANDLERS_SORT_USERS_FIELD_DATA_UID),
                    (
                        "users_field_data.langcode",
                        HANDLERS_SORT_USERS_FIELD_DATA_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_langcode",
                        HANDLERS_SORT_USERS_FIELD_DATA_PREFERRED_LANGCODE,
                    ),
                    (
                        "users_field_data.preferred_admin_langcode",
                        HANDLERS_SORT_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE,
                    ),
                    ("users_field_data.name", HANDLERS_SORT_USERS_FIELD_DATA_NAME),
                    ("users_field_data.mail", HANDLERS_SORT_USERS_FIELD_DATA_MAIL),
                    (
                        "users_field_data.timezone",
                        HANDLERS_SORT_USERS_FIELD_DATA_TIMEZONE,
                    ),
                    (
                        "users_field_data.status",
                        HANDLERS_SORT_USERS_FIELD_DATA_STATUS,
                    ),
                    (
                        "users_field_data.created",
                        HANDLERS_SORT_USERS_FIELD_DATA_CREATED,
                    ),
                    (
                        "users_field_data.changed",
                        HANDLERS_SORT_USERS_FIELD_DATA_CHANGED,
                    ),
                    (
                        "users_field_data.access",
                        HANDLERS_SORT_USERS_FIELD_DATA_ACCESS,
                    ),
                    (
                        "users_field_data.login",
                        HANDLERS_SORT_USERS_FIELD_DATA_LOGIN,
                    ),
                    ("users_field_data.init", HANDLERS_SORT_USERS_FIELD_DATA_INIT),
                    (
                        "users_field_data.default_langcode",
                        HANDLERS_SORT_USERS_FIELD_DATA_DEFAULT_LANGCODE,
                    ),
                    ("views.random", HANDLERS_SORT_VIEWS_RANDOM),
                ]),
            ),
            (
                "relationship",
                Map(&[
                    (
                        "node_field_data.uid",
                        HANDLERS_RELATIONSHIP_NODE_FIELD_DATA_UID,
                    ),
                    (
                        "node_field_data.term_node_tid",
                        HANDLERS_RELATIONSHIP_NODE_FIELD_DATA_TERM_NODE_TID,
                    ),
                    (
                        "users_field_data.uid",
                        HANDLERS_RELATIONSHIP_USERS_FIELD_DATA_UID,
                    ),
                    (
                        "users_field_data.uid_representative",
                        HANDLERS_RELATIONSHIP_USERS_FIELD_DATA_UID_REPRESENTATIVE,
                    ),
                    // tests/fixtures/handler_info13.php.
                    (
                        "file_managed.reverse_user_picture_user",
                        HANDLERS_RELATIONSHIP_FILE_MANAGED_REVERSE_USER_PICTURE_USER,
                    ),
                ]),
            ),
            (
                "area",
                Map(&[
                    ("views.area", HANDLERS_AREA_VIEWS_AREA),
                    (
                        "views.area_text_custom",
                        HANDLERS_AREA_VIEWS_AREA_TEXT_CUSTOM,
                    ),
                    ("views.title", HANDLERS_AREA_VIEWS_TITLE),
                    ("views.view", HANDLERS_AREA_VIEWS_VIEW),
                    ("views.result", HANDLERS_AREA_VIEWS_RESULT),
                    ("views.messages", HANDLERS_AREA_VIEWS_MESSAGES),
                    (
                        "views.http_status_code",
                        HANDLERS_AREA_VIEWS_HTTP_STATUS_CODE,
                    ),
                    ("views.display_link", HANDLERS_AREA_VIEWS_DISPLAY_LINK),
                    ("views.entity_block", HANDLERS_AREA_VIEWS_ENTITY_BLOCK),
                    (
                        "views.entity_block_content",
                        HANDLERS_AREA_VIEWS_ENTITY_BLOCK_CONTENT,
                    ),
                    ("views.entity_file", HANDLERS_AREA_VIEWS_ENTITY_FILE),
                    (
                        "views.entity_menu_link_content",
                        HANDLERS_AREA_VIEWS_ENTITY_MENU_LINK_CONTENT,
                    ),
                    ("views.entity_node", HANDLERS_AREA_VIEWS_ENTITY_NODE),
                    (
                        "views.entity_path_alias",
                        HANDLERS_AREA_VIEWS_ENTITY_PATH_ALIAS,
                    ),
                    (
                        "views.entity_taxonomy_term",
                        HANDLERS_AREA_VIEWS_ENTITY_TAXONOMY_TERM,
                    ),
                    ("views.entity_user", HANDLERS_AREA_VIEWS_ENTITY_USER),
                ]),
            ),
        ]),
    ),
    (
        "formatters",
        Map(&[
            (
                "integer",
                Map(&[
                    ("file_size", Str("Bytes (KB, MB, ...)")),
                    ("number_unformatted", Str("Unformatted")),
                    ("number_integer", Str("Default")),
                ]),
            ),
            (
                "entity_reference",
                Map(&[
                    ("entity_reference_rss_category", Str("RSS category")),
                    ("author", Str("Author")),
                    ("entity_reference_entity_view", Str("Rendered entity")),
                    ("entity_reference_label", Str("Label")),
                    ("entity_reference_entity_id", Str("Entity ID")),
                ]),
            ),
            ("language", Map(&[("language", Str("Language"))])),
            ("boolean", Map(&[("boolean", Str("Boolean"))])),
            (
                "string",
                Map(&[
                    ("file_extension", Str("File extension")),
                    ("file_link", Str("File link")),
                    ("file_filemime", Str("File MIME")),
                    ("user_name", Str("User name")),
                    ("string", Str("Plain text")),
                ]),
            ),
            (
                "created",
                Map(&[
                    ("timestamp", Str("Default")),
                    ("timestamp_ago", Str("Time ago")),
                ]),
            ),
            (
                "changed",
                Map(&[
                    ("timestamp", Str("Default")),
                    ("timestamp_ago", Str("Time ago")),
                ]),
            ),
            (
                "email",
                Map(&[
                    ("email_mailto", Str("Email")),
                    ("basic_string", Str("Plain text")),
                ]),
            ),
            (
                "timestamp",
                Map(&[
                    ("timestamp", Str("Default")),
                    ("timestamp_ago", Str("Time ago")),
                ]),
            ),
        ]),
    ),
    (
        "formatter_settings",
        Map(&[
            ("file_size", List(&[])),
            ("number_unformatted", List(&[])),
            (
                "number_integer",
                Map(&[
                    ("thousand_separator", Str("")),
                    ("prefix_suffix", Bool(true)),
                ]),
            ),
            ("entity_reference_rss_category", List(&[])),
            ("author", List(&[])),
            (
                "entity_reference_entity_view",
                Map(&[("view_mode", Str("default")), ("link", Bool(false))]),
            ),
            ("entity_reference_label", Map(&[("link", Bool(true))])),
            ("entity_reference_entity_id", List(&[])),
            (
                "language",
                Map(&[
                    ("link_to_entity", Bool(false)),
                    ("link_rel", Str("canonical")),
                    ("native_language", Bool(false)),
                ]),
            ),
            (
                "boolean",
                Map(&[
                    ("format", Str("default")),
                    ("format_custom_false", Str("")),
                    ("format_custom_true", Str("")),
                ]),
            ),
            (
                "file_extension",
                Map(&[
                    ("link_to_file", Bool(false)),
                    ("extension_detect_tar", Bool(false)),
                ]),
            ),
            ("file_link", Map(&[("link_to_file", Bool(true))])),
            (
                "file_filemime",
                Map(&[
                    ("link_to_file", Bool(false)),
                    ("filemime_image", Bool(false)),
                ]),
            ),
            ("user_name", Map(&[("link_to_entity", Bool(true))])),
            (
                "string",
                Map(&[
                    ("link_to_entity", Bool(false)),
                    ("link_rel", Str("canonical")),
                ]),
            ),
            (
                "timestamp",
                Map(&[
                    ("date_format", Str("medium")),
                    ("custom_date_format", Str("")),
                    ("timezone", Str("")),
                    ("tooltip", FORMATTER_SETTINGS_TIMESTAMP_TOOLTIP),
                    ("time_diff", FORMATTER_SETTINGS_TIMESTAMP_TIME_DIFF),
                ]),
            ),
            (
                "timestamp_ago",
                Map(&[
                    ("future_format", Str("@interval hence")),
                    ("past_format", Str("@interval ago")),
                    ("granularity", Int(2)),
                ]),
            ),
            ("email_mailto", List(&[])),
            ("basic_string", List(&[])),
        ]),
    ),
    (
        "plugins",
        Map(&[
            (
                "argument_default",
                List(&[
                    PLUGINS_ARGUMENT_DEFAULT_0,
                    PLUGINS_ARGUMENT_DEFAULT_1,
                    PLUGINS_ARGUMENT_DEFAULT_2,
                    PLUGINS_ARGUMENT_DEFAULT_3,
                    PLUGINS_ARGUMENT_DEFAULT_4,
                    PLUGINS_ARGUMENT_DEFAULT_5,
                    PLUGINS_ARGUMENT_DEFAULT_6,
                    PLUGINS_ARGUMENT_DEFAULT_7,
                    PLUGINS_ARGUMENT_DEFAULT_8,
                    PLUGINS_ARGUMENT_DEFAULT_9,
                ]),
            ),
            (
                "argument_validator",
                List(&[
                    PLUGINS_ARGUMENT_VALIDATOR_0,
                    PLUGINS_ARGUMENT_VALIDATOR_1,
                    PLUGINS_ARGUMENT_VALIDATOR_2,
                    PLUGINS_ARGUMENT_VALIDATOR_3,
                    PLUGINS_ARGUMENT_VALIDATOR_4,
                    PLUGINS_ARGUMENT_VALIDATOR_5,
                    PLUGINS_ARGUMENT_VALIDATOR_6,
                    PLUGINS_ARGUMENT_VALIDATOR_7,
                    PLUGINS_ARGUMENT_VALIDATOR_8,
                    PLUGINS_ARGUMENT_VALIDATOR_9,
                    PLUGINS_ARGUMENT_VALIDATOR_10,
                    PLUGINS_ARGUMENT_VALIDATOR_11,
                    PLUGINS_ARGUMENT_VALIDATOR_12,
                    PLUGINS_ARGUMENT_VALIDATOR_13,
                    PLUGINS_ARGUMENT_VALIDATOR_14,
                    PLUGINS_ARGUMENT_VALIDATOR_15,
                    PLUGINS_ARGUMENT_VALIDATOR_16,
                    PLUGINS_ARGUMENT_VALIDATOR_17,
                    PLUGINS_ARGUMENT_VALIDATOR_18,
                    PLUGINS_ARGUMENT_VALIDATOR_19,
                    PLUGINS_ARGUMENT_VALIDATOR_20,
                    PLUGINS_ARGUMENT_VALIDATOR_21,
                    PLUGINS_ARGUMENT_VALIDATOR_22,
                    PLUGINS_ARGUMENT_VALIDATOR_23,
                    PLUGINS_ARGUMENT_VALIDATOR_24,
                    PLUGINS_ARGUMENT_VALIDATOR_25,
                    PLUGINS_ARGUMENT_VALIDATOR_26,
                    PLUGINS_ARGUMENT_VALIDATOR_27,
                    PLUGINS_ARGUMENT_VALIDATOR_28,
                    PLUGINS_ARGUMENT_VALIDATOR_29,
                    PLUGINS_ARGUMENT_VALIDATOR_30,
                ]),
            ),
        ]),
    ),
    (
        "roles",
        Map(&[
            ("anonymous", Str("Anonymous user")),
            ("authenticated", Str("Authenticated user")),
            ("content_editor", Str("Content editor")),
            ("administrator", Str("Administrator")),
        ]),
    ),
]);

const DEFAULTS_FIELD_FIELD: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("ID")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Str("value")),
    ("type", Str("number_integer")),
    ("settings", List(&[])),
    ("group_column", Str("value")),
    ("group_columns", List(&[])),
    ("group_rows", Bool(true)),
    ("delta_limit", Int(0)),
    ("delta_offset", Int(0)),
    ("delta_reversed", Bool(false)),
    ("delta_first_last", Bool(false)),
    ("multi_type", Str("separator")),
    ("separator", Str(", ")),
    ("field_api_classes", Bool(false)),
]);

const DEFAULTS_FIELD_FIELD_LANGUAGE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Translation language")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Str("value")),
    ("type", Str("language")),
    ("settings", List(&[])),
    ("group_column", Str("value")),
    ("group_columns", List(&[])),
    ("group_rows", Bool(true)),
    ("delta_limit", Int(0)),
    ("delta_offset", Int(0)),
    ("delta_reversed", Bool(false)),
    ("delta_first_last", Bool(false)),
    ("multi_type", Str("separator")),
    ("separator", Str(", ")),
    ("field_api_classes", Bool(false)),
]);

const DEFAULTS_FIELD_TAXONOMY_INDEX_TID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("All taxonomy terms")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("type", Str("separator")),
    ("separator", Str(", ")),
    ("link_to_taxonomy", Bool(true)),
    ("limit", Bool(false)),
    ("vids", List(&[])),
]);

const DEFAULTS_FIELD_CUSTOM: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Custom text")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(false)),
]);

const DEFAULTS_FIELD_COUNTER: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("View result counter")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("counter_start", Int(1)),
]);

const DEFAULTS_FIELD_DROPBUTTON: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Dropbutton")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("fields", List(&[])),
    ("destination", Bool(true)),
]);

const DEFAULTS_FIELD_CONTEXTUAL_LINKS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Contextual Links")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("fields", List(&[])),
    ("destination", Int(1)),
]);

const DEFAULTS_FILTER_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    (
        "value",
        Map(&[("min", Str("")), ("max", Str("")), ("value", Str(""))]),
    ),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("placeholder", Str("")),
            ("min_placeholder", Str("")),
            ("max_placeholder", Str("")),
            ("min_label", Str("Minimum")),
            ("max_label", Str("Maximum")),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_BUNDLE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("in")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_LANGUAGE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("in")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_BOOLEAN: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    ("value", Bool(false)),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_USER_NAME: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("in")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_STRING: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    ("value", Str("")),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("placeholder", Str("")),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_DATE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    (
        "value",
        Map(&[
            ("min", Str("")),
            ("max", Str("")),
            ("value", Str("")),
            ("type", Str("date")),
        ]),
    ),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("placeholder", Str("")),
            ("min_placeholder", Str("")),
            ("max_placeholder", Str("")),
            ("min_label", Str("Start date")),
            ("max_label", Str("End date")),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_NODE_STATUS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    ("value", Str("")),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_NODE_UID_REVISION: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("in")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_TAXONOMY_INDEX_TID_DEPTH: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("or")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
    ("reduce_duplicates", Bool(false)),
    ("type", Str("textfield")),
    ("limit", Bool(true)),
    ("vid", Str("")),
    ("hierarchy", Bool(false)),
    ("error_message", Bool(true)),
    ("depth", Int(0)),
]);

const DEFAULTS_FILTER_COMBINE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    ("value", Str("")),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("placeholder", Str("")),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
    ("fields", List(&[])),
]);

const DEFAULTS_ARGUMENT_NODE_NID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const DEFAULTS_ARGUMENT_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const DEFAULTS_ARGUMENT_NODE_TYPE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("glossary", Bool(false)),
    ("limit", Int(0)),
    ("case", Str("none")),
    ("path_case", Str("none")),
    ("transform_dash", Bool(false)),
    ("break_phrase", Bool(false)),
]);

const DEFAULTS_ARGUMENT_LANGUAGE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_ENTITY_TARGET_ID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const DEFAULTS_ARGUMENT_STRING: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("glossary", Bool(false)),
    ("limit", Int(0)),
    ("case", Str("none")),
    ("path_case", Str("none")),
    ("transform_dash", Bool(false)),
    ("break_phrase", Bool(false)),
]);

const DEFAULTS_ARGUMENT_DATE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_FULLDATE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_YEAR_MONTH: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_YEAR: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_MONTH: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_DAY: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_DATE_WEEK: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_NODE_UID_REVISION: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("depth", Int(0)),
    ("break_phrase", Bool(false)),
    ("use_taxonomy_term_path", Bool(false)),
]);

const DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH_MODIFIER: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_ARGUMENT_USER_UID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("not", Bool(false)),
]);

const DEFAULTS_ARGUMENT_NULL: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("must_not_be", Bool(false)),
]);

const DEFAULTS_SORT_STANDARD: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
]);

const DEFAULTS_SORT_DATE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
    ("granularity", Str("second")),
]);

const DEFAULTS_SORT_RANDOM: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
]);

const DEFAULTS_RELATIONSHIP_STANDARD: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("User")),
    ("required", Bool(false)),
]);

const DEFAULTS_RELATIONSHIP_NODE_TERM_DATA: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("term")),
    ("required", Bool(false)),
    ("vids", List(&[])),
]);

const DEFAULTS_RELATIONSHIP_GROUPWISE_MAX: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("Representative node")),
    ("required", Bool(false)),
    ("subquery_sort", Null),
    ("subquery_order", Str("DESC")),
    ("subquery_regenerate", Bool(false)),
    ("subquery_view", Bool(false)),
    ("subquery_namespace", Bool(false)),
]);

const DEFAULTS_AREA_TEXT: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("tokenize", Bool(false)),
    ("content", Map(&[("value", Str("")), ("format", Null)])),
]);

const DEFAULTS_AREA_TEXT_CUSTOM: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("tokenize", Bool(false)),
    ("content", Str("")),
]);

const DEFAULTS_AREA_TITLE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("title", Str("")),
]);

const DEFAULTS_AREA_VIEW: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("view_to_insert", Str("")),
    ("inherit_arguments", Bool(false)),
]);

const DEFAULTS_AREA_RESULT: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("content", Str("Displaying @start - @end of @total")),
]);

const DEFAULTS_AREA_MESSAGES: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(true)),
]);

const DEFAULTS_AREA_HTTP_STATUS_CODE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("status_code", Int(200)),
]);

const DEFAULTS_AREA_DISPLAY_LINK: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("display_id", Null),
    ("label", Null),
]);

const DEFAULTS_AREA_ENTITY: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("empty", Bool(false)),
    ("tokenize", Bool(true)),
    ("target", Str("")),
    ("view_mode", Str("default")),
    ("bypass_access", Bool(false)),
]);

const DEFINITIONS_FIELD_FIELD: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Bool(true)),
    ("type", Bool(true)),
    ("settings", Bool(true)),
    ("group_column", Bool(true)),
    ("group_columns", Bool(true)),
    ("group_rows", Bool(true)),
    ("delta_limit", Bool(true)),
    ("delta_offset", Bool(true)),
    ("delta_reversed", Bool(true)),
    ("delta_first_last", Bool(true)),
    ("multi_type", Bool(true)),
    ("separator", Bool(true)),
    ("field_api_classes", Bool(true)),
]);

const DEFINITIONS_FIELD_FIELD_LANGUAGE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("click_sort_column", Bool(true)),
    ("type", Bool(true)),
    ("settings", Bool(true)),
    ("group_column", Bool(true)),
    ("group_columns", Bool(true)),
    ("group_rows", Bool(true)),
    ("delta_limit", Bool(true)),
    ("delta_offset", Bool(true)),
    ("delta_reversed", Bool(true)),
    ("delta_first_last", Bool(true)),
    ("multi_type", Bool(true)),
    ("separator", Bool(true)),
    ("field_api_classes", Bool(true)),
]);

const DEFINITIONS_FIELD_TAXONOMY_INDEX_TID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("type", Bool(true)),
    ("separator", Bool(true)),
    ("link_to_taxonomy", Bool(true)),
    ("limit", Bool(true)),
    ("vids", Bool(true)),
]);

const DEFINITIONS_FIELD_CUSTOM: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
]);

const DEFINITIONS_FIELD_COUNTER: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("counter_start", Bool(true)),
]);

const DEFINITIONS_FIELD_DROPBUTTON: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("fields", Bool(true)),
    ("destination", Bool(true)),
]);

const DEFINITIONS_FIELD_CONTEXTUAL_LINKS: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("fields", Bool(true)),
    ("destination", Bool(true)),
]);

const DEFINITIONS_FILTER_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    (
        "value",
        Map(&[
            ("min", Bool(true)),
            ("max", Bool(true)),
            ("value", Bool(true)),
        ]),
    ),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("placeholder", Bool(true)),
            ("min_placeholder", Bool(true)),
            ("max_placeholder", Bool(true)),
            ("min_label", Bool(true)),
            ("max_label", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_BUNDLE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_LANGUAGE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_BOOLEAN: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_USER_NAME: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_STRING: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("placeholder", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_DATE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    (
        "value",
        Map(&[
            ("min", Bool(true)),
            ("max", Bool(true)),
            ("value", Bool(true)),
            ("type", Bool(true)),
        ]),
    ),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("placeholder", Bool(true)),
            ("min_placeholder", Bool(true)),
            ("max_placeholder", Bool(true)),
            ("min_label", Bool(true)),
            ("max_label", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_NODE_STATUS: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_NODE_UID_REVISION: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_TAXONOMY_INDEX_TID_DEPTH: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
    ("reduce_duplicates", Bool(true)),
    ("type", Bool(true)),
    ("limit", Bool(true)),
    ("vid", Bool(true)),
    ("hierarchy", Bool(true)),
    ("error_message", Bool(true)),
    ("depth", Bool(true)),
]);

const DEFINITIONS_FILTER_COMBINE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("placeholder", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
    ("fields", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_NODE_NID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("not", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("not", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_NODE_TYPE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("glossary", Bool(true)),
    ("limit", Bool(true)),
    ("case", Bool(true)),
    ("path_case", Bool(true)),
    ("transform_dash", Bool(true)),
    ("break_phrase", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_LANGUAGE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_ENTITY_TARGET_ID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("not", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_STRING: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("glossary", Bool(true)),
    ("limit", Bool(true)),
    ("case", Bool(true)),
    ("path_case", Bool(true)),
    ("transform_dash", Bool(true)),
    ("break_phrase", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_FULLDATE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_YEAR_MONTH: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_YEAR: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_MONTH: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_DAY: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_DATE_WEEK: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_NODE_UID_REVISION: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("not", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("depth", Bool(true)),
    ("break_phrase", Bool(true)),
    ("use_taxonomy_term_path", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID_DEPTH_MODIFIER: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_USER_UID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("not", Bool(true)),
]);

const DEFINITIONS_ARGUMENT_NULL: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("must_not_be", Bool(true)),
]);

const DEFINITIONS_SORT_STANDARD: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("order", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[("label", Bool(true)), ("field_identifier", Bool(true))]),
    ),
]);

const DEFINITIONS_SORT_DATE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("order", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[("label", Bool(true)), ("field_identifier", Bool(true))]),
    ),
    ("granularity", Bool(true)),
]);

const DEFINITIONS_SORT_RANDOM: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("order", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[("label", Bool(true)), ("field_identifier", Bool(true))]),
    ),
]);

const DEFINITIONS_RELATIONSHIP_STANDARD: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("required", Bool(true)),
]);

const DEFINITIONS_RELATIONSHIP_NODE_TERM_DATA: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("required", Bool(true)),
    ("vids", Bool(true)),
]);

const DEFINITIONS_RELATIONSHIP_GROUPWISE_MAX: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("required", Bool(true)),
    ("subquery_sort", Bool(true)),
    ("subquery_order", Bool(true)),
    ("subquery_regenerate", Bool(true)),
    ("subquery_view", Bool(true)),
    ("subquery_namespace", Bool(true)),
]);

const DEFINITIONS_AREA_TEXT: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("tokenize", Bool(true)),
    (
        "content",
        Map(&[("value", Bool(true)), ("format", Bool(true))]),
    ),
]);

const DEFINITIONS_AREA_TEXT_CUSTOM: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("tokenize", Bool(true)),
    ("content", Bool(true)),
]);

const DEFINITIONS_AREA_TITLE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("title", Bool(true)),
]);

const DEFINITIONS_AREA_VIEW: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("view_to_insert", Bool(true)),
    ("inherit_arguments", Bool(true)),
]);

const DEFINITIONS_AREA_RESULT: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("content", Bool(true)),
]);

const DEFINITIONS_AREA_MESSAGES: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
]);

const DEFINITIONS_AREA_HTTP_STATUS_CODE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("status_code", Bool(true)),
]);

const DEFINITIONS_AREA_DISPLAY_LINK: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("display_id", Bool(true)),
    ("label", Bool(true)),
]);

const DEFINITIONS_AREA_ENTITY: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("empty", Bool(true)),
    ("tokenize", Bool(true)),
    ("target", Bool(true)),
    ("view_mode", Bool(true)),
    ("bypass_access", Bool(true)),
]);

const HANDLERS_FIELD_NODE_FIELD_TAGS_FIELD_TAGS: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Tags")),
            ("click_sort_column", Str("target_id")),
            ("type", Str("entity_reference_label")),
            ("group_column", Str("target_id")),
        ]),
    ),
    ("field_type", Str("entity_reference")),
    ("columns", List(&[Str("target_id")])),
    ("multiple", Bool(true)),
    ("cardinality", Int(-1)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_NID: Val = Map(&[
    ("plugin_id", Str("field")),
    ("field_type", Str("integer")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_VID: Val = Map(&[
    ("plugin_id", Str("field")),
    ("options", Map(&[("label", Str("Revision ID"))])),
    ("field_type", Str("integer")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_TYPE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Content type")),
            ("click_sort_column", Str("target_id")),
            ("type", Str("entity_reference_label")),
            ("group_column", Str("target_id")),
        ]),
    ),
    ("field_type", Str("entity_reference")),
    ("columns", List(&[Str("target_id")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field_language")),
    ("field_type", Str("language")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_STATUS: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Published")), ("type", Str("boolean"))]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Authored by")),
            ("click_sort_column", Str("target_id")),
            ("type", Str("entity_reference_label")),
            ("group_column", Str("target_id")),
        ]),
    ),
    ("field_type", Str("entity_reference")),
    ("columns", List(&[Str("target_id")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_TITLE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Title")),
            ("type", Str("string")),
            ("settings", Map(&[("link_to_entity", Bool(true))])),
        ]),
    ),
    ("field_type", Str("string")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_CREATED: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Authored on")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("created")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_CHANGED: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Changed")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("changed")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_PROMOTE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Promoted")), ("type", Str("boolean"))]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_STICKY: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Sticky at top of lists")),
            ("type", Str("boolean")),
        ]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Default translation")),
            ("type", Str("boolean")),
        ]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Revision translation affected")),
            ("type", Str("boolean")),
        ]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_NODE_FIELD_DATA_TERM_NODE_TID: Val =
    Map(&[("plugin_id", Str("taxonomy_index_tid"))]);

const HANDLERS_FIELD_USERS_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("field")),
    ("options", Map(&[("label", Str("User ID"))])),
    ("field_type", Str("integer")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field_language")),
    ("options", Map(&[("label", Str("Translation language"))])),
    ("field_type", Str("language")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_PREFERRED_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field_language")),
    ("options", Map(&[("label", Str("Preferred language"))])),
    ("field_type", Str("language")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field_language")),
    (
        "options",
        Map(&[("label", Str("Preferred admin language"))]),
    ),
    ("field_type", Str("language")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_NAME: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Name")), ("type", Str("user_name"))]),
    ),
    ("field_type", Str("string")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_MAIL: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Email")), ("type", Str("basic_string"))]),
    ),
    ("field_type", Str("email")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_TIMEZONE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Timezone")), ("type", Str("string"))]),
    ),
    ("field_type", Str("string")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_STATUS: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("User status")), ("type", Str("boolean"))]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_CREATED: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Created")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("created")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_CHANGED: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Updated date")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("changed")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_ACCESS: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Last access")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("timestamp")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_LOGIN: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[("label", Str("Last login")), ("type", Str("timestamp"))]),
    ),
    ("field_type", Str("timestamp")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_INIT: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Initial email")),
            ("type", Str("basic_string")),
        ]),
    ),
    ("field_type", Str("email")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_USERS_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[
    ("plugin_id", Str("field")),
    (
        "options",
        Map(&[
            ("label", Str("Default translation")),
            ("type", Str("boolean")),
        ]),
    ),
    ("field_type", Str("boolean")),
    ("columns", List(&[Str("value")])),
    ("multiple", Bool(false)),
]);

const HANDLERS_FIELD_VIEWS_NOTHING: Val = Map(&[("plugin_id", Str("custom"))]);

const HANDLERS_FIELD_VIEWS_COUNTER: Val = Map(&[("plugin_id", Str("counter"))]);

const HANDLERS_FIELD_VIEWS_DROPBUTTON: Val = Map(&[("plugin_id", Str("dropbutton"))]);

const HANDLERS_FIELD_VIEWS_CONTEXTUAL_LINKS: Val = Map(&[("plugin_id", Str("contextual_links"))]);

const HANDLERS_FILTER_NODE_FIELD_DATA_NID: Val = Map(&[
    ("plugin_id", Str("numeric")),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_VID: Val = Map(&[
    ("plugin_id", Str("numeric")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Minimum")),
                ("max_label", Str("Maximum")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_TYPE: Val = Map(&[
    ("plugin_id", Str("bundle")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("value_options", Map(&[("article", Str("Article"))])),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_LANGCODE: Val = Map(&[
    ("plugin_id", Str("language")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    (
        "value_options",
        Map(&[
            (
                "***LANGUAGE_site_default***",
                Str("Site's default language (English)"),
            ),
            (
                "***LANGUAGE_language_interface***",
                Str("Interface text language selected for page"),
            ),
            (
                "***LANGUAGE_language_content***",
                Str("Content language selected for page"),
            ),
            ("en", Str("English")),
            ("und", Str("Not specified")),
            ("zxx", Str("Not applicable")),
        ]),
    ),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_STATUS: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("user_name")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("value_options", List(&[])),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_TITLE: Val = Map(&[
    ("plugin_id", Str("string")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_CREATED: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_CHANGED: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Start date")),
                ("max_label", Str("End date")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_PROMOTE: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_STICKY: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_STATUS_EXTRA: Val = Map(&[
    ("plugin_id", Str("node_status")),
    ("operators", List(&[])),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_UID_REVISION: Val = Map(&[
    ("plugin_id", Str("node_uid_revision")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("value_options", List(&[])),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH: Val = Map(&[
    ("plugin_id", Str("taxonomy_index_tid_depth")),
    ("operators", Map(&[("or", Str("Is one of"))])),
    ("value_options", List(&[])),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("user_name")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("value_options", List(&[])),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_LANGCODE: Val = Map(&[
    ("plugin_id", Str("language")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    (
        "value_options",
        Map(&[
            (
                "***LANGUAGE_site_default***",
                Str("Site's default language (English)"),
            ),
            (
                "***LANGUAGE_language_interface***",
                Str("Interface text language selected for page"),
            ),
            (
                "***LANGUAGE_language_content***",
                Str("Content language selected for page"),
            ),
            ("en", Str("English")),
            ("und", Str("Not specified")),
            ("zxx", Str("Not applicable")),
        ]),
    ),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_PREFERRED_LANGCODE: Val = Map(&[
    ("plugin_id", Str("language")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    (
        "value_options",
        Map(&[
            (
                "***LANGUAGE_site_default***",
                Str("Site's default language (English)"),
            ),
            (
                "***LANGUAGE_language_interface***",
                Str("Interface text language selected for page"),
            ),
            (
                "***LANGUAGE_language_content***",
                Str("Content language selected for page"),
            ),
            ("en", Str("English")),
            ("und", Str("Not specified")),
            ("zxx", Str("Not applicable")),
        ]),
    ),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE: Val = Map(&[
    ("plugin_id", Str("language")),
    (
        "operators",
        Map(&[
            ("in", Str("Is one of")),
            ("not in", Str("Is not one of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    (
        "value_options",
        Map(&[
            (
                "***LANGUAGE_site_default***",
                Str("Site's default language (English)"),
            ),
            (
                "***LANGUAGE_language_interface***",
                Str("Interface text language selected for page"),
            ),
            (
                "***LANGUAGE_language_content***",
                Str("Content language selected for page"),
            ),
            ("en", Str("English")),
            ("und", Str("Not specified")),
            ("zxx", Str("Not applicable")),
        ]),
    ),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_NAME: Val = Map(&[
    ("plugin_id", Str("string")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_MAIL: Val = Map(&[
    ("plugin_id", Str("string")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_TIMEZONE: Val = Map(&[
    ("plugin_id", Str("string")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_STATUS: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_CREATED: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Start date")),
                ("max_label", Str("End date")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_CHANGED: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Start date")),
                ("max_label", Str("End date")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_ACCESS: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Start date")),
                ("max_label", Str("End date")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_LOGIN: Val = Map(&[
    ("plugin_id", Str("date")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Start date")),
                ("max_label", Str("End date")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_INIT: Val = Map(&[
    ("plugin_id", Str("string")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[
    ("plugin_id", Str("boolean")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_USERS_FIELD_DATA_UID_RAW: Val = Map(&[
    ("plugin_id", Str("numeric")),
    (
        "options",
        Map(&[(
            "expose",
            Map(&[
                ("operator_id", Bool(false)),
                ("label", Str("")),
                ("description", Str("")),
                ("use_operator", Bool(false)),
                ("operator", Str("")),
                ("operator_limit_selection", Bool(false)),
                ("operator_list", List(&[])),
                ("identifier", Str("")),
                ("required", Bool(false)),
                ("remember", Bool(false)),
                ("multiple", Bool(false)),
                (
                    "remember_roles",
                    Map(&[("authenticated", Str("authenticated"))]),
                ),
                ("placeholder", Str("")),
                ("min_placeholder", Str("")),
                ("max_placeholder", Str("")),
                ("min_label", Str("Minimum")),
                ("max_label", Str("Maximum")),
            ]),
        )]),
    ),
    (
        "operators",
        Map(&[
            ("<", Str("Is less than")),
            ("<=", Str("Is less than or equal to")),
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            (">=", Str("Is greater than or equal to")),
            (">", Str("Is greater than")),
            ("between", Str("Is between")),
            ("not between", Str("Is not between")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_FILTER_VIEWS_COMBINE: Val = Map(&[
    ("plugin_id", Str("combine")),
    (
        "operators",
        Map(&[
            ("=", Str("Is equal to")),
            ("!=", Str("Is not equal to")),
            ("contains", Str("Contains")),
            ("word", Str("Contains any word")),
            ("allwords", Str("Contains all words")),
            ("starts", Str("Starts with")),
            ("not_starts", Str("Does not start with")),
            ("ends", Str("Ends with")),
            ("not_ends", Str("Does not end with")),
            ("not", Str("Does not contain")),
            ("shorterthan", Str("Length is shorter than")),
            ("longerthan", Str("Length is longer than")),
            ("regular_expression", Str("Regular expression")),
            ("not_regular_expression", Str("Negated regular expression")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(true)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_NID: Val = Map(&[
    ("plugin_id", Str("node_nid")),
    ("validate_type", Str("nid")),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_VID: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_TYPE: Val =
    Map(&[("plugin_id", Str("node_type")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_LANGCODE: Val =
    Map(&[("plugin_id", Str("language")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_STATUS: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("entity_target_id")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_TITLE: Val =
    Map(&[("plugin_id", Str("string")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_PROMOTE: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_STICKY: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_DEFAULT_LANGCODE: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_FULLDATE: Val =
    Map(&[("plugin_id", Str("date_fulldate")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_YEAR_MONTH: Val = Map(&[
    ("plugin_id", Str("date_year_month")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_YEAR: Val =
    Map(&[("plugin_id", Str("date_year")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_MONTH: Val =
    Map(&[("plugin_id", Str("date_month")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_DAY: Val =
    Map(&[("plugin_id", Str("date_day")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CREATED_WEEK: Val =
    Map(&[("plugin_id", Str("date_week")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_FULLDATE: Val =
    Map(&[("plugin_id", Str("date_fulldate")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_YEAR_MONTH: Val = Map(&[
    ("plugin_id", Str("date_year_month")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_YEAR: Val =
    Map(&[("plugin_id", Str("date_year")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_MONTH: Val =
    Map(&[("plugin_id", Str("date_month")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_DAY: Val =
    Map(&[("plugin_id", Str("date_day")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_CHANGED_WEEK: Val =
    Map(&[("plugin_id", Str("date_week")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_UID_REVISION: Val = Map(&[
    ("plugin_id", Str("node_uid_revision")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH: Val = Map(&[
    ("plugin_id", Str("taxonomy_index_tid_depth")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_NODE_FIELD_DATA_TERM_NODE_TID_DEPTH_MODIFIER: Val = Map(&[
    ("plugin_id", Str("taxonomy_index_tid_depth_modifier")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_UID: Val =
    Map(&[("plugin_id", Str("user_uid")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_LANGCODE: Val =
    Map(&[("plugin_id", Str("language")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_PREFERRED_LANGCODE: Val =
    Map(&[("plugin_id", Str("language")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE: Val =
    Map(&[("plugin_id", Str("language")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_NAME: Val =
    Map(&[("plugin_id", Str("string")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_MAIL: Val =
    Map(&[("plugin_id", Str("string")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_TIMEZONE: Val =
    Map(&[("plugin_id", Str("string")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_STATUS: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_ACCESS: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_LOGIN: Val =
    Map(&[("plugin_id", Str("date")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_INIT: Val =
    Map(&[("plugin_id", Str("string")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_DEFAULT_LANGCODE: Val =
    Map(&[("plugin_id", Str("numeric")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_FULLDATE: Val =
    Map(&[("plugin_id", Str("date_fulldate")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_YEAR_MONTH: Val = Map(&[
    ("plugin_id", Str("date_year_month")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_YEAR: Val =
    Map(&[("plugin_id", Str("date_year")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_MONTH: Val =
    Map(&[("plugin_id", Str("date_month")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_DAY: Val =
    Map(&[("plugin_id", Str("date_day")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CREATED_WEEK: Val =
    Map(&[("plugin_id", Str("date_week")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_FULLDATE: Val =
    Map(&[("plugin_id", Str("date_fulldate")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_YEAR_MONTH: Val = Map(&[
    ("plugin_id", Str("date_year_month")),
    ("validate_type", Null),
]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_YEAR: Val =
    Map(&[("plugin_id", Str("date_year")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_MONTH: Val =
    Map(&[("plugin_id", Str("date_month")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_DAY: Val =
    Map(&[("plugin_id", Str("date_day")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_USERS_FIELD_DATA_CHANGED_WEEK: Val =
    Map(&[("plugin_id", Str("date_week")), ("validate_type", Null)]);

const HANDLERS_ARGUMENT_VIEWS_NULL: Val =
    Map(&[("plugin_id", Str("null")), ("validate_type", Null)]);

const HANDLERS_SORT_NODE_FIELD_DATA_NID: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_VID: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_TYPE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_LANGCODE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_STATUS: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_UID: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_TITLE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_CREATED: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_CHANGED: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_PROMOTE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_STICKY: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_NODE_FIELD_DATA_REVISION_TRANSLATION_AFFECTED: Val =
    Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_UID: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_LANGCODE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_PREFERRED_LANGCODE: Val =
    Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_PREFERRED_ADMIN_LANGCODE: Val =
    Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_NAME: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_MAIL: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_TIMEZONE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_STATUS: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_CREATED: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_CHANGED: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_ACCESS: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_LOGIN: Val = Map(&[("plugin_id", Str("date"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_INIT: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_USERS_FIELD_DATA_DEFAULT_LANGCODE: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_SORT_VIEWS_RANDOM: Val = Map(&[("plugin_id", Str("random"))]);

const HANDLERS_RELATIONSHIP_NODE_FIELD_DATA_UID: Val = Map(&[("plugin_id", Str("standard"))]);

const HANDLERS_RELATIONSHIP_NODE_FIELD_DATA_TERM_NODE_TID: Val =
    Map(&[("plugin_id", Str("node_term_data"))]);

const HANDLERS_RELATIONSHIP_USERS_FIELD_DATA_UID: Val = Map(&[
    ("plugin_id", Str("standard")),
    ("options", Map(&[("admin_label", Str("nodes"))])),
]);

const HANDLERS_RELATIONSHIP_USERS_FIELD_DATA_UID_REPRESENTATIVE: Val =
    Map(&[("plugin_id", Str("groupwise_max"))]);

const HANDLERS_AREA_VIEWS_AREA: Val = Map(&[("plugin_id", Str("text"))]);

const HANDLERS_AREA_VIEWS_AREA_TEXT_CUSTOM: Val = Map(&[("plugin_id", Str("text_custom"))]);

const HANDLERS_AREA_VIEWS_TITLE: Val = Map(&[("plugin_id", Str("title"))]);

const HANDLERS_AREA_VIEWS_VIEW: Val = Map(&[("plugin_id", Str("view"))]);

const HANDLERS_AREA_VIEWS_RESULT: Val = Map(&[("plugin_id", Str("result"))]);

const HANDLERS_AREA_VIEWS_MESSAGES: Val = Map(&[("plugin_id", Str("messages"))]);

const HANDLERS_AREA_VIEWS_HTTP_STATUS_CODE: Val = Map(&[("plugin_id", Str("http_status_code"))]);

const HANDLERS_AREA_VIEWS_DISPLAY_LINK: Val = Map(&[("plugin_id", Str("display_link"))]);

const HANDLERS_AREA_VIEWS_ENTITY_BLOCK: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_BLOCK_CONTENT: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_FILE: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_MENU_LINK_CONTENT: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_NODE: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_PATH_ALIAS: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_TAXONOMY_TERM: Val = Map(&[("plugin_id", Str("entity"))]);

const HANDLERS_AREA_VIEWS_ENTITY_USER: Val = Map(&[("plugin_id", Str("entity"))]);

const FORMATTER_SETTINGS_TIMESTAMP_TOOLTIP: Val = Map(&[
    ("date_format", Str("long")),
    ("custom_date_format", Str("")),
]);

const FORMATTER_SETTINGS_TIMESTAMP_TIME_DIFF: Val = Map(&[
    ("enabled", Bool(false)),
    ("future_format", Str("@interval hence")),
    ("past_format", Str("@interval ago")),
    ("granularity", Int(2)),
    ("refresh", Int(60)),
]);

const PLUGINS_ARGUMENT_DEFAULT_0: Val = Map(&[
    ("id", Str("node_changed")),
    ("title", Str("Current node 'changed' time")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_1: Val = Map(&[
    ("id", Str("node_created")),
    ("title", Str("Current node 'created' time")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_2: Val = Map(&[
    ("id", Str("node")),
    ("title", Str("Content ID from URL")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_3: Val = Map(&[
    ("id", Str("taxonomy_tid")),
    ("title", Str("Taxonomy term ID from URL")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_4: Val = Map(&[
    ("id", Str("user")),
    ("title", Str("User ID from route context")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_5: Val = Map(&[
    ("id", Str("current_user")),
    ("title", Str("User ID from logged in user")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_6: Val = Map(&[
    ("id", Str("fixed")),
    ("title", Str("Fixed")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_7: Val = Map(&[
    ("id", Str("date")),
    ("title", Str("Current date")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_8: Val = Map(&[
    ("id", Str("query_parameter")),
    ("title", Str("Query parameter")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_DEFAULT_9: Val = Map(&[
    ("id", Str("raw")),
    ("title", Str("Raw value from URL")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_0: Val = Map(&[
    ("id", Str("taxonomy_term_name")),
    ("title", Str("Taxonomy term name")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_1: Val = Map(&[
    ("id", Str("user_name")),
    ("title", Str("User name")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_2: Val = Map(&[
    ("id", Str("entity:block")),
    ("title", Str("Block")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_3: Val = Map(&[
    ("id", Str("entity:block_content")),
    ("title", Str("Content block")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_4: Val = Map(&[
    ("id", Str("entity:block_content_type")),
    ("title", Str("Block type")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_5: Val = Map(&[
    ("id", Str("entity:editor")),
    ("title", Str("Text editor")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_6: Val = Map(&[
    ("id", Str("entity:field_storage_config")),
    ("title", Str("Field storage")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_7: Val = Map(&[
    ("id", Str("entity:field_config")),
    ("title", Str("Field")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_8: Val = Map(&[
    ("id", Str("entity:file")),
    ("title", Str("File")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_9: Val = Map(&[
    ("id", Str("entity:filter_format")),
    ("title", Str("Text format")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_10: Val = Map(&[
    ("id", Str("entity:image_style")),
    ("title", Str("Image style")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_11: Val = Map(&[
    ("id", Str("entity:menu_link_content")),
    ("title", Str("Custom menu link")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_12: Val = Map(&[
    ("id", Str("entity:node")),
    ("title", Str("Content")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_13: Val = Map(&[
    ("id", Str("entity:node_type")),
    ("title", Str("Content type")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_14: Val = Map(&[
    ("id", Str("entity:path_alias")),
    ("title", Str("URL alias")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_15: Val = Map(&[
    ("id", Str("entity:action")),
    ("title", Str("Action")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_16: Val = Map(&[
    ("id", Str("entity:menu")),
    ("title", Str("Menu")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_17: Val = Map(&[
    ("id", Str("entity:taxonomy_vocabulary")),
    ("title", Str("Taxonomy vocabulary")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_18: Val = Map(&[
    ("id", Str("entity:taxonomy_term")),
    ("title", Str("Taxonomy term")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_19: Val = Map(&[
    ("id", Str("entity:user_role")),
    ("title", Str("Role")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_20: Val = Map(&[
    ("id", Str("entity:user")),
    ("title", Str("User ID")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_21: Val = Map(&[
    ("id", Str("entity:view")),
    ("title", Str("View")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_22: Val = Map(&[
    ("id", Str("entity:design_token")),
    ("title", Str("Design token")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_23: Val = Map(&[
    ("id", Str("entity:base_field_override")),
    ("title", Str("Base field override")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_24: Val = Map(&[
    ("id", Str("entity:entity_view_mode")),
    ("title", Str("View mode")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_25: Val = Map(&[
    ("id", Str("entity:entity_form_display")),
    ("title", Str("Entity form display")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_26: Val = Map(&[
    ("id", Str("entity:entity_view_display")),
    ("title", Str("Entity view display")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_27: Val = Map(&[
    ("id", Str("entity:entity_form_mode")),
    ("title", Str("Form mode")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_28: Val = Map(&[
    ("id", Str("entity:date_format")),
    ("title", Str("Date format")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_29: Val = Map(&[
    ("id", Str("numeric")),
    ("title", Str("Numeric")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);

const PLUGINS_ARGUMENT_VALIDATOR_30: Val = Map(&[
    ("id", Str("none")),
    ("title", Str("- Basic validation -")),
    ("no_ui", Bool(false)),
    ("type", Null),
]);
const DEFAULTS_FIELD_STANDARD: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Title")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
]);

const DEFINITIONS_FIELD_STANDARD: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
]);

const DEFAULTS_FIELD_ENTITY_LINK: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Link to Content")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("text", Str("view")),
    ("output_url_as_text", Bool(false)),
    ("absolute", Bool(false)),
]);

const DEFINITIONS_FIELD_ENTITY_LINK: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("text", Bool(true)),
    ("output_url_as_text", Bool(true)),
    ("absolute", Bool(true)),
]);

const DEFAULTS_FIELD_ENTITY_LINK_EDIT: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Link to edit Content")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("text", Str("edit")),
    ("output_url_as_text", Bool(false)),
    ("absolute", Bool(false)),
]);

const DEFINITIONS_FIELD_ENTITY_LINK_EDIT: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("text", Bool(true)),
    ("output_url_as_text", Bool(true)),
    ("absolute", Bool(true)),
]);

const DEFAULTS_FIELD_ENTITY_LINK_DELETE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Link to delete Content")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("text", Str("delete")),
    ("output_url_as_text", Bool(false)),
    ("absolute", Bool(false)),
]);

const DEFINITIONS_FIELD_ENTITY_LINK_DELETE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("text", Bool(true)),
    ("output_url_as_text", Bool(true)),
    ("absolute", Bool(true)),
]);

const DEFAULTS_FIELD_ENTITY_OPERATIONS: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Operations links")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("destination", Bool(false)),
]);

const DEFINITIONS_FIELD_ENTITY_OPERATIONS: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("destination", Bool(true)),
]);

const DEFAULTS_FIELD_BOOLEAN: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Published")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("type", Str("yes-no")),
    ("type_custom_true", Str("")),
    ("type_custom_false", Str("")),
    ("not", Bool(false)),
]);

const DEFINITIONS_FIELD_BOOLEAN: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("type", Bool(true)),
    ("type_custom_true", Bool(true)),
    ("type_custom_false", Bool(true)),
    ("not", Bool(true)),
]);

const DEFAULTS_FIELD_MARKUP: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Title")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
]);

const DEFINITIONS_FIELD_MARKUP: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
]);

const DEFAULTS_FIELD_URL: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Title")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("display_as_link", Bool(true)),
]);

const DEFINITIONS_FIELD_URL: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("display_as_link", Bool(true)),
]);

const DEFAULTS_FIELD_DATE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("Authored on")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("date_format", Str("small")),
    ("custom_date_format", Str("")),
    ("timezone", Str("")),
]);

const DEFINITIONS_FIELD_DATE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("date_format", Bool(true)),
    ("custom_date_format", Bool(true)),
    ("timezone", Bool(true)),
]);

const DEFAULTS_FIELD_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("label", Str("ID")),
    ("exclude", Bool(false)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(false)),
            ("text", Str("")),
            ("make_link", Bool(false)),
            ("path", Str("")),
            ("absolute", Bool(false)),
            ("external", Bool(false)),
            ("replace_spaces", Bool(false)),
            ("path_case", Str("none")),
            ("trim_whitespace", Bool(false)),
            ("alt", Str("")),
            ("rel", Str("")),
            ("link_class", Str("")),
            ("prefix", Str("")),
            ("suffix", Str("")),
            ("target", Str("")),
            ("nl2br", Bool(false)),
            ("max_length", Int(0)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(false)),
            ("more_link_text", Str("")),
            ("more_link_path", Str("")),
            ("strip_tags", Bool(false)),
            ("trim", Bool(false)),
            ("preserve_tags", Str("")),
            ("html", Bool(false)),
        ]),
    ),
    ("element_type", Str("")),
    ("element_class", Str("")),
    ("element_label_type", Str("")),
    ("element_label_class", Str("")),
    ("element_label_colon", Bool(false)),
    ("element_wrapper_type", Str("")),
    ("element_wrapper_class", Str("")),
    ("element_default_classes", Bool(true)),
    ("empty", Str("")),
    ("hide_empty", Bool(false)),
    ("empty_zero", Bool(false)),
    ("hide_alter_empty", Bool(true)),
    ("set_precision", Bool(false)),
    ("precision", Int(0)),
    ("decimal", Str(".")),
    ("separator", Str(",")),
    ("format_plural", Bool(false)),
    ("format_plural_string", Str("@count\u{3}@count")),
    ("prefix", Str("")),
    ("suffix", Str("")),
]);

const DEFINITIONS_FIELD_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("label", Bool(true)),
    ("exclude", Bool(true)),
    (
        "alter",
        Map(&[
            ("alter_text", Bool(true)),
            ("text", Bool(true)),
            ("make_link", Bool(true)),
            ("path", Bool(true)),
            ("absolute", Bool(true)),
            ("external", Bool(true)),
            ("replace_spaces", Bool(true)),
            ("path_case", Bool(true)),
            ("trim_whitespace", Bool(true)),
            ("alt", Bool(true)),
            ("rel", Bool(true)),
            ("link_class", Bool(true)),
            ("prefix", Bool(true)),
            ("suffix", Bool(true)),
            ("target", Bool(true)),
            ("nl2br", Bool(true)),
            ("max_length", Bool(true)),
            ("word_boundary", Bool(true)),
            ("ellipsis", Bool(true)),
            ("more_link", Bool(true)),
            ("more_link_text", Bool(true)),
            ("more_link_path", Bool(true)),
            ("strip_tags", Bool(true)),
            ("trim", Bool(true)),
            ("preserve_tags", Bool(true)),
            ("html", Bool(true)),
        ]),
    ),
    ("element_type", Bool(true)),
    ("element_class", Bool(true)),
    ("element_label_type", Bool(true)),
    ("element_label_class", Bool(true)),
    ("element_label_colon", Bool(true)),
    ("element_wrapper_type", Bool(true)),
    ("element_wrapper_class", Bool(true)),
    ("element_default_classes", Bool(true)),
    ("empty", Bool(true)),
    ("hide_empty", Bool(true)),
    ("empty_zero", Bool(true)),
    ("hide_alter_empty", Bool(true)),
    ("set_precision", Bool(true)),
    ("precision", Bool(true)),
    ("decimal", Bool(true)),
    ("separator", Bool(true)),
    ("format_plural", Bool(true)),
    ("format_plural_string", Bool(true)),
    ("prefix", Bool(true)),
    ("suffix", Bool(true)),
]);
const DEFAULTS_ARGUMENT_TAXONOMY_INDEX_TID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("add_table", Bool(false)),
    ("require_value", Bool(false)),
    ("reduce_duplicates", Bool(false)),
]);

const DEFINITIONS_ARGUMENT_TAXONOMY_INDEX_TID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("add_table", Bool(true)),
    ("require_value", Bool(true)),
    ("reduce_duplicates", Bool(true)),
]);

const DEFAULTS_ARGUMENT_MANY_TO_ONE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
    ("break_phrase", Bool(false)),
    ("add_table", Bool(false)),
    ("require_value", Bool(false)),
    ("reduce_duplicates", Bool(false)),
]);

const DEFINITIONS_ARGUMENT_MANY_TO_ONE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
    ("break_phrase", Bool(true)),
    ("add_table", Bool(true)),
    ("require_value", Bool(true)),
    ("reduce_duplicates", Bool(true)),
]);

// tests/fixtures/handler_info13.php.

const DEFAULTS_FILTER_GROUPBY_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("=")),
    (
        "value",
        Map(&[("min", Str("")), ("max", Str("")), ("value", Str(""))]),
    ),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("placeholder", Str("")),
            ("min_placeholder", Str("")),
            ("max_placeholder", Str("")),
            ("min_label", Str("Minimum")),
            ("max_label", Str("Maximum")),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
]);

const DEFAULTS_FILTER_TAXONOMY_INDEX_TID: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("operator", Str("or")),
    ("value", List(&[])),
    ("group", Str("1")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(false)),
            ("label", Str("")),
            ("description", Str("")),
            ("use_operator", Bool(false)),
            ("operator", Str("")),
            ("operator_limit_selection", Bool(false)),
            ("operator_list", List(&[])),
            ("identifier", Str("")),
            ("required", Bool(false)),
            ("remember", Bool(false)),
            ("multiple", Bool(false)),
            (
                "remember_roles",
                Map(&[("authenticated", Str("authenticated"))]),
            ),
            ("reduce", Bool(false)),
        ]),
    ),
    ("is_grouped", Bool(false)),
    (
        "group_info",
        Map(&[
            ("label", Str("")),
            ("description", Str("")),
            ("identifier", Str("")),
            ("optional", Bool(true)),
            ("widget", Str("select")),
            ("multiple", Bool(false)),
            ("remember", Int(0)),
            ("default_group", Str("All")),
            ("default_group_multiple", List(&[])),
            ("group_items", List(&[])),
        ]),
    ),
    ("reduce_duplicates", Bool(false)),
    ("type", Str("textfield")),
    ("limit", Bool(true)),
    ("vid", Str("")),
    ("hierarchy", Bool(false)),
    ("error_message", Bool(true)),
]);

const DEFAULTS_SORT_GROUPBY_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("order", Str("ASC")),
    ("exposed", Bool(false)),
    (
        "expose",
        Map(&[("label", Str("")), ("field_identifier", Str(""))]),
    ),
]);

const DEFAULTS_ARGUMENT_GROUPBY_NUMERIC: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("")),
    ("default_action", Str("ignore")),
    (
        "exception",
        Map(&[
            ("value", Str("all")),
            ("title_enable", Bool(false)),
            ("title", Str("All")),
        ]),
    ),
    ("title_enable", Bool(false)),
    ("title", Str("")),
    ("default_argument_type", Str("fixed")),
    ("default_argument_options", List(&[])),
    ("summary_options", List(&[])),
    (
        "summary",
        Map(&[
            ("sort_order", Str("asc")),
            ("number_of_records", Int(0)),
            ("format", Str("default_summary")),
        ]),
    ),
    ("specify_validation", Bool(false)),
    (
        "validate",
        Map(&[("type", Str("none")), ("fail", Str("not found"))]),
    ),
    ("validate_options", List(&[])),
]);

const DEFAULTS_RELATIONSHIP_ENTITY_REVERSE: Val = Map(&[
    ("relationship", Str("none")),
    ("group_type", Str("group")),
    ("admin_label", Str("user_picture")),
    ("required", Bool(false)),
]);

const DEFINITIONS_FILTER_GROUPBY_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    (
        "value",
        Map(&[
            ("min", Bool(true)),
            ("max", Bool(true)),
            ("value", Bool(true)),
        ]),
    ),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("placeholder", Bool(true)),
            ("min_placeholder", Bool(true)),
            ("max_placeholder", Bool(true)),
            ("min_label", Bool(true)),
            ("max_label", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
]);

const DEFINITIONS_FILTER_TAXONOMY_INDEX_TID: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("operator", Bool(true)),
    ("value", Bool(true)),
    ("group", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[
            ("operator_id", Bool(true)),
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("use_operator", Bool(true)),
            ("operator", Bool(true)),
            ("operator_limit_selection", Bool(true)),
            ("operator_list", Bool(true)),
            ("identifier", Bool(true)),
            ("required", Bool(true)),
            ("remember", Bool(true)),
            ("multiple", Bool(true)),
            ("remember_roles", Bool(true)),
            ("reduce", Bool(true)),
        ]),
    ),
    ("is_grouped", Bool(true)),
    (
        "group_info",
        Map(&[
            ("label", Bool(true)),
            ("description", Bool(true)),
            ("identifier", Bool(true)),
            ("optional", Bool(true)),
            ("widget", Bool(true)),
            ("multiple", Bool(true)),
            ("remember", Bool(true)),
            ("default_group", Bool(true)),
            ("default_group_multiple", Bool(true)),
            ("group_items", Bool(true)),
        ]),
    ),
    ("reduce_duplicates", Bool(true)),
    ("type", Bool(true)),
    ("limit", Bool(true)),
    ("vid", Bool(true)),
    ("hierarchy", Bool(true)),
    ("error_message", Bool(true)),
]);

const DEFINITIONS_SORT_GROUPBY_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("order", Bool(true)),
    ("exposed", Bool(true)),
    (
        "expose",
        Map(&[("label", Bool(true)), ("field_identifier", Bool(true))]),
    ),
]);

const DEFINITIONS_ARGUMENT_GROUPBY_NUMERIC: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("default_action", Bool(true)),
    (
        "exception",
        Map(&[
            ("value", Bool(true)),
            ("title_enable", Bool(true)),
            ("title", Bool(true)),
        ]),
    ),
    ("title_enable", Bool(true)),
    ("title", Bool(true)),
    ("default_argument_type", Bool(true)),
    ("default_argument_options", Bool(true)),
    ("summary_options", Bool(true)),
    (
        "summary",
        Map(&[
            ("sort_order", Bool(true)),
            ("number_of_records", Bool(true)),
            ("format", Bool(true)),
        ]),
    ),
    ("specify_validation", Bool(true)),
    (
        "validate",
        Map(&[("type", Bool(true)), ("fail", Bool(true))]),
    ),
    ("validate_options", Bool(true)),
]);

const DEFINITIONS_RELATIONSHIP_ENTITY_REVERSE: Val = Map(&[
    ("id", Bool(true)),
    ("table", Bool(true)),
    ("field", Bool(true)),
    ("relationship", Bool(true)),
    ("group_type", Bool(true)),
    ("admin_label", Bool(true)),
    ("required", Bool(true)),
]);

const HANDLERS_RELATIONSHIP_FILE_MANAGED_REVERSE_USER_PICTURE_USER: Val =
    Map(&[("plugin_id", Str("entity_reverse"))]);

const HANDLERS_FILTER_TAXONOMY_INDEX_TID: Val = Map(&[
    ("plugin_id", Str("taxonomy_index_tid")),
    (
        "operators",
        Map(&[
            ("or", Str("Is one of")),
            ("and", Str("Is all of")),
            ("not", Str("Is none of")),
            ("empty", Str("Is empty (NULL)")),
            ("not empty", Str("Is not empty (NOT NULL)")),
        ]),
    ),
    ("always_multiple", Bool(false)),
    ("always_required", Bool(false)),
    ("no_operator", Bool(false)),
]);
