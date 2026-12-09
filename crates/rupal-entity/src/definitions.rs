//! The base field definitions of the core content entity types
//! (`baseFieldDefinitions()` plus `hook_entity_base_field_info()` of the
//! enabled modules), as `BaseFieldDefinition` builders.
//!
//! Transcribed from the PHP definitions of Drupal 12.0.0-rc1 (standard
//! profile): only settings that differ from the field type defaults and
//! constraints that the definition does not imply are written. The test
//! `tests/definitions_parity.rs` compares the full result with PHP.

#![allow(clippy::too_many_lines)]

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::base_field::BaseFieldDefinition as F;
use crate::entity_type::EntityTypeDefinition;
use crate::php_values::{b, empty, i, map, s};

fn block_content_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("id")
            .provider("block_content")
            .label("Content block ID")
            .description("The content block ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("block_content")
            .label("UUID")
            .description("The content block UUID.")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("block_content")
            .label("Revision ID")
            .description("The revision ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("block_content")
            .label("Language")
            .description("The content block language code.")
            .translatable(true)
            .revisionable(true),
        F::create("entity_reference")
            .name("type")
            .provider("block_content")
            .label("Block type")
            .description("The block type.")
            .required(true)
            .read_only(true)
            .setting("target_type", s("block_content_type")),
        F::create("created")
            .name("revision_created")
            .provider("block_content")
            .label("Revision create time")
            .description("The time that the current revision was created.")
            .revisionable(true),
        F::create("entity_reference")
            .name("revision_user")
            .provider("block_content")
            .label("Revision user")
            .description("The user ID of the author of the current revision.")
            .revisionable(true)
            .setting("target_type", s("user")),
        F::create("string_long")
            .name("revision_log")
            .provider("block_content")
            .label("Revision log message")
            .description("The log entry explaining the changes in this revision.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s(""))]),
            )])),
        F::create("boolean")
            .name("status")
            .provider("block_content")
            .label("Published")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("string")
            .name("info")
            .provider("block_content")
            .label("Block description")
            .description("A brief description of your block.")
            .required(true)
            .translatable(true)
            .revisionable(true),
        F::create("changed")
            .name("changed")
            .provider("block_content")
            .label("Changed")
            .description("The time that the content block was last edited.")
            .translatable(true)
            .revisionable(true),
        F::create("boolean")
            .name("reusable")
            .provider("block_content")
            .label("Reusable")
            .description("A boolean indicating whether this block is reusable.")
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("default_langcode")
            .provider("block_content")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("block_content")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("block_content")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
    ]
}

fn block_content_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
        (ArrayKey::str("BlockContentEntityChanged"), Value::Null),
    ])
}

fn comment_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("cid")
            .provider("comment")
            .label("Comment ID")
            .description("The comment ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("comment")
            .label("UUID")
            .description("The comment UUID.")
            .read_only(true),
        F::create("language")
            .name("langcode")
            .provider("comment")
            .label("Language")
            .description("The comment language code.")
            .translatable(true),
        F::create("entity_reference")
            .name("comment_type")
            .provider("comment")
            .label("Comment Type")
            .description("The comment type.")
            .required(true)
            .read_only(true)
            .setting("target_type", s("comment_type")),
        F::create("boolean")
            .name("status")
            .provider("comment")
            .label("Published")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(true))]))]))
            .default_value_callback("Drupal\\comment\\Entity\\Comment::getDefaultStatus"),
        F::create("entity_reference")
            .name("uid")
            .provider("comment")
            .label("User ID")
            .description("The user ID of the comment author.")
            .translatable(true)
            .setting("target_type", s("user"))
            .default_value_callback("Drupal\\comment\\Entity\\Comment::getDefaultEntityOwner"),
        F::create("entity_reference")
            .name("pid")
            .provider("comment")
            .label("Parent ID")
            .description("The parent comment ID if this is a reply to a comment.")
            .setting("target_type", s("comment")),
        F::create("entity_reference")
            .name("entity_id")
            .provider("comment")
            .label("Entity ID")
            .description("The ID of the entity of which this comment is a reply.")
            .required(true),
        F::create("string")
            .name("subject")
            .provider("comment")
            .label("Subject")
            .translatable(true)
            .setting("max_length", i(64)),
        F::create("string")
            .name("name")
            .provider("comment")
            .label("Name")
            .description("The comment author's name.")
            .translatable(true)
            .setting("max_length", i(60))
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", s(""))]))])),
        F::create("email")
            .name("mail")
            .provider("comment")
            .label("Email")
            .description("The comment author's email address.")
            .translatable(true),
        F::create("uri")
            .name("homepage")
            .provider("comment")
            .label("Homepage")
            .description("The comment author's home page address.")
            .translatable(true)
            .setting("max_length", i(255)),
        F::create("string")
            .name("hostname")
            .provider("comment")
            .label("Hostname")
            .description("The comment author's hostname.")
            .translatable(true)
            .setting("max_length", i(128))
            .default_value_callback("Drupal\\comment\\Entity\\Comment::getDefaultHostname"),
        F::create("created")
            .name("created")
            .provider("comment")
            .label("Created")
            .description("The time that the comment was created.")
            .translatable(true),
        F::create("changed")
            .name("changed")
            .provider("comment")
            .label("Changed")
            .description("The time that the comment was last edited.")
            .translatable(true),
        F::create("string")
            .name("thread")
            .provider("comment")
            .label("Thread place")
            .description("The alphadecimal representation of the comment's place in a thread, consisting of a base 36 string prefixed by an integer indicating its length."),
        F::create("string")
            .name("entity_type")
            .provider("comment")
            .label("Entity type")
            .description("The entity type to which this comment is attached.")
            .required(true)
            .setting("max_length", i(32))
            .setting("is_ascii", b(true)),
        F::create("string")
            .name("field_name")
            .provider("comment")
            .label("Comment field name")
            .description("The field name through which this comment was added.")
            .required(true)
            .setting("max_length", i(32))
            .setting("is_ascii", b(true)),
        F::create("boolean")
            .name("default_langcode")
            .provider("comment")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(true))]))])),
    ]
}

fn comment_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("CommentName"), empty()),
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn content_moderation_state_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("id")
            .provider("content_moderation")
            .label("ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("content_moderation")
            .label("UUID")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("content_moderation")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("content_moderation")
            .label("Language")
            .translatable(true)
            .revisionable(true),
        F::create("entity_reference")
            .name("uid")
            .provider("content_moderation")
            .label("User")
            .description("The username of the entity creator.")
            .translatable(true)
            .revisionable(true)
            .setting("target_type", s("user"))
            .default_value_callback(
                "Drupal\\content_moderation\\Entity\\ContentModerationState::getDefaultEntityOwner",
            ),
        F::create("entity_reference")
            .name("workflow")
            .provider("content_moderation")
            .label("Workflow")
            .description("The workflow the moderation state is in.")
            .required(true)
            .revisionable(true)
            .setting("target_type", s("workflow")),
        F::create("string")
            .name("moderation_state")
            .provider("content_moderation")
            .label("Moderation state")
            .description("The moderation state of the referenced content.")
            .required(true)
            .translatable(true)
            .revisionable(true),
        F::create("string")
            .name("content_entity_type_id")
            .provider("content_moderation")
            .label("Content entity type ID")
            .description("The ID of the content entity type this moderation state is for.")
            .required(true)
            .revisionable(true)
            .setting("max_length", i(32)),
        F::create("integer")
            .name("content_entity_id")
            .provider("content_moderation")
            .label("Content entity ID")
            .description("The ID of the content entity this moderation state is for.")
            .required(true)
            .revisionable(true),
        F::create("integer")
            .name("content_entity_revision_id")
            .provider("content_moderation")
            .label("Content entity revision ID")
            .description("The revision ID of the content entity this moderation state is for.")
            .required(true)
            .revisionable(true),
        F::create("boolean")
            .name("default_langcode")
            .provider("content_moderation")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("content_moderation")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("content_moderation")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
    ]
}

fn content_moderation_state_constraints() -> PhpArray {
    PhpArray::from_iter([(ArrayKey::str("EntityUntranslatableFields"), Value::Null)])
}

fn file_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("fid")
            .provider("file")
            .label("File ID")
            .description("The file ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("file")
            .label("UUID")
            .description("The file UUID.")
            .read_only(true),
        F::create("language")
            .name("langcode")
            .provider("file")
            .label("Language code")
            .description("The file language code."),
        F::create("entity_reference")
            .name("uid")
            .provider("file")
            .label("User ID")
            .description("The user ID of the file.")
            .setting("target_type", s("user"))
            .default_value_callback("Drupal\\file\\Entity\\File::getDefaultEntityOwner"),
        F::create("string")
            .name("filename")
            .provider("file")
            .label("Filename")
            .description("Name of the file with no path components."),
        F::create("file_uri")
            .name("uri")
            .provider("file")
            .label("URI")
            .description("The URI to access the file (either local or remote).")
            .setting("max_length", i(255))
            .setting("case_sensitive", b(true))
            .constraint("FileUriUnique", Value::Null),
        F::create("string")
            .name("filemime")
            .provider("file")
            .label("File MIME type")
            .description("The file's MIME type.")
            .setting("is_ascii", b(true)),
        F::create("integer")
            .name("filesize")
            .provider("file")
            .label("File size")
            .description("The size of the file in bytes.")
            .setting("unsigned", b(true))
            .setting("size", s("big")),
        F::create("boolean")
            .name("status")
            .provider("file")
            .label("Status")
            .description("The status of the file, temporary (FALSE) and permanent (TRUE).")
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(false))]),
            )])),
        F::create("created")
            .name("created")
            .provider("file")
            .label("Created")
            .description("The timestamp that the file was created."),
        F::create("changed")
            .name("changed")
            .provider("file")
            .label("Changed")
            .description("The timestamp that the file was last changed."),
    ]
}

fn file_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn media_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("mid")
            .provider("media")
            .label("ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("media")
            .label("UUID")
            .read_only(true),
        F::create("integer")
            .name("vid")
            .provider("media")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("media")
            .label("Language")
            .translatable(true)
            .revisionable(true),
        F::create("entity_reference")
            .name("bundle")
            .provider("media")
            .label("Media type")
            .required(true)
            .read_only(true)
            .setting("target_type", s("media_type")),
        F::create("created")
            .name("revision_created")
            .provider("media")
            .label("Revision create time")
            .description("The time that the current revision was created.")
            .revisionable(true),
        F::create("entity_reference")
            .name("revision_user")
            .provider("media")
            .label("Revision user")
            .description("The user ID of the author of the current revision.")
            .revisionable(true)
            .setting("target_type", s("user")),
        F::create("string_long")
            .name("revision_log_message")
            .provider("media")
            .label("Revision log message")
            .description("Briefly describe the changes you have made.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s(""))]),
            )])),
        F::create("boolean")
            .name("status")
            .provider("media")
            .label("Published")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("entity_reference")
            .name("uid")
            .provider("media")
            .label("Authored by")
            .description("The user ID of the author.")
            .translatable(true)
            .revisionable(true)
            .setting("target_type", s("user"))
            .default_value_callback("Drupal\\media\\Entity\\Media::getDefaultEntityOwner"),
        F::create("string")
            .name("name")
            .provider("media")
            .label("Name")
            .required(true)
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s(""))]),
            )])),
        F::create("image")
            .name("thumbnail")
            .provider("media")
            .label("Thumbnail")
            .description("The thumbnail of the media item.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
        F::create("created")
            .name("created")
            .provider("media")
            .label("Authored on")
            .description("The time the media item was created.")
            .translatable(true)
            .revisionable(true)
            .default_value_callback("Drupal\\media\\Entity\\Media::getRequestTime"),
        F::create("changed")
            .name("changed")
            .provider("media")
            .label("Changed")
            .description("The time the media item was last edited.")
            .translatable(true)
            .revisionable(true),
        F::create("boolean")
            .name("default_langcode")
            .provider("media")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("media")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("media")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
        F::create("path")
            .name("path")
            .provider("path")
            .label("URL alias")
            .translatable(true)
            .read_only(true)
            .computed(true)
            .custom_storage(true),
    ]
}

fn media_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn menu_link_content_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("id")
            .provider("menu_link_content")
            .label("Entity ID")
            .description("The entity ID for this menu link content entity.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("menu_link_content")
            .label("UUID")
            .description("The content menu link UUID.")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("menu_link_content")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("menu_link_content")
            .label("Language")
            .description("The menu link language code.")
            .translatable(true)
            .revisionable(true),
        F::create("string")
            .name("bundle")
            .provider("menu_link_content")
            .label("Custom menu link bundle")
            .description("The content menu link bundle.")
            .required(true)
            .read_only(true)
            .setting("max_length", i(32))
            .setting("is_ascii", b(true)),
        F::create("created")
            .name("revision_created")
            .provider("menu_link_content")
            .label("Revision create time")
            .description("The time that the current revision was created.")
            .revisionable(true),
        F::create("entity_reference")
            .name("revision_user")
            .provider("menu_link_content")
            .label("Revision user")
            .description("The user ID of the author of the current revision.")
            .revisionable(true)
            .setting("target_type", s("user")),
        F::create("string_long")
            .name("revision_log_message")
            .provider("menu_link_content")
            .label("Revision log message")
            .description("Briefly describe the changes you have made.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", s(""))]))])),
        F::create("boolean")
            .name("enabled")
            .provider("menu_link_content")
            .label("Enabled")
            .description("A flag for whether the link should be enabled in menus or hidden.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(true))]))])),
        F::create("string")
            .name("title")
            .provider("menu_link_content")
            .label("Menu link title")
            .required(true)
            .translatable(true)
            .revisionable(true),
        F::create("string")
            .name("description")
            .provider("menu_link_content")
            .label("Description")
            .description("Shown when hovering over the menu link.")
            .translatable(true)
            .revisionable(true),
        F::create("string")
            .name("menu_name")
            .provider("menu_link_content")
            .label("Menu name")
            .description("The menu name. All links with the same menu name (such as \"tools\") are part of the same menu.")
            .setting("is_ascii", b(true))
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", s("tools"))]))])),
        F::create("link")
            .name("link")
            .provider("menu_link_content")
            .label("Link")
            .required(true)
            .revisionable(true)
            .setting("title", i(0)),
        F::create("boolean")
            .name("external")
            .provider("menu_link_content")
            .label("External")
            .description("A flag to indicate if the link points to a full URL starting with a protocol, like http:// (1 = external, 0 = internal).")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(false))]))])),
        F::create("boolean")
            .name("rediscover")
            .provider("menu_link_content")
            .label("Indicates whether the menu link should be rediscovered")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(false))]))])),
        F::create("integer")
            .name("weight")
            .provider("menu_link_content")
            .label("Weight")
            .description("Link weight among links in the same menu at the same depth. In the menu, the links with high weight will sink and links with a low weight will be positioned nearer the top.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", i(0))]))])),
        F::create("boolean")
            .name("expanded")
            .provider("menu_link_content")
            .label("Show as expanded")
            .description("If selected and this menu link has children, the menu will always appear expanded. This option may be overridden for the entire menu tree when placing a menu block.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(false))]))])),
        F::create("string")
            .name("parent")
            .provider("menu_link_content")
            .label("Parent plugin ID")
            .description("The ID of the parent menu link plugin, or empty string when at the top level of the hierarchy."),
        F::create("changed")
            .name("changed")
            .provider("menu_link_content")
            .label("Changed")
            .description("The time that the menu link was last edited.")
            .translatable(true)
            .revisionable(true),
        F::create("boolean")
            .name("default_langcode")
            .provider("menu_link_content")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(true))]))])),
        F::create("boolean")
            .name("revision_default")
            .provider("menu_link_content")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("menu_link_content")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
    ]
}

fn menu_link_content_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("MenuTreeHierarchy"), empty()),
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn node_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("nid")
            .provider("node")
            .label("ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("node")
            .label("UUID")
            .read_only(true),
        F::create("integer")
            .name("vid")
            .provider("node")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("node")
            .label("Language")
            .translatable(true)
            .revisionable(true),
        F::create("entity_reference")
            .name("type")
            .provider("node")
            .label("Content type")
            .required(true)
            .read_only(true)
            .setting("target_type", s("node_type")),
        F::create("created")
            .name("revision_timestamp")
            .provider("node")
            .label("Revision create time")
            .description("The time that the current revision was created.")
            .revisionable(true),
        F::create("entity_reference")
            .name("revision_uid")
            .provider("node")
            .label("Revision user")
            .description("The user ID of the author of the current revision.")
            .revisionable(true)
            .setting("target_type", s("user")),
        F::create("string_long")
            .name("revision_log")
            .provider("node")
            .label("Revision log message")
            .description("Briefly describe the changes you have made.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s(""))]),
            )])),
        F::create("boolean")
            .name("status")
            .provider("node")
            .label("Published")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("entity_reference")
            .name("uid")
            .provider("node")
            .label("Authored by")
            .description("The username of the content author.")
            .translatable(true)
            .revisionable(true)
            .setting("target_type", s("user"))
            .default_value_callback("Drupal\\node\\Entity\\Node::getDefaultEntityOwner"),
        F::create("string")
            .name("title")
            .provider("node")
            .label("Title")
            .required(true)
            .translatable(true)
            .revisionable(true),
        F::create("created")
            .name("created")
            .provider("node")
            .label("Authored on")
            .description("The date and time that the content was created.")
            .translatable(true)
            .revisionable(true),
        F::create("changed")
            .name("changed")
            .provider("node")
            .label("Changed")
            .description("The time that the node was last edited.")
            .translatable(true)
            .revisionable(true),
        F::create("boolean")
            .name("promote")
            .provider("node")
            .label("Promoted")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(false))]),
            )])),
        F::create("boolean")
            .name("sticky")
            .provider("node")
            .label("Sticky at top of lists")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(false))]),
            )])),
        F::create("boolean")
            .name("default_langcode")
            .provider("node")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("node")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("node")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
        F::create("path")
            .name("path")
            .provider("path")
            .label("URL alias")
            .translatable(true)
            .read_only(true)
            .computed(true)
            .custom_storage(true),
    ]
}

fn node_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
        (ArrayKey::str("MenuSettings"), empty()),
    ])
}

fn path_alias_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("id")
            .provider("path_alias")
            .label("ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("path_alias")
            .label("UUID")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("path_alias")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("path_alias")
            .label("Language")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s("und"))]),
            )])),
        F::create("string")
            .name("path")
            .provider("path_alias")
            .label("System path")
            .description("The path that this alias belongs to.")
            .required(true)
            .revisionable(true)
            .item_constraint(
                "ComplexData",
                map(&[(
                    "properties",
                    map(&[(
                        "value",
                        map(&[
                            ("ValidPath", empty()),
                            (
                                "Regex",
                                map(&[
                                    ("pattern", s("/^\\//i")),
                                    ("message", s("The source path has to start with a slash.")),
                                ]),
                            ),
                        ]),
                    )]),
                )]),
            ),
        F::create("string")
            .name("alias")
            .provider("path_alias")
            .label("URL alias")
            .description("An alias used with this path.")
            .required(true)
            .revisionable(true)
            .item_constraint(
                "ComplexData",
                map(&[(
                    "properties",
                    map(&[(
                        "value",
                        map(&[(
                            "Regex",
                            map(&[
                                ("pattern", s("/^\\//i")),
                                ("message", s("The alias path has to start with a slash.")),
                            ]),
                        )]),
                    )]),
                )]),
            ),
        F::create("boolean")
            .name("status")
            .provider("path_alias")
            .label("Published")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("path_alias")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
    ]
}

fn path_alias_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("UniquePathAlias"), empty()),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn taxonomy_term_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("tid")
            .provider("taxonomy")
            .label("Term ID")
            .description("The term ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("taxonomy")
            .label("UUID")
            .description("The term UUID.")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("taxonomy")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("language")
            .name("langcode")
            .provider("taxonomy")
            .label("Language")
            .description("The term language code.")
            .translatable(true)
            .revisionable(true),
        F::create("entity_reference")
            .name("vid")
            .provider("taxonomy")
            .label("Vocabulary")
            .description("The vocabulary to which the term is assigned.")
            .required(true)
            .read_only(true)
            .setting("target_type", s("taxonomy_vocabulary")),
        F::create("created")
            .name("revision_created")
            .provider("taxonomy")
            .label("Revision create time")
            .description("The time that the current revision was created.")
            .revisionable(true),
        F::create("entity_reference")
            .name("revision_user")
            .provider("taxonomy")
            .label("Revision user")
            .description("The user ID of the author of the current revision.")
            .revisionable(true)
            .setting("target_type", s("user")),
        F::create("string_long")
            .name("revision_log_message")
            .provider("taxonomy")
            .label("Revision log message")
            .description("Briefly describe the changes you have made.")
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s(""))]),
            )])),
        F::create("boolean")
            .name("status")
            .provider("taxonomy")
            .label("Published")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("string")
            .name("name")
            .provider("taxonomy")
            .label("Name")
            .required(true)
            .translatable(true)
            .revisionable(true),
        F::create("text_long")
            .name("description")
            .provider("taxonomy")
            .label("Description")
            .translatable(true)
            .revisionable(true),
        F::create("integer")
            .name("weight")
            .provider("taxonomy")
            .label("Weight")
            .description("The weight of this term in relation to other terms.")
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", i(0))]),
            )])),
        F::create("entity_reference")
            .name("parent")
            .provider("taxonomy")
            .label("Term Parents")
            .description("The parents of this term.")
            .cardinality(-1)
            .revisionable(true)
            .setting("target_type", s("taxonomy_term")),
        F::create("changed")
            .name("changed")
            .provider("taxonomy")
            .label("Changed")
            .description("The time that the term was last edited.")
            .translatable(true)
            .revisionable(true),
        F::create("boolean")
            .name("default_langcode")
            .provider("taxonomy")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", b(true))]),
            )])),
        F::create("boolean")
            .name("revision_default")
            .provider("taxonomy")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
        F::create("boolean")
            .name("revision_translation_affected")
            .provider("taxonomy")
            .label("Revision translation affected")
            .description("Indicates if the last edit of a translation belongs to current revision.")
            .translatable(true)
            .revisionable(true)
            .read_only(true),
        F::create("path")
            .name("path")
            .provider("path")
            .label("URL alias")
            .translatable(true)
            .read_only(true)
            .computed(true)
            .custom_storage(true),
    ]
}

fn taxonomy_term_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("TaxonomyHierarchy"), empty()),
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn user_base_fields() -> Vec<F> {
    vec![
        F::create("integer")
            .name("uid")
            .provider("user")
            .label("User ID")
            .description("The user ID.")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("uuid")
            .name("uuid")
            .provider("user")
            .label("UUID")
            .description("The user UUID.")
            .read_only(true),
        F::create("language")
            .name("langcode")
            .provider("user")
            .label("Language code")
            .description("The user language code.")
            .translatable(true),
        F::create("language")
            .name("preferred_langcode")
            .provider("user")
            .label("Preferred language code")
            .description("The user's preferred language code for receiving emails and viewing the site.")
            .item_constraint("ComplexData", map(&[("properties", map(&[("value", map(&[("AllowedValues", map(&[("callback", s("Drupal\\user\\Entity\\User::getAllowedConfigurableLanguageCodes"))])), ("Length", map(&[("max", i(12))]))]))]))])),
        F::create("language")
            .name("preferred_admin_langcode")
            .provider("user")
            .label("Preferred admin language code")
            .description("The user's preferred language code for viewing administration pages.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", Value::Null)]))]))
            .item_constraint("ComplexData", map(&[("properties", map(&[("value", map(&[("AllowedValues", map(&[("callback", s("Drupal\\user\\Entity\\User::getAllowedConfigurableLanguageCodes"))])), ("Length", map(&[("max", i(12))]))]))]))])),
        F::create("string")
            .name("name")
            .provider("user")
            .label("Name")
            .description("The name of this user.")
            .required(true)
            .constraint("UserName", empty())
            .constraint("UserNameUnique", empty()),
        F::create("password")
            .name("pass")
            .provider("user")
            .label("Password")
            .description("The password of this user (hashed).")
            .constraint("ProtectedUserField", Value::Null),
        F::create("email")
            .name("mail")
            .provider("user")
            .label("Email")
            .description("The email of this user.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", s(""))]))]))
            .constraint("UserMailUnique", Value::Null)
            .constraint("UserMailRequired", Value::Null)
            .constraint("ProtectedUserField", Value::Null),
        F::create("string")
            .name("timezone")
            .provider("user")
            .label("Timezone")
            .description("The timezone of this user.")
            .setting("max_length", i(32))
            .item_constraint("ComplexData", map(&[("properties", map(&[("value", map(&[("AllowedValues", map(&[("callback", s("Drupal\\user\\Entity\\User::getAllowedTimezones"))]))]))]))])),
        F::create("boolean")
            .name("status")
            .provider("user")
            .label("User status")
            .description("Whether the user is active or blocked.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(false))]))])),
        F::create("created")
            .name("created")
            .provider("user")
            .label("Created")
            .description("The time that the user was created."),
        F::create("changed")
            .name("changed")
            .provider("user")
            .label("Changed")
            .description("The time that the user was last edited.")
            .translatable(true),
        F::create("timestamp")
            .name("access")
            .provider("user")
            .label("Last access")
            .description("The time that the user last accessed the site.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", i(0))]))])),
        F::create("timestamp")
            .name("login")
            .provider("user")
            .label("Last login")
            .description("The time that the user last logged in.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", i(0))]))])),
        F::create("email")
            .name("init")
            .provider("user")
            .label("Initial email")
            .description("The email address used for initial account creation.")
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", s(""))]))])),
        F::create("entity_reference")
            .name("roles")
            .provider("user")
            .label("Roles")
            .description("The roles the user has.")
            .cardinality(-1)
            .revisionable(true)
            .setting("target_type", s("user_role")),
        F::create("boolean")
            .name("default_langcode")
            .provider("user")
            .label("Default translation")
            .description("A flag indicating whether this is the default translation.")
            .translatable(true)
            .revisionable(true)
            .default_value(PhpArray::from_iter([(ArrayKey::Int(0), map(&[("value", b(true))]))])),
    ]
}

fn user_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

fn workspace_base_fields() -> Vec<F> {
    vec![
        F::create("string")
            .name("id")
            .provider("workspaces")
            .label("Workspace ID")
            .description("The workspace ID.")
            .required(true)
            .setting("max_length", i(128))
            .constraint("UniqueField", Value::Null)
            .constraint("DeletedWorkspace", Value::Null)
            .item_constraint(
                "ComplexData",
                map(&[(
                    "properties",
                    map(&[(
                        "value",
                        map(&[("Regex", map(&[("pattern", s("/^[a-z0-9_]+$/"))]))]),
                    )]),
                )]),
            ),
        F::create("uuid")
            .name("uuid")
            .provider("workspaces")
            .label("UUID")
            .read_only(true),
        F::create("integer")
            .name("revision_id")
            .provider("workspaces")
            .label("Revision ID")
            .read_only(true)
            .setting("unsigned", b(true)),
        F::create("entity_reference")
            .name("uid")
            .provider("workspaces")
            .label("Owner")
            .description("The workspace owner.")
            .setting("target_type", s("user"))
            .default_value_callback("Drupal\\workspaces\\Entity\\Workspace::getDefaultEntityOwner")
            .item_constraint("EntityReferenceSupportedNewEntities", empty()),
        F::create("string")
            .name("label")
            .provider("workspaces")
            .label("Workspace name")
            .description("The workspace name.")
            .required(true)
            .revisionable(true)
            .setting("max_length", i(128)),
        F::create("entity_reference")
            .name("parent")
            .provider("workspaces")
            .label("Parent")
            .description("The parent workspace.")
            .read_only(true)
            .setting("target_type", s("workspace"))
            .item_constraint("EntityReferenceSupportedNewEntities", empty()),
        F::create("string")
            .name("provider")
            .provider("workspaces")
            .label("Provider")
            .description("The workspace provider.")
            .required(true)
            .read_only(true)
            .setting("max_length", i(128))
            .default_value(PhpArray::from_iter([(
                ArrayKey::Int(0),
                map(&[("value", s("default"))]),
            )])),
        F::create("changed")
            .name("changed")
            .provider("workspaces")
            .label("Changed")
            .description("The time that the workspace was last edited.")
            .revisionable(true),
        F::create("created")
            .name("created")
            .provider("workspaces")
            .label("Created")
            .description("The time that the workspace was created."),
        F::create("boolean")
            .name("revision_default")
            .provider("workspaces")
            .label("Default revision")
            .description("A flag indicating whether this was a default revision when it was saved.")
            .revisionable(true),
    ]
}

fn workspace_constraints() -> PhpArray {
    PhpArray::from_iter([
        (ArrayKey::str("EntityChanged"), Value::Null),
        (ArrayKey::str("EntityUntranslatableFields"), Value::Null),
    ])
}

/// The content entity types, sorted by ID.
pub static ENTITY_TYPES: &[EntityTypeDefinition] = &[
    EntityTypeDefinition {
        id: "block_content",
        provider: "block_content",
        label: "Content block",
        keys: &[
            ("id", "id"),
            ("revision", "revision_id"),
            ("bundle", "type"),
            ("label", "info"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("published", "status"),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[
            ("revision_user", "revision_user"),
            ("revision_created", "revision_created"),
            ("revision_log_message", "revision_log"),
            ("revision_default", "revision_default"),
        ],
        base_table: "block_content",
        data_table: Some("block_content_field_data"),
        revision_table: Some("block_content_revision"),
        revision_data_table: Some("block_content_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: Some("block_content_type"),
        admin_permission: Some("administer block content"),
        constraints: block_content_constraints,
        base_fields: block_content_base_fields,
    },
    EntityTypeDefinition {
        id: "comment",
        provider: "comment",
        label: "Comment",
        keys: &[
            ("id", "cid"),
            ("bundle", "comment_type"),
            ("label", "subject"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("published", "status"),
            ("owner", "uid"),
            ("revision", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "comment",
        data_table: Some("comment_field_data"),
        revision_table: None,
        revision_data_table: None,
        translatable: true,
        revisionable: false,
        bundle_entity_type: Some("comment_type"),
        admin_permission: None,
        constraints: comment_constraints,
        base_fields: comment_base_fields,
    },
    EntityTypeDefinition {
        id: "content_moderation_state",
        provider: "content_moderation",
        label: "Content moderation state",
        keys: &[
            ("id", "id"),
            ("revision", "revision_id"),
            ("uuid", "uuid"),
            ("uid", "uid"),
            ("owner", "uid"),
            ("langcode", "langcode"),
            ("bundle", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "content_moderation_state",
        data_table: Some("content_moderation_state_field_data"),
        revision_table: Some("content_moderation_state_revision"),
        revision_data_table: Some("content_moderation_state_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: None,
        admin_permission: None,
        constraints: content_moderation_state_constraints,
        base_fields: content_moderation_state_base_fields,
    },
    EntityTypeDefinition {
        id: "file",
        provider: "file",
        label: "File",
        keys: &[
            ("id", "fid"),
            ("label", "filename"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("owner", "uid"),
            ("revision", ""),
            ("bundle", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "file_managed",
        data_table: None,
        revision_table: None,
        revision_data_table: None,
        translatable: false,
        revisionable: false,
        bundle_entity_type: None,
        admin_permission: None,
        constraints: file_constraints,
        base_fields: file_base_fields,
    },
    EntityTypeDefinition {
        id: "media",
        provider: "media",
        label: "Media",
        keys: &[
            ("id", "mid"),
            ("revision", "vid"),
            ("bundle", "bundle"),
            ("label", "name"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("published", "status"),
            ("owner", "uid"),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[
            ("revision_user", "revision_user"),
            ("revision_created", "revision_created"),
            ("revision_log_message", "revision_log_message"),
            ("revision_default", "revision_default"),
        ],
        base_table: "media",
        data_table: Some("media_field_data"),
        revision_table: Some("media_revision"),
        revision_data_table: Some("media_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: Some("media_type"),
        admin_permission: Some("administer media"),
        constraints: media_constraints,
        base_fields: media_base_fields,
    },
    EntityTypeDefinition {
        id: "menu_link_content",
        provider: "menu_link_content",
        label: "Custom menu link",
        keys: &[
            ("id", "id"),
            ("revision", "revision_id"),
            ("label", "title"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("bundle", "bundle"),
            ("published", "enabled"),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[
            ("revision_user", "revision_user"),
            ("revision_created", "revision_created"),
            ("revision_log_message", "revision_log_message"),
            ("revision_default", "revision_default"),
        ],
        base_table: "menu_link_content",
        data_table: Some("menu_link_content_data"),
        revision_table: Some("menu_link_content_revision"),
        revision_data_table: Some("menu_link_content_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: None,
        admin_permission: Some("administer menu"),
        constraints: menu_link_content_constraints,
        base_fields: menu_link_content_base_fields,
    },
    EntityTypeDefinition {
        id: "node",
        provider: "node",
        label: "Content",
        keys: &[
            ("id", "nid"),
            ("revision", "vid"),
            ("bundle", "type"),
            ("label", "title"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("status", "status"),
            ("published", "status"),
            ("uid", "uid"),
            ("owner", "uid"),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[
            ("revision_user", "revision_uid"),
            ("revision_created", "revision_timestamp"),
            ("revision_log_message", "revision_log"),
            ("revision_default", "revision_default"),
        ],
        base_table: "node",
        data_table: Some("node_field_data"),
        revision_table: Some("node_revision"),
        revision_data_table: Some("node_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: Some("node_type"),
        admin_permission: None,
        constraints: node_constraints,
        base_fields: node_base_fields,
    },
    EntityTypeDefinition {
        id: "path_alias",
        provider: "path_alias",
        label: "URL alias",
        keys: &[
            ("id", "id"),
            ("revision", "revision_id"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("published", "status"),
            ("bundle", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "path_alias",
        data_table: None,
        revision_table: Some("path_alias_revision"),
        revision_data_table: None,
        translatable: false,
        revisionable: true,
        bundle_entity_type: None,
        admin_permission: Some("administer url aliases"),
        constraints: path_alias_constraints,
        base_fields: path_alias_base_fields,
    },
    EntityTypeDefinition {
        id: "taxonomy_term",
        provider: "taxonomy",
        label: "Taxonomy term",
        keys: &[
            ("id", "tid"),
            ("revision", "revision_id"),
            ("bundle", "vid"),
            ("label", "name"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("published", "status"),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[
            ("revision_user", "revision_user"),
            ("revision_created", "revision_created"),
            ("revision_log_message", "revision_log_message"),
            ("revision_default", "revision_default"),
        ],
        base_table: "taxonomy_term_data",
        data_table: Some("taxonomy_term_field_data"),
        revision_table: Some("taxonomy_term_revision"),
        revision_data_table: Some("taxonomy_term_field_revision"),
        translatable: true,
        revisionable: true,
        bundle_entity_type: Some("taxonomy_vocabulary"),
        admin_permission: None,
        constraints: taxonomy_term_constraints,
        base_fields: taxonomy_term_base_fields,
    },
    EntityTypeDefinition {
        id: "user",
        provider: "user",
        label: "User",
        keys: &[
            ("id", "uid"),
            ("langcode", "langcode"),
            ("uuid", "uuid"),
            ("revision", ""),
            ("bundle", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "users",
        data_table: Some("users_field_data"),
        revision_table: None,
        revision_data_table: None,
        translatable: true,
        revisionable: false,
        bundle_entity_type: None,
        admin_permission: Some("administer users"),
        constraints: user_constraints,
        base_fields: user_base_fields,
    },
    EntityTypeDefinition {
        id: "workspace",
        provider: "workspaces",
        label: "Workspace",
        keys: &[
            ("id", "id"),
            ("revision", "revision_id"),
            ("uuid", "uuid"),
            ("label", "label"),
            ("uid", "uid"),
            ("owner", "uid"),
            ("bundle", ""),
            ("langcode", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ],
        revision_metadata_keys: &[("revision_default", "revision_default")],
        base_table: "workspace",
        data_table: Some("workspace_field_data"),
        revision_table: Some("workspace_revision"),
        revision_data_table: Some("workspace_field_revision"),
        translatable: false,
        revisionable: true,
        bundle_entity_type: None,
        admin_permission: Some("administer workspaces"),
        constraints: workspace_constraints,
        base_fields: workspace_base_fields,
    },
];
